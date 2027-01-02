//! Résolveurs filtrants : un dnscrypt-proxy par profil, lancé par systemd (service
//! kidwarden-dnscrypt@PROFIL) et piloté par le démon.
//!
//! Le démon écrit la configuration et les règles de chaque profil en usage dans
//! /var/lib/kidwarden/dnscrypt/PROFIL, puis redémarre son service, seulement quand ce qui
//! les compose a changé : configuration, listes, réseau.
//!
//! Un résolveur en liste noire garde près de 300 Mo de noms en mémoire : seuls tournent
//! ceux des profils dont un compte a une session. Quand plus personne n'en a, le dernier
//! reste prêt. Sans résolveur, les requêtes d'un compte filtré sont refusées : rien ne
//! passe sans filtre.

mod render;
mod systemd;

pub use render::{ADDR, Slots, relay_port, resolver_port};

use crate::server::Shared;
use crate::texts as t;
use kidwarden_core::config::{Config, Profile, is_valid_profile_id};
use kidwarden_core::i18n::Text;
use kidwarden_core::lists::Index;
use kidwarden_core::protocol::{DnsStatus, ResolverStatus};
use md5::{Digest, Md5};
use render::Net;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use systemd::Service;
use tokio::sync::Notify;

pub const DEFAULT_DIR: &str = "/var/lib/kidwarden/dnscrypt";
/// Modèle de service : le profil vient après « @ ».
pub const DEFAULT_UNIT: &str = "kidwarden-dnscrypt@.service";
/// Service unique des versions sans profils (jusqu'à la 0.1.0).
pub const OLD_UNIT: &str = "kidwarden-dnscrypt.service";
/// Fichiers de ces versions, directement dans `DEFAULT_DIR`.
const OLD_FILES: &[&str] = &[
    "allowed-names.txt",
    "applied.json",
    "blocked-names.txt",
    "cloaking-rules.txt",
    "dnscrypt-proxy.toml",
];
/// Vérification périodique (fichier modifié à la main, réseau, service arrêté).
const TICK: Duration = Duration::from_secs(60);
/// Après un échec du service, on attend avant de le relancer.
const RETRY_AFTER: u64 = 300;
/// Temps laissé à dnscrypt-proxy pour charger les règles et joindre ses serveurs.
const READY_LIMIT: Duration = Duration::from_secs(120);
/// Change quand la façon d'écrire les fichiers change.
const FORMAT: &str = "kidwarden-dnscrypt-3";
const APPLIED: &str = "applied.json";
const SLOTS: &str = "profiles.json";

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

/// Gardé entre deux démarrages du démon (profiles.json).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    /// Emplacements : ils ne changent pas tant que le profil existe, pour qu'en ajouter
    /// un ne redémarre pas les autres.
    slots: Slots,
    /// Profils des dernières sessions ouvertes.
    last: BTreeSet<String>,
}

pub struct Dns {
    dir: PathBuf,
    /// Modèle de service ; `None` : fichiers seulement, rien n'est piloté (tests).
    unit: Option<String>,
    kick: Arc<Notify>,
    inner: Mutex<State>,
}

struct State {
    status: DnsStatus,
    known: Known,
    applied: BTreeMap<String, Applied>,
    retry_at: BTreeMap<String, u64>,
}

/// Donne un emplacement à chaque profil ; ceux qui en ont un le gardent.
fn assign(slots: &Slots, profiles: &BTreeSet<String>) -> Slots {
    let mut out: Slots = slots.clone();
    out.retain(|p, _| profiles.contains(p));
    for p in profiles {
        if !out.contains_key(p) {
            let free = (0..).find(|n| !out.values().any(|v| v == n));
            out.insert(p.clone(), free.expect("toujours un libre"));
        }
    }
    out
}

/// Profils dont le résolveur doit tourner : ceux des sessions ouvertes ; sinon les
/// derniers, et à défaut celui de tout le monde.
fn running(
    connected: BTreeSet<String>,
    last: &BTreeSet<String>,
    used: &BTreeSet<String>,
    default: &str,
) -> BTreeSet<String> {
    if !connected.is_empty() {
        return connected;
    }
    let kept: BTreeSet<String> = last.intersection(used).cloned().collect();
    if kept.is_empty() {
        [default.to_owned()].into()
    } else {
        kept
    }
}

fn unit_name(template: &str, profile: &str) -> String {
    template.replacen('@', &format!("@{profile}"), 1)
}

/// Écriture atomique d'un petit fichier JSON.
fn save(path: &Path, value: &impl Serialize) {
    let tmp = path.with_extension("json.tmp");
    let saved = fs::write(
        &tmp,
        serde_json::to_vec_pretty(value).expect("sérialisable"),
    )
    .and_then(|()| fs::rename(&tmp, path));
    if let Err(e) = saved {
        eprintln!("dns : {} : {e}", path.display());
    }
}

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn fingerprint(
    (f, dns): (&Profile, &kidwarden_core::config::Dns),
    index: &Index,
    gen_dir: &Path,
    net: Net,
    slot: u16,
) -> String {
    let data = serde_json::to_vec(&(
        FORMAT,
        env!("CARGO_PKG_VERSION"),
        f,
        // les règles elles-mêmes : elles changent avec le code, pas seulement avec la
        // configuration
        render::cloaking(&f.safesearch),
        dns,
        (&index.fingerprint, index.created),
        gen_dir,
        net,
        slot,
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
        let known: Known = load(&dir.join(SLOTS)).unwrap_or_default();
        let applied = known
            .slots
            .keys()
            .filter_map(|p| Some((p.clone(), load(&dir.join(p).join(APPLIED))?)))
            .collect();
        for f in OLD_FILES {
            let _ = fs::remove_file(dir.join(f));
        }
        Ok(Arc::new(Self {
            dir,
            unit,
            kick,
            inner: Mutex::new(State {
                status: DnsStatus::default(),
                known,
                applied,
                retry_at: BTreeMap::new(),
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
        if self.unit.is_some() {
            // encore en mémoire après la mise à jour qui l'a remplacé
            let _ = Service::new(OLD_UNIT.to_owned()).stop().await;
        }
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

    fn fail(&self, profile: &str, e: Text) {
        eprintln!("{}", e.context(profile).context("dns"));
        let mut s = self.lock();
        s.status.last_error = Some(e.context(profile));
        s.retry_at
            .insert(profile.to_owned(), crate::lists::now() + RETRY_AFTER);
    }

    fn service(&self, profile: &str) -> Option<Service> {
        let unit = self.unit.as_ref()?;
        Some(Service::new(unit_name(unit, profile)))
    }

    /// Arrête les résolveurs de ces profils, s'ils tournent.
    async fn stop(&self, profiles: impl IntoIterator<Item = &String>, reason: Option<&Text>) {
        for p in profiles {
            let Some(svc) = self.service(p) else { return };
            if !matches!(svc.state().await.as_deref(), Ok("active" | "activating")) {
                continue;
            }
            match svc.stop().await {
                Ok(()) => {
                    let why = reason.cloned().unwrap_or_else(t::no_session);
                    eprintln!("{}", t::resolver_stopped(p, &why));
                }
                Err(e) => self.fail(p, e),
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
        let ready = match (index, gen_dir) {
            _ if !config.filtering.enabled => Err(t::filtering_disabled()),
            (Some(i), Some(g)) => Ok((i, g)),
            _ => Err(t::lists_not_downloaded()),
        };
        let (index, gen_dir) = match ready {
            Ok(r) => r,
            Err(reason) => {
                let all: Vec<String> = {
                    let mut s = self.lock();
                    s.status = DnsStatus {
                        reason: Some(reason.clone()),
                        ..DnsStatus::default()
                    };
                    s.known.slots.keys().cloned().collect()
                };
                self.stop(&all, Some(&reason)).await;
                return None;
            }
        };

        let used: BTreeSet<String> = config
            .used_profiles()
            .into_keys()
            .map(str::to_owned)
            .collect();
        let wanted = self.wanted(&config, &used).await;
        let (slots, removed) = self.update_known(&config, &wanted);
        self.stop(&removed, None).await;
        for p in &removed {
            // un de nos dossiers : le nom est vérifié avant d'effacer
            if is_valid_profile_id(p) {
                let _ = fs::remove_dir_all(self.dir.join(p));
            }
        }

        let input = crate::firewall::Input {
            config: config.clone(),
            index: index.clone(),
            gen_dir: gen_dir.clone(),
            v6_loopback: net.v6_loopback,
            slots: slots.clone(),
        };
        {
            let mut s = self.lock();
            s.status.wanted = true;
            s.status.reason = None;
        }
        if !shared.firewall.active() {
            Self::apply_firewall(shared, Some(input.clone())).await;
        }

        // ceux qui ne servent plus d'abord : leur mémoire est rendue avant d'en prendre
        let idle: Vec<String> = slots
            .keys()
            .filter(|p| !wanted.contains(*p))
            .cloned()
            .collect();
        self.stop(&idle, None).await;
        // ceux des sessions ouvertes sont préparés et lancés avant les autres
        let mut launched = Vec::new();
        for p in wanted.iter().chain(used.difference(&wanted)) {
            let source = Source {
                index: &index,
                gen_dir: &gen_dir,
                net,
                slot: slots[p],
            };
            let Some(changed) = self.prepare(p, &config, source, now).await else {
                continue;
            };
            if !wanted.contains(p) {
                continue;
            }
            self.count_rules(&wanted);
            let Some(svc) = self.service(p) else { continue };
            if changed {
                launched.extend(self.launch(p, &svc, true).await.then_some((p, svc, true)));
                continue;
            }
            let retry_at = self.lock().retry_at.get(p).copied().unwrap_or(0);
            match svc.state().await.as_deref() {
                Ok("active" | "activating") => {}
                Ok(_) if now < retry_at => {}
                Ok(_) => {
                    launched.extend(self.launch(p, &svc, false).await.then_some((p, svc, false)));
                }
                Err(e) => self.fail(p, e.clone()),
            }
        }
        for (p, svc, restart) in launched {
            if !self.wait_ready(p, &svc, slots[p], restart).await {
                break;
            }
        }
        self.refresh_status(&wanted, &used, &slots, net).await;
        Some(input)
    }

    /// Profils dont le résolveur doit tourner.
    async fn wanted(&self, config: &Config, used: &BTreeSet<String>) -> BTreeSet<String> {
        if self.unit.is_none() {
            return used.clone();
        }
        let c = config.clone();
        let connected = tokio::task::spawn_blocking(move || {
            crate::accounts::read(&c).map(|a| a.connected_profiles(&c))
        })
        .await
        .unwrap_or_else(|e| Err(Text::raw(e.to_string())));
        match connected {
            Ok(c) => running(
                c,
                &self.lock().known.last,
                used,
                &config.filtering.default_profile,
            ),
            // comptes illisibles : tous, plutôt qu'un enfant sans réseau
            Err(e) => {
                eprintln!("{}", e.context("dns"));
                used.clone()
            }
        }
    }

    /// Emplacements à jour, et profils supprimés depuis la dernière fois.
    fn update_known(&self, config: &Config, last: &BTreeSet<String>) -> (Slots, Vec<String>) {
        let profiles: BTreeSet<String> = config.profiles.keys().cloned().collect();
        let mut s = self.lock();
        let removed: Vec<String> = s
            .known
            .slots
            .keys()
            .filter(|p| !profiles.contains(*p))
            .cloned()
            .collect();
        for p in &removed {
            s.applied.remove(p);
            s.retry_at.remove(p);
        }
        let known = Known {
            slots: assign(&s.known.slots, &profiles),
            last: last.clone(),
        };
        if known != s.known {
            save(&self.dir.join(SLOTS), &known);
            s.known = known;
        }
        (s.known.slots.clone(), removed)
    }

    /// Écrit les fichiers d'un profil s'ils ont changé ; `None` : échec.
    async fn prepare(&self, p: &str, config: &Config, src: Source<'_>, now: u64) -> Option<bool> {
        let profile = config.profiles.get(p)?.clone();
        let (net, slot) = (src.net, src.slot);
        let fp = fingerprint((&profile, &config.dns), src.index, src.gen_dir, net, slot);
        let dir = self.dir.join(p);
        let same = self
            .lock()
            .applied
            .get(p)
            .is_some_and(|a| a.fingerprint == fp);
        if same && dir.join(render::CONFIG_FILE).is_file() {
            return Some(false);
        }
        let (dns, gen_dir, index) = (
            config.dns.clone(),
            src.gen_dir.to_owned(),
            src.index.clone(),
        );
        let to = dir.clone();
        let written = tokio::task::spawn_blocking(move || {
            render::write_all(&to, (&profile, &dns), &gen_dir, &index, net, slot)
        })
        .await;
        let w = match written {
            Ok(Ok(w)) => w,
            Ok(Err(e)) => {
                self.fail(p, Text::ctx(dir.display(), e));
                return None;
            }
            Err(e) => {
                self.fail(p, t::preparing_rules().colon(e));
                return None;
            }
        };
        eprintln!("{}", t::rules_ready(p, w.blocked, w.allowed));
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
        save(&dir.join(APPLIED), &applied);
        let mut s = self.lock();
        s.applied.insert(p.to_owned(), applied);
        s.retry_at.remove(p);
        s.status.last_error = None;
        Some(true)
    }

    async fn refresh_status(
        &self,
        wanted: &BTreeSet<String>,
        used: &BTreeSet<String>,
        slots: &Slots,
        net: Net,
    ) {
        let mut profiles = Vec::new();
        let mut service = None;
        let mut failed = None;
        for p in wanted.union(used) {
            let on = wanted.contains(p);
            if let Some(svc) = self.service(p).filter(|_| on) {
                match svc.state().await {
                    // le moins bon état l'emporte
                    Ok(st) if service.is_none() || st != "active" => service = Some(st),
                    Ok(_) => {}
                    Err(e) => failed = Some(e),
                }
            }
            let applied = self.lock().applied.get(p).cloned().unwrap_or_default();
            profiles.push(ResolverStatus {
                profile: p.clone(),
                wanted: on,
                responding: on && systemd::probe((ADDR, resolver_port(slots[p])).into()).await,
                blocked: applied.blocked,
                allowed: applied.allowed,
            });
        }
        self.count_rules(wanted);
        let mut s = self.lock();
        s.status.service = service;
        s.status.listen = wanted.iter().flat_map(|p| net.listen(slots[p])).collect();
        s.status.responding = profiles.iter().all(|p| !p.wanted || p.responding);
        s.status.profiles = profiles;
        if failed.is_some() {
            s.status.last_error = failed;
        }
    }

    /// Règles en service, tous profils en route confondus.
    fn count_rules(&self, wanted: &BTreeSet<String>) {
        let mut guard = self.lock();
        let s = &mut *guard;
        let applied = || wanted.iter().filter_map(|p| s.applied.get(p));
        let missing: BTreeSet<String> = applied().flat_map(|a| a.missing.clone()).collect();
        s.status.applied = applied().map(|a| a.at).max();
        s.status.blocked = applied().map(|a| a.blocked).sum();
        s.status.allowed = applied().map(|a| a.allowed).sum();
        s.status.missing = missing.into_iter().collect();
    }

    /// (Re)démarre un résolveur ; faux : échec, déjà signalé.
    async fn launch(&self, p: &str, svc: &Service, restart: bool) -> bool {
        let started = if !installed() {
            Err(t::dnscrypt_missing())
        } else if restart {
            svc.restart().await
        } else {
            svc.start().await
        };
        started.map_err(|e| self.fail(p, e)).is_ok()
    }

    /// Attend qu'un résolveur réponde ; faux : un changement est arrivé, il passe avant.
    async fn wait_ready(&self, p: &str, svc: &Service, slot: u16, restart: bool) -> bool {
        let probe: SocketAddr = (ADDR, resolver_port(slot)).into();
        let ready = tokio::select! {
            r = svc.wait_ready(probe, READY_LIMIT) => r,
            _ = self.kick.notified() => {
                self.kick.notify_one();
                return false;
            }
            // quelqu'un d'autre ouvre ou ferme une session : ne pas le faire attendre
            _ = accounts_changed(crate::accounts::stamp()) => return false,
        };
        match ready {
            Ok(()) => {
                if restart {
                    eprintln!("{}", t::resolver_restarted(p));
                } else {
                    eprintln!("{}", t::resolver_started(p));
                }
                let mut s = self.lock();
                s.status.last_error = None;
                s.retry_at.remove(p);
            }
            Err(e) => self.fail(p, e),
        }
        true
    }
}

/// Ce dont sont faites les règles d'un profil.
#[derive(Clone, Copy)]
struct Source<'a> {
    index: &'a Index,
    gen_dir: &'a Path,
    net: Net,
    slot: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn emplacements() {
        let a = assign(&Slots::new(), &set(&["ado", "enfant"]));
        assert_eq!((a["ado"], a["enfant"]), (0, 1));
        // un nouveau profil ne déplace pas les autres, et reprend une place libérée
        let b = assign(&a, &set(&["enfant", "aaa", "zzz"]));
        assert_eq!((b["enfant"], b["aaa"], b["zzz"]), (1, 0, 2));
    }

    #[test]
    fn resolveurs_en_route() {
        let used = set(&["ado", "enfant"]);
        let go = |on: &[&str], last: &[&str]| running(set(on), &set(last), &used, "ado");
        // seulement ceux des sessions ouvertes
        assert_eq!(go(&["enfant"], &["ado"]), set(&["enfant"]));
        assert_eq!(go(&["ado", "enfant"], &[]), used);
        // plus personne : le dernier reste prêt, sauf s'il ne sert plus
        assert_eq!(go(&[], &["enfant"]), set(&["enfant"]));
        assert_eq!(go(&[], &["supprime"]), set(&["ado"]));
        assert_eq!(
            unit_name(DEFAULT_UNIT, "ado"),
            "kidwarden-dnscrypt@ado.service"
        );
    }
}
