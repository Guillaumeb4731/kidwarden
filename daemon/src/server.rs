//! Une connexion cliente : lecture des requêtes ligne par ligne, autorisation,
//! réponses.

use crate::dns::Dns;
use crate::lists::Lists;
use crate::polkit::{self, Outcome, Subject};
use crate::store::Store;
use kidwarden_core::catalog::CATALOG;
use kidwarden_core::config::{Config, Context, DEFAULT_BLACKLIST, Issue};
use kidwarden_core::protocol::{
    Category, ErrorCode, MAX_LINE, PROTOCOL_VERSION, Request, Response, Status, SystemUser,
};
use kidwarden_core::{POLKIT_ACTION, users};
use std::collections::BTreeSet;
use std::path::Path;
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
            eprintln!("identité du client illisible : {e}");
            return;
        }
    };
    let pid = cred.pid().and_then(|p| u32::try_from(p).ok());
    // lue tout de suite, avant que le pid puisse être réutilisé
    let start = pid.and_then(polkit::start_time);
    let (Some(pid), Some(start_time)) = (pid, start) else {
        eprintln!(
            "client sans pid lisible (uid {}) : connexion fermée",
            cred.uid()
        );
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
            error(ErrorCode::BadRequest, "requête trop longue")
        } else {
            match serde_json::from_str::<Request>(&line) {
                Ok(req) => handle(&shared, &mut conn, req).await,
                Err(e) => error(ErrorCode::BadRequest, &format!("requête illisible : {e}")),
            }
        };
        let mut out = serde_json::to_vec(&response).expect("réponse sérialisable");
        out.push(b'\n');
        if w.write_all(&out).await.is_err() || n > MAX_LINE {
            return;
        }
    }
}

fn error(code: ErrorCode, message: &str) -> Response {
    Response::Error {
        code,
        message: message.to_owned(),
    }
}

async fn handle(shared: &Shared, conn: &mut Conn, req: Request) -> Response {
    if req.needs_authorization() && !conn.authorized {
        return error(
            ErrorCode::AuthRequired,
            "authentification d'un administrateur nécessaire",
        );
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
            Response::Status(Status {
                daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
                config_path: store.path().display().to_string(),
                revision: store.revision(),
                filtering_enabled: c.filtering.enabled,
                mode: c.filtering.mode,
                time_limits_enabled: c.time_limits.enabled,
                config_error: store.error().map(str::to_owned),
                uptime_secs: shared.started.elapsed().as_secs(),
                lists: shared.lists.status(),
                dns: shared.dns.status(),
                firewall: shared.firewall.status(),
                hours: shared.hours.status(),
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
                    "mise à jour des listes demandée par uid {} (pid {})",
                    conn.subject.uid, conn.subject.pid
                );
            }
            Response::Lists(shared.lists.status())
        }
        Request::ListUsers => match system_users() {
            Ok(users) => Response::Users { users },
            Err(e) => error(ErrorCode::Internal, &e),
        },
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
                return error(
                    ErrorCode::Conflict,
                    "la configuration a été modifiée entre-temps : rechargez-la",
                );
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
                    eprintln!(
                        "configuration enregistrée (révision {revision}) par uid {} (pid {})",
                        conn.subject.uid, conn.subject.pid
                    );
                    Response::Saved { revision }
                }
                Err(e) => error(
                    ErrorCode::Internal,
                    &format!("enregistrement impossible : {e}"),
                ),
            }
        }
    }
}

async fn authenticate(conn: &mut Conn) -> Response {
    if conn.authorized {
        return Response::Authorized;
    }
    let s = conn.subject;
    match polkit::check(s, POLKIT_ACTION).await {
        Ok(Outcome::Authorized) => {
            eprintln!("autorisation accordée à uid {} (pid {})", s.uid, s.pid);
            conn.authorized = true;
            Response::Authorized
        }
        Ok(Outcome::Denied) => {
            eprintln!("autorisation refusée à uid {} (pid {})", s.uid, s.pid);
            error(ErrorCode::NotAuthorized, "autorisation refusée")
        }
        Ok(Outcome::NoAgent) => {
            eprintln!(
                "autorisation impossible pour uid {} (pid {}) : aucun agent polkit",
                s.uid, s.pid
            );
            error(
                ErrorCode::NotAuthorized,
                "aucun agent d'authentification polkit pour demander le mot de passe",
            )
        }
        Err(e) => {
            eprintln!("{e}");
            error(ErrorCode::Internal, &e)
        }
    }
}

/// Met en forme puis vérifie une configuration reçue. Les comptes déjà présents
/// dans la configuration en cours restent acceptés même s'ils ont été supprimés
/// de la machine, pour ne pas bloquer l'enregistrement.
#[allow(clippy::result_large_err)] // rendue telle quelle au client
fn check(config: &mut Config, current: &Config, lists: &Lists) -> Result<(), Response> {
    config.normalize();
    let mut ctx = Context::from_catalog();
    for c in lists.index().map(|i| i.categories).unwrap_or_default() {
        ctx.add_category(&c.name, c.blacklist, c.whitelist);
    }
    let mut known: BTreeSet<String> = current.users.keys().cloned().collect();
    known.extend(
        system_users()
            .map_err(|e| error(ErrorCode::Internal, &e))?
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
        .map(|(name, en, fr, white)| {
            let got = downloaded.iter().find(|c| c.name == *name);
            Category {
                name: name.to_string(),
                description_en: en.to_string(),
                description_fr: fr.to_string(),
                blacklist: got.map_or(!*white, |c| c.blacklist),
                whitelist: got.map_or(*white, |c| c.whitelist),
                default_selected: DEFAULT_BLACKLIST.contains(name),
                available: got.is_some(),
                entries: got.map_or(0, |c| c.entries()),
            }
        })
        .collect();
    for c in downloaded {
        if !CATALOG.iter().any(|(n, ..)| *n == c.name) {
            // catégorie renommée par Toulouse (audio_video devenue audio-video…)
            let alias = c.name.replace('-', "_");
            let desc = CATALOG.iter().find(|(n, ..)| *n == alias);
            out.push(Category {
                name: c.name.clone(),
                description_en: desc.map_or(String::new(), |d| d.1.to_owned()),
                description_fr: desc.map_or(String::new(), |d| d.2.to_owned()),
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

pub fn system_users() -> Result<Vec<SystemUser>, String> {
    let passwd =
        std::fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd : {e}"))?;
    let defs = std::fs::read_to_string("/etc/login.defs").unwrap_or_default();
    Ok(users::human_users(&passwd, &defs, |h| {
        Path::new(h).is_dir()
    }))
}
