//! Une connexion cliente : lecture des requêtes ligne par ligne, autorisation,
//! réponses.

use crate::accounts;
use crate::dns::Dns;
use crate::lists::Lists;
use crate::polkit::{self, Outcome, Subject};
use crate::store::Store;
use crate::texts as t;
use kidwarden_core::POLKIT_ACTION;
use kidwarden_core::catalog::{self, CATALOG};
use kidwarden_core::config::{Config, Context, DEFAULT_BLACKLIST, Issue};
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::{
    Category, ErrorCode, HoursStatus, MAX_LINE, PROTOCOL_VERSION, Request, Response, Status,
};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::Mutex;

pub struct Shared {
    pub store: Mutex<Store>,
    pub lists: Arc<Lists>,
    pub dns: Arc<Dns>,
    pub firewall: crate::firewall::Firewall,
    pub hours: Arc<crate::hours::Hours>,
    pub browsers: Arc<crate::browsers::Browsers>,
    pub safesearch: Arc<crate::safesearch::Server>,
    pub started: Instant,
    /// Tests seulement (compilation de débogage) : toute connexion est autorisée.
    pub allow_all: bool,
}

struct Conn {
    subject: Subject,
    authorized: bool,
}

pub async fn serve(shared: Arc<Shared>, stream: UnixStream) {
    let cred = match stream.peer_cred() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}", t::peer_unreadable(&e.to_string()));
            return;
        }
    };
    let pid = cred.pid().and_then(|p| u32::try_from(p).ok());
    // lue tout de suite, avant que le pid puisse être réutilisé
    let start = pid.and_then(polkit::start_time);
    let (Some(pid), Some(start_time)) = (pid, start) else {
        eprintln!("{}", t::peer_without_pid(cred.uid()));
        return;
    };
    let mut conn = Conn {
        subject: Subject {
            pid,
            uid: cred.uid(),
            start_time,
        },
        authorized: cred.uid() == 0 || shared.allow_all,
    };

    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);
    let mut line = String::new();
    loop {
        line.clear();
        let n = match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_line(&mut line)
            .await
        {
            Ok(n) => n,
            Err(_) => return,
        };
        if n == 0 {
            return;
        }
        let response = if n > MAX_LINE {
            error(ErrorCode::BadRequest, t::request_too_long())
        } else {
            match serde_json::from_str::<Request>(&line) {
                Ok(req) => handle(&shared, &mut conn, req).await,
                Err(e) => error(ErrorCode::BadRequest, t::request_unreadable(&e.to_string())),
            }
        };
        let mut out = serde_json::to_vec(&response).expect("réponse sérialisable");
        out.push(b'\n');
        if w.write_all(&out).await.is_err() || n > MAX_LINE {
            return;
        }
    }
}

fn error(code: ErrorCode, message: Text) -> Response {
    Response::Error { code, message }
}

async fn handle(shared: &Shared, conn: &mut Conn, req: Request) -> Response {
    if req.needs_authorization() && !conn.authorized {
        return error(ErrorCode::AuthRequired, t::auth_required());
    }
    match req {
        Request::Hello => Response::Hello {
            protocol: PROTOCOL_VERSION,
            daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
            uid: conn.subject.uid,
            authorized: conn.authorized,
        },
        Request::Authenticate => authenticate(conn).await,
        Request::Status => {
            let mut store = shared.store.lock().await;
            store.refresh();
            let c = store.config();
            let mut hours = shared.hours.status();
            if !conn.authorized {
                only_own(&mut hours, conn.subject.uid);
            }
            Response::Status(Status {
                daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
                config_path: store.path().display().to_string(),
                revision: store.revision(),
                filtering_enabled: c.filtering.enabled,
                mode: c
                    .profiles
                    .get(&c.filtering.default_profile)
                    .map_or_else(Default::default, |p| p.mode),
                time_limits_enabled: c.time_limits.enabled,
                config_error: store.error().cloned(),
                uptime_secs: shared.started.elapsed().as_secs(),
                lists: shared.lists.status(),
                dns: shared.dns.status(),
                firewall: shared.firewall.status(),
                hours,
                browsers: shared.browsers.status(),
                safesearch: shared.safesearch.status(),
            })
        }
        Request::Catalog => Response::Catalog {
            categories: catalog(&shared.lists),
        },
        Request::UpdateLists => {
            if shared.lists.start_update() {
                eprintln!(
                    "{}",
                    t::update_requested(conn.subject.uid, conn.subject.pid)
                );
            }
            Response::Lists(shared.lists.status())
        }
        Request::ListUsers => {
            let config = shared.store.lock().await.config().clone();
            match accounts::read(&config) {
                Ok(a) => Response::Users { users: a.users },
                Err(e) => error(ErrorCode::Internal, e),
            }
        }
        Request::GetConfig => {
            let mut store = shared.store.lock().await;
            store.refresh();
            Response::Config {
                config: store.config().clone(),
                revision: store.revision(),
            }
        }
        Request::CheckConfig { mut config } => {
            let store = shared.store.lock().await;
            match check(&mut config, store.config(), &shared.lists) {
                Ok(()) => Response::Valid,
                Err(r) => r,
            }
        }
        Request::SetConfig {
            mut config,
            revision,
        } => {
            let mut store = shared.store.lock().await;
            store.refresh();
            if let Err(r) = check(&mut config, store.config(), &shared.lists) {
                return r;
            }
            if revision != store.revision() {
                return error(ErrorCode::Conflict, t::conflict());
            }
            if config == *store.config() {
                return Response::Saved {
                    revision: store.revision(),
                };
            }
            match store.save(config) {
                Ok(revision) => {
                    shared.dns.kick();
                    shared.hours.kick();
                    shared.browsers.kick();
                    eprintln!("{}", t::saved(revision, conn.subject.uid, conn.subject.pid));
                    Response::Saved { revision }
                }
                Err(e) => error(ErrorCode::Internal, t::save_failed(&e.to_string())),
            }
        }
    }
}

/// Le temps des autres comptes ne regarde que les administrateurs.
fn only_own(hours: &mut HoursStatus, uid: u32) {
    hours.users.retain(|u| u.uid == uid);
}

async fn authenticate(conn: &mut Conn) -> Response {
    if conn.authorized {
        return Response::Authorized;
    }
    let s = conn.subject;
    match polkit::check(s, POLKIT_ACTION).await {
        Ok(Outcome::Authorized) => {
            eprintln!("{}", t::auth_granted(s.uid, s.pid));
            conn.authorized = true;
            Response::Authorized
        }
        Ok(Outcome::Denied) => {
            eprintln!("{}", t::auth_denied_log(s.uid, s.pid));
            error(ErrorCode::NotAuthorized, t::auth_denied())
        }
        Ok(Outcome::NoAgent) => {
            eprintln!("{}", t::no_agent_log(s.uid, s.pid));
            error(ErrorCode::NotAuthorized, t::no_agent())
        }
        Err(e) => {
            eprintln!("{e}");
            error(ErrorCode::Internal, e)
        }
    }
}

/// Met en forme puis vérifie une configuration reçue. Les comptes et les catégories
/// déjà présents dans la configuration en cours restent acceptés même s'ils ont
/// disparu de la machine ou des listes, pour ne pas bloquer l'enregistrement.
#[allow(clippy::result_large_err)] // rendue telle quelle au client
fn check(config: &mut Config, current: &Config, lists: &Lists) -> Result<(), Response> {
    config.normalize();
    let mut ctx = Context::from_catalog();
    for c in lists.index().map(|i| i.categories).unwrap_or_default() {
        ctx.add_category(&c.name, c.blacklist, c.whitelist);
    }
    for p in current.profiles.values() {
        for c in &p.blacklist {
            ctx.add_category(c, true, false);
        }
        for c in &p.whitelist {
            ctx.add_category(c, false, true);
        }
    }
    let mut known: BTreeSet<String> = current.users.keys().cloned().collect();
    known.extend(
        accounts::read(current)
            .map_err(|e| error(ErrorCode::Internal, e))?
            .users
            .into_iter()
            .map(|u| u.name),
    );
    ctx.users = Some(known);
    let issues: Vec<Issue> = config.validate(&ctx);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(Response::Invalid { issues })
    }
}

/// Catalogue intégré complété par les listes téléchargées.
fn catalog(lists: &Lists) -> Vec<Category> {
    let index = lists.index();
    let downloaded = index
        .as_ref()
        .map(|i| i.categories.as_slice())
        .unwrap_or_default();
    let mut out: Vec<Category> = CATALOG
        .iter()
        .map(|k| {
            let got = downloaded.iter().find(|c| c.name == k.name);
            Category {
                name: k.name.to_string(),
                description: k.description(),
                blacklist: got.map_or(!k.whitelist, |c| c.blacklist),
                whitelist: got.map_or(k.whitelist, |c| c.whitelist),
                default_selected: DEFAULT_BLACKLIST.contains(&k.name),
                available: got.is_some(),
                entries: got.map_or(0, |c| c.entries()),
            }
        })
        .collect();
    for c in downloaded {
        if catalog::find(&c.name).is_none() {
            // catégorie renommée par Toulouse (audio_video devenue audio-video…)
            let desc = catalog::find(&c.name.replace('-', "_"));
            out.push(Category {
                name: c.name.clone(),
                description: desc.map(|k| k.description()).unwrap_or_default(),
                blacklist: c.blacklist,
                whitelist: c.whitelist,
                default_selected: false,
                available: true,
                entries: c.entries(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::protocol::UserTime;

    #[test]
    fn chacun_son_temps() {
        let user = |uid| UserTime {
            uid,
            ..UserTime::default()
        };
        let mut h = HoursStatus {
            users: vec![user(1001), user(1002)],
            ..HoursStatus::default()
        };
        only_own(&mut h, 1002);
        assert_eq!(h.users, [user(1002)]);
        only_own(&mut h, 1000);
        assert!(h.users.is_empty());
    }
}
