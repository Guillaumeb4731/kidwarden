//! Résolveur filtrant : dnscrypt-proxy, lancé par systemd (service
//! kidwarden-dnscrypt) et piloté par le démon.
//!
//! Le démon écrit la configuration et les règles de dnscrypt-proxy dans
//! /var/lib/kidwarden/dnscrypt, puis redémarre le service, seulement quand ce qui
//! les compose a changé : configuration, listes, réseau. Il l'arrête quand le
//! filtrage est désactivé, et le relance s'il s'est arrêté.

mod render;
mod systemd;

pub use render::LISTEN_V4;

use crate::server::Shared;
use crate::texts as t;
use kidwarden_core::config::Config;
use kidwarden_core::i18n::Text;
use kidwarden_core::lists::Index;
use kidwarden_core::protocol::DnsStatus;
use md5::{Digest, Md5};
use render::Net;
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use systemd::Service;
use tokio::sync::Notify;

pub const DEFAULT_DIR: &str = "/var/lib/kidwarden/dnscrypt";
pub const DEFAULT_UNIT: &str = "kidwarden-dnscrypt.service";
/// Vérification périodique (fichier modifié à la main, réseau, service arrêté).
const TICK: Duration = Duration::from_secs(60);
/// Après un échec du service, on attend avant de le relancer.
const RETRY_AFTER: u64 = 300;
/// Temps laissé à dnscrypt-proxy pour charger les règles et joindre ses serveurs.
const READY_LIMIT: Duration = Duration::from_secs(120);
/// Change quand la façon d'écrire les fichiers change.
const FORMAT: &str = "kidwarden-dnscrypt-2";
const APPLIED: &str = "applied.json";

/// Ce qui est en place (applied.json) : évite de redémarrer le résolveur quand
/// le démon redémarre sans que rien n'ait changé.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Applied {
    fingerprint: String,
    at: u64,
    blocked: u64,
    allowed: u64,
    missing: Vec<String>,
}

pub struct Dns {
    dir: PathBuf,
    /// `None` : fichiers seulement, le service n'est pas piloté (tests).
    service: Option<Service>,
    kick: Arc<Notify>,
    inner: Mutex<State>,
}

struct State {
    status: DnsStatus,
    applied: Option<Applied>,
    retry_at: u64,
}

fn fingerprint(config: &Config, index: &Index, gen_dir: &Path, net: Net) -> String {
    let f = &config.filtering;
    let data = serde_json::to_vec(&(
        FORMAT,
        env!("CARGO_PKG_VERSION"),
        f,
        &config.safesearch,
        // les règles elles-mêmes : elles changent avec le code, pas seulement avec la
        // configuration
        render::cloaking(&config.safesearch),
        &config.dns,
        (&index.fingerprint, index.created),
        gen_dir,
        net,
    ))
    .expect("empreinte sérialisable");
    Md5::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Attend que les comptes de la machine ne soient plus ceux de `seen`.
async fn accounts_changed(seen: crate::accounts::Stamp) {
    while crate::accounts::stamp() == seen {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// dnscrypt-proxy est-il installé ? (le service le cherche dans ces dossiers)
fn installed() -> bool {
    ["/usr/local/sbin", "/usr/local/bin", "/usr/sbin", "/usr/bin"]
        .iter()
        .any(|d| Path::new(d).join("dnscrypt-proxy").is_file())
}

impl Dns {
    pub fn open(
        dir: PathBuf,
        unit: Option<String>,
        kick: Arc<Notify>,
    ) -> std::io::Result<Arc<Self>> {
        fs::create_dir_all(&dir)?;
        let applied: Option<Applied> = fs::read(dir.join(APPLIED))
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok());
        let mut status = DnsStatus::default();
        if let Some(a) = &applied {
            status.applied = Some(a.at);
            status.blocked = a.blocked;
            status.allowed = a.allowed;
            status.missing = a.missing.clone();
        }
        Ok(Arc::new(Self {
            dir,
            service: unit.map(Service::new),
            kick,
            inner: Mutex::new(State {
                status,
                applied,
                retry_at: 0,
            }),
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Demande une vérification tout de suite (configuration enregistrée, listes
    /// mises à jour).
    pub fn kick(&self) {
        self.kick.notify_one();
    }

    pub fn status(&self) -> DnsStatus {
        self.lock().status.clone()
    }

    pub async fn run(self: Arc<Self>, shared: Arc<Shared>) {
        let config = shared.store.lock().await.config().clone();
        shared.hours.restore(&config);
        loop {
            let accounts = crate::accounts::stamp();
            self.apply(&shared).await;
            tokio::select! {
                _ = self.kick.notified() => {
                    // regrouper les demandes rapprochées
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                // l'invité, et un administrateur qui perd ses droits, sont filtrés aussitôt
                _ = accounts_changed(accounts) => {}
                _ = tokio::time::sleep(TICK) => {}
            }
        }
    }

    fn fail(&self, e: Text) {
        eprintln!("{}", e.context("dns"));
        let mut s = self.lock();
        s.status.last_error = Some(e);
        s.retry_at = crate::lists::now() + RETRY_AFTER;
    }

    async fn refresh_state(&self) {
        if let Some(svc) = &self.service {
            let state = svc.state().await;
            let mut s = self.lock();
            match state {
                Ok(st) => s.status.service = Some(st),
                Err(e) => {
                    s.status.service = None;
                    s.status.last_error = Some(e);
                }
            }
        }
    }

    /// Résolveur d'abord, puis pare-feu : les requêtes DNS des comptes filtrés ne
    /// lui sont renvoyées qu'une fois ses règles en place. Sauf si rien ne protège
    /// encore (démarrage) : mieux vaut un DNS en attente que des comptes non filtrés.
    async fn apply(&self, shared: &Shared) {
        let input = self.apply_dns(shared).await;
        Self::apply_firewall(shared, input).await;
    }

    async fn apply_firewall(shared: &Shared, input: Option<crate::firewall::Input>) {
        let uncounted = {
            let store = shared.store.lock().await;
            store.config().time_limits.uncounted_addresses.clone()
        };
        shared
            .firewall
            .apply(input, shared.hours.web_blocked(), uncounted)
            .await;
    }

    async fn apply_dns(&self, shared: &Shared) -> Option<crate::firewall::Input> {
        let mut config = {
            let mut store = shared.store.lock().await;
            store.refresh();
            store.config().clone()
        };
        // empreintes calculées sur la forme normale : la liste par défaut n'est pas
        // triée, et son premier enregistrement ne doit pas redémarrer le résolveur
        config.normalize();
        let index = shared.lists.index();
        let gen_dir = shared.lists.current_dir();
        let net = Net::detect();
        let now = crate::lists::now();
        {
            let mut s = self.lock();
            s.status.listen = net.listen();
        }

        let ready = match (index, gen_dir) {
            _ if !config.filtering.enabled => Err(t::filtering_disabled()),
            (Some(i), Some(g)) => Ok((i, g)),
            _ => Err(t::lists_not_downloaded()),
        };
        let (index, gen_dir) = match ready {
            Ok(r) => r,
            Err(reason) => {
                {
                    let mut s = self.lock();
                    s.status.wanted = false;
                    s.status.reason = Some(reason.clone());
                    s.status.responding = false;
                }
                if let Some(svc) = &self.service {
                    if matches!(svc.state().await.as_deref(), Ok("active" | "activating")) {
                        match svc.stop().await {
                            Ok(()) => eprintln!("{}", t::resolver_stopped(&reason)),
                            Err(e) => self.fail(e),
                        }
                    }
                }
                self.refresh_state().await;
                return None;
            }
        };
        let input = crate::firewall::Input {
            config: config.clone(),
            index: index.clone(),
            gen_dir: gen_dir.clone(),
            v6_loopback: net.v6_loopback,
        };
        {
            let mut s = self.lock();
            s.status.wanted = true;
            s.status.reason = None;
        }

        if !shared.firewall.active() {
            Self::apply_firewall(shared, Some(input.clone())).await;
        }

        let fp = fingerprint(&config, &index, &gen_dir, net);
        let changed = self
            .lock()
            .applied
            .as_ref()
            .is_none_or(|a| a.fingerprint != fp)
            || !self.dir.join(render::CONFIG_FILE).is_file();
        if changed {
            let dir = self.dir.clone();
            let written = tokio::task::spawn_blocking(move || {
                render::write_all(&dir, &config, &gen_dir, &index, net)
            })
            .await;
            let w = match written {
                Ok(Ok(w)) => w,
                Ok(Err(e)) => {
                    self.fail(Text::ctx(self.dir.display(), e));
                    return Some(input);
                }
                Err(e) => {
                    self.fail(t::preparing_rules().colon(e));
                    return Some(input);
                }
            };
            eprintln!("{}", t::rules_ready(w.blocked, w.allowed));
            for m in &w.missing {
                eprintln!("{}", t::category_missing(m));
            }
            let applied = Applied {
                fingerprint: fp,
                at: now,
                blocked: w.blocked,
                allowed: w.allowed,
                missing: w.missing,
            };
            let tmp = self.dir.join(format!(".{APPLIED}.tmp"));
            let saved = fs::write(
                &tmp,
                serde_json::to_vec_pretty(&applied).expect("sérialisable"),
            )
            .and_then(|()| fs::rename(&tmp, self.dir.join(APPLIED)));
            if let Err(e) = saved {
                eprintln!("dns : {APPLIED} : {e}");
            }
            {
                let mut s = self.lock();
                s.status.applied = Some(now);
                s.status.blocked = applied.blocked;
                s.status.allowed = applied.allowed;
                s.status.missing = applied.missing.clone();
                s.status.last_error = None;
                s.applied = Some(applied);
                s.retry_at = 0;
            }
            if let Some(svc) = &self.service {
                self.launch(svc, true).await;
            }
        } else if let Some(svc) = &self.service {
            let state = svc.state().await;
            let retry_at = self.lock().retry_at;
            match state {
                Ok(st) if st == "active" || st == "activating" => {}
                Ok(_) if now < retry_at => {}
                Ok(_) => self.launch(svc, false).await,
                Err(e) => self.fail(e),
            }
        }
        self.refresh_state().await;
        let probe: SocketAddr = render::LISTEN_V4.parse().expect("adresse valable");
        let responding = systemd::probe(probe).await;
        self.lock().status.responding = responding;
        Some(input)
    }

    /// (Re)démarre le service et attend qu'il réponde.
    async fn launch(&self, svc: &Service, restart: bool) {
        if !installed() {
            return self.fail(t::dnscrypt_missing());
        }
        let started = if restart {
            svc.restart().await
        } else {
            svc.start().await
        };
        if let Err(e) = started {
            return self.fail(e);
        }
        let probe: SocketAddr = render::LISTEN_V4.parse().expect("adresse valable");
        let ready = tokio::select! {
            r = svc.wait_ready(probe, READY_LIMIT) => r,
            _ = self.kick.notified() => {
                // un nouveau changement est arrivé : il passe avant l'attente
                self.kick.notify_one();
                return;
            }
        };
        match ready {
            Ok(()) => {
                if restart {
                    eprintln!("{}", t::resolver_restarted());
                } else {
                    eprintln!("{}", t::resolver_started());
                }
                let mut s = self.lock();
                s.status.last_error = None;
                s.retry_at = 0;
            }
            Err(e) => self.fail(e),
        }
    }
}
