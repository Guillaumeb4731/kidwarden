//! Pare-feu : la table nftables `inet kidwarden`.
//!
//! Remplace `nftablesreload` et `nftablesbuild` du script CTparental, pour la
//! partie filtrage. Pour chaque compte filtré :
//! - ses requêtes DNS (port 53) sont renvoyées au résolveur filtrant ;
//! - DNS-over-TLS et DNS-over-QUIC (port 853), qui le contourneraient, sont rejetés ;
//! - les adresses bloquées de la configuration sont rejetées, puis celles des
//!   catégories bloquées, sauf celles que la configuration permet ;
//! - en liste blanche stricte, seules les adresses données par le résolveur (voir
//!   relay.rs) et celles de la configuration sont joignables.
//!
//! Est filtré tout uid de compte humain, connu ou non, sauf les comptes privilégiés
//! (voir accounts.rs).
//!
//! La table est rechargée d'un bloc (`nft -f -`, une transaction) et seulement
//! quand ce qui la compose a changé.

use crate::relay::{self, Gate, Relay};
use crate::texts as t;
use kidwarden_core::config::{Config, Mode, parse_v4, parse_v6};
use kidwarden_core::i18n::Text;
use kidwarden_core::lists::Index;
use kidwarden_core::protocol::{FirewallStatus, SystemUser};
use kidwarden_core::users::UidRange;
use md5::{Digest, Md5};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub const TABLE: &str = "inet kidwarden";
/// Change quand la façon d'écrire les règles change.
const FORMAT: &str = "kidwarden-nft-5";

/// Ce dont dépendent les règles.
#[derive(Clone)]
pub struct Input {
    pub config: Config,
    pub index: Index,
    pub gen_dir: PathBuf,
    /// Le résolveur écoute aussi sur [::1]:54.
    pub v6_loopback: bool,
}

/// Adresses et réseaux.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Nets {
    pub v4: BTreeSet<(Ipv4Addr, u8)>,
    pub v6: BTreeSet<(Ipv6Addr, u8)>,
}

impl Nets {
    pub fn parse(list: &[String]) -> Self {
        Self {
            v4: list.iter().filter_map(|a| parse_v4(a.trim())).collect(),
            v6: list.iter().filter_map(|a| parse_v6(a.trim())).collect(),
        }
    }

    pub fn contains(&self, addr: IpAddr) -> bool {
        match addr {
            IpAddr::V4(a) => self.v4.iter().any(|(net, len)| {
                (u32::from(a) ^ u32::from(*net)).leading_zeros() >= u32::from(*len)
            }),
            IpAddr::V6(a) => self.v6.iter().any(|(net, len)| {
                (u128::from(a) ^ u128::from(*net)).leading_zeros() >= u32::from(*len)
            }),
        }
    }
}

/// Les règles à charger.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Comptes filtrés.
    pub uids: Vec<UidRange>,
    /// Comptes dont le temps de navigation est épuisé : tout le réseau coupé,
    /// sauf la boucle locale et `uncounted`.
    pub web_blocked: Vec<u32>,
    pub uncounted: Nets,
    /// Bloquées par la configuration, même si elles sont dans `allowed`.
    pub denied: Nets,
    /// Bloquées par les catégories, sauf celles de `allowed`.
    pub blocked: Nets,
    pub allowed: Nets,
    pub v6_loopback: bool,
    /// Liste blanche stricte : seules sont joignables `allowed` et les adresses que
    /// donne le résolveur.
    pub strict: bool,
}

/// Seules les adresses permises sont-elles joignables ?
fn strict(config: &Config) -> bool {
    config.filtering.mode == Mode::Whitelist && config.filtering.strict_whitelist
}

/// Comptes filtrés : tous les comptes humains, sauf les privilégiés.
pub fn filtered(config: &Config, users: &[SystemUser]) -> Vec<SystemUser> {
    users
        .iter()
        .filter(|u| !config.is_privileged(u))
        .cloned()
        .collect()
}

/// Lit les adresses des catégories : bloquées en liste noire, permises en liste
/// blanche stricte. En liste blanche simple, le résolveur bloque déjà tout nom non
/// permis et les adresses restent libres.
pub fn plan(input: &Input, uids: Vec<UidRange>) -> std::io::Result<Plan> {
    let f = &input.config.filtering;
    let mut p = Plan {
        uids,
        denied: Nets::parse(&f.blocked_addresses),
        allowed: Nets::parse(&f.allowed_addresses),
        v6_loopback: input.v6_loopback,
        strict: strict(&input.config),
        ..Plan::default()
    };
    let categories: &[String] = match f.mode {
        Mode::Blacklist => &f.blacklist,
        Mode::Whitelist if p.strict => &f.whitelist,
        Mode::Whitelist => &[],
    };
    let nets = if p.strict {
        &mut p.allowed
    } else {
        &mut p.blocked
    };
    for c in categories {
        if !input.index.categories.iter().any(|i| i.name == *c) {
            continue;
        }
        let dir = input.gen_dir.join(c);
        for line in BufReader::new(fs::File::open(dir.join("ipv4"))?).lines() {
            nets.v4.extend(parse_v4(line?.trim()));
        }
        for line in BufReader::new(fs::File::open(dir.join("ipv6"))?).lines() {
            nets.v6.extend(parse_v6(line?.trim()));
        }
    }
    Ok(p)
}

fn elements<A: std::fmt::Display>(set: &BTreeSet<(A, u8)>, full: u8) -> String {
    let mut out = String::new();
    for (i, (a, len)) in set.iter().enumerate() {
        if i > 0 {
            out.push_str(if i % 8 == 0 { ",\n\t\t\t" } else { ", " });
        }
        if *len == full {
            let _ = write!(out, "{a}");
        } else {
            let _ = write!(out, "{a}/{len}");
        }
    }
    out
}

/// Le script nft : la table est supprimée puis recréée dans la même transaction
/// (ses ensembles sont donc vidés). « table … » d'abord : la suppression ne
/// peut pas échouer si elle n'existe pas encore. `learned` : adresses données par le
/// résolveur et secondes qu'il leur reste (liste blanche stricte).
pub fn script(p: &Plan, learned: &[(IpAddr, u64)]) -> String {
    let mut s = format!("table {TABLE}\ndelete table {TABLE}\ntable {TABLE} {{\n");
    s.push_str("\tset filtered {\n\t\ttypeof meta skuid\n\t\tflags interval\n");
    if !p.uids.is_empty() {
        let one = |(a, b): &UidRange| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            }
        };
        let uids: Vec<String> = p.uids.iter().map(one).collect();
        let _ = writeln!(s, "\t\telements = {{ {} }}", uids.join(", "));
    }
    s.push_str("\t}\n");
    s.push_str("\tset web_blocked {\n\t\ttypeof meta skuid\n");
    if !p.web_blocked.is_empty() {
        let uids: Vec<String> = p.web_blocked.iter().map(u32::to_string).collect();
        let _ = writeln!(s, "\t\telements = {{ {} }}", uids.join(", "));
    }
    s.push_str("\t}\n");
    let mut sets = vec![
        ("uncounted", &p.uncounted),
        ("denied", &p.denied),
        ("allowed", &p.allowed),
    ];
    if !p.strict {
        sets.push(("blocked", &p.blocked));
    }
    for (name, nets) in sets {
        for (version, els) in [(4, elements(&nets.v4, 32)), (6, elements(&nets.v6, 128))] {
            let _ = writeln!(
                s,
                "\tset {name}_v{version} {{\n\t\ttype ipv{version}_addr\n\t\tflags interval\n\t\tauto-merge"
            );
            if !els.is_empty() {
                let _ = writeln!(s, "\t\telements = {{ {els} }}");
            }
            s.push_str("\t}\n");
        }
    }
    if p.strict {
        for (name, kind, v4) in [
            ("learned_v4", "ipv4_addr", true),
            ("learned_v6", "ipv6_addr", false),
        ] {
            let _ = writeln!(s, "\tset {name} {{\n\t\ttype {kind}\n\t\tflags timeout");
            let els: Vec<String> = learned
                .iter()
                .filter(|(a, _)| a.is_ipv4() == v4)
                .map(|(a, left)| format!("{a} timeout {left}s"))
                .collect();
            if !els.is_empty() {
                let _ = writeln!(s, "\t\telements = {{ {} }}", els.join(",\n\t\t\t"));
            }
            s.push_str("\t}\n");
        }
    }
    // saut explicite vers les chaînes des comptes filtrés : un paquet sans socket
    // (émis par le noyau) n'a pas d'uid et reste hors du filtrage
    s.push_str(
        "\tchain filter_output {\n\
         \t\ttype filter hook output priority filter; policy accept;\n\
         \t\t# temps de navigation épuisé (horaires)\n\
         \t\tmeta skuid @web_blocked oifname != \"lo\" jump web_over\n\
         \t\tmeta skuid @filtered jump filtered\n\
         \t}\n\
         \tchain web_over {\n\
         \t\t# boucle locale par adresse : une requête DNS redirigée garde son interface\n\
         \t\tip daddr 127.0.0.0/8 return\n\
         \t\tip6 daddr ::1 return\n\
         \t\tip daddr @uncounted_v4 return\n\
         \t\tip6 daddr @uncounted_v6 return\n\
         \t\treject\n\
         \t}\n\
         \tchain filtered {\n\
         \t\t# DNS-over-TLS et DNS-over-QUIC contourneraient le résolveur filtrant\n\
         \t\tmeta l4proto { tcp, udp } th dport 853 reject\n\
         \t\t# requête DNS non redirigée : IPv6 sans boucle locale, ou même port qu'une\n\
         \t\t# requête récente d'un compte non filtré (nat ne voit que les nouvelles connexions)\n\
         \t\tmeta l4proto { tcp, udp } th dport 53 reject\n\
         \t\t# adresses bloquées par la configuration : avant celles qu'elle permet\n\
         \t\toifname != \"lo\" ip daddr @denied_v4 reject\n\
         \t\toifname != \"lo\" ip6 daddr @denied_v6 reject\n",
    );
    s.push_str(if p.strict {
        // connexions déjà ouvertes : une adresse peut se refermer pendant un long
        // téléchargement. Boucle locale : résolveur, impression, recherche sécurisée ;
        // par adresse, car l'interface d'un paquet redirigé reste celle d'origine
        "\t\tct state established accept\n\
         \t\tip daddr 127.0.0.0/8 accept\n\
         \t\tip6 daddr ::1 accept\n\
         \t\tip daddr @allowed_v4 accept\n\
         \t\tip6 daddr @allowed_v6 accept\n\
         \t\tip daddr @learned_v4 accept\n\
         \t\tip6 daddr @learned_v6 accept\n\
         \t\treject\n"
    } else {
        "\t\tip daddr @allowed_v4 accept\n\
         \t\tip6 daddr @allowed_v6 accept\n\
         \t\tip daddr @blocked_v4 reject\n\
         \t\tip6 daddr @blocked_v6 reject\n"
    });
    // en liste blanche stricte, les requêtes passent par le relais
    let port = if p.strict { 55 } else { 54 };
    let _ = write!(
        s,
        "\t}}\n\
         \tchain dns_output {{\n\
         \t\ttype nat hook output priority dstnat; policy accept;\n\
         \t\tmeta skuid @filtered jump filtered_dns\n\
         \t}}\n\
         \tchain filtered_dns {{\n\
         \t\tmeta nfproto ipv4 meta l4proto {{ tcp, udp }} th dport 53 dnat ip to 127.0.0.10:{port}\n",
    );
    if p.v6_loopback {
        let _ = writeln!(
            s,
            "\t\tmeta nfproto ipv6 meta l4proto {{ tcp, udp }} th dport 53 dnat ip6 to [::1]:{port}"
        );
    }
    s.push_str("\t}\n}\n");
    s
}

fn nft_binary() -> Option<PathBuf> {
    ["/usr/sbin/nft", "/usr/bin/nft", "/sbin/nft"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Dernières règles chargées, reprises au démarrage de la machine avant le réseau
/// (`kidwarden-firewall.service`) : le démon, lui, démarre après.
pub const SAVED: &str = "/var/lib/kidwarden/firewall.nft";

/// Écriture atomique : une coupure ne doit pas laisser des règles tronquées.
fn save(path: &Path, script: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("nft.tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(script.as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, path)
}

/// `kidwardend --load-firewall`. Rien d'enregistré : rien à faire.
pub fn load_saved() -> Result<(), Text> {
    match fs::read_to_string(SAVED) {
        Ok(script) => nft_load(&script),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Text::ctx(SAVED, e)),
    }
}

/// Charge un script par `nft -f -`.
pub fn nft_load(text: &str) -> Result<(), Text> {
    let nft = nft_binary().ok_or_else(t::nft_missing)?;
    let mut child = Command::new(nft)
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Text::ctx("nft", e))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let written = stdin.write_all(text.as_bytes());
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| Text::ctx("nft", e))?;
    if out.status.success() {
        written.map_err(|e| Text::ctx("nft", e))
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(Text::ctx(
            "nft",
            err.lines().take(6).collect::<Vec<_>>().join(" / "),
        ))
    }
}

/// La table existe-t-elle ? (`-t` : sans le contenu des ensembles)
fn table_exists() -> bool {
    nft_binary().is_some_and(|nft| {
        Command::new(nft)
            .args(["-t", "list", "table", "inet", "kidwarden"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// Ce qui contourne le filtrage par DNS sur cette machine.
pub fn warnings(nsswitch: &str) -> Vec<Text> {
    let mut out = Vec::new();
    let hosts = nsswitch
        .lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .find_map(|l| l.trim().strip_prefix("hosts:"));
    if hosts.is_some_and(|h| h.split_whitespace().any(|w| w == "resolve")) {
        out.push(t::resolve_bypass());
    }
    out
}

pub struct Firewall {
    managed: bool,
    inner: Mutex<State>,
    /// Adresses ouvertes et relais DNS de la liste blanche stricte.
    gate: Arc<Gate>,
    relay: tokio::sync::Mutex<Option<Relay>>,
}

#[derive(Default)]
struct State {
    status: FirewallStatus,
    fingerprint: Option<String>,
    /// Empreinte des noms permis : ses changements referment les adresses ouvertes.
    names: Option<String>,
}

fn digest(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Ce qui décide des noms permis en liste blanche.
fn names_fingerprint(i: &Input) -> String {
    let f = &i.config.filtering;
    digest(
        &serde_json::to_vec(&(
            &f.whitelist,
            &f.allowed_domains,
            &i.config.safesearch,
            (&i.index.fingerprint, i.index.created),
        ))
        .expect("empreinte sérialisable"),
    )
}

fn fingerprint(
    input: Option<&Input>,
    uids: &[UidRange],
    web_blocked: &[u32],
    uncounted: &[String],
) -> String {
    let parts = input.map(|i| {
        (
            i.config.filtering.mode,
            &i.config.filtering.blacklist,
            (&i.index.fingerprint, i.index.created),
            &i.gen_dir,
            i.v6_loopback,
            strict(&i.config).then(|| names_fingerprint(i)),
            &i.config.filtering.allowed_addresses,
            &i.config.filtering.blocked_addresses,
        )
    });
    let data = serde_json::to_vec(&(FORMAT, parts, uids, web_blocked, uncounted))
        .expect("empreinte sérialisable");
    digest(&data)
}

impl Firewall {
    pub fn new(managed: bool) -> Self {
        Self {
            managed,
            inner: Mutex::new(State {
                status: FirewallStatus {
                    managed,
                    ..FirewallStatus::default()
                },
                fingerprint: None,
                names: None,
            }),
            gate: Gate::new(),
            relay: tokio::sync::Mutex::new(None),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> FirewallStatus {
        self.lock().status.clone()
    }

    /// Des règles chargées par ce démon sont en place.
    pub fn active(&self) -> bool {
        self.lock().status.active
    }

    fn fail(&self, e: Text) {
        eprintln!("{}", e.context(t::firewall()));
        let mut s = self.lock();
        s.status.last_error = Some(e);
        // on réessaiera au passage suivant
        s.fingerprint = None;
    }

    /// Démarre ou arrête le relais DNS de la liste blanche stricte.
    async fn update_relay(&self, input: Option<&Input>) -> Result<(), Text> {
        let mut relay = self.relay.lock().await;
        let Some(input) = input.filter(|i| strict(&i.config)) else {
            *relay = None;
            self.gate.clear();
            self.lock().names = None;
            return Ok(());
        };
        let names = Some(names_fingerprint(input));
        if self.lock().names != names {
            self.gate.clear();
            self.lock().names = names;
        }
        let parse = |a: &str| a.parse::<SocketAddr>().expect("adresse valable");
        let mut listen = vec![parse(relay::LISTEN_V4)];
        if input.v6_loopback {
            listen.push(parse(relay::LISTEN_V6));
        }
        if !relay.as_ref().is_some_and(|r| r.serves(&listen)) {
            // l'ancien libère ses ports d'abord
            *relay = None;
            let upstream = parse(crate::dns::LISTEN_V4);
            let started = Relay::start(&listen, upstream, &self.gate).await;
            *relay = Some(started.map_err(|e| e.context(t::dns_relay()))?);
        }
        Ok(())
    }

    /// Met la table en place, ou la retire quand il n'y a ni filtrage (`None`) ni
    /// compte sans navigation. `uncounted` : adresses que ces comptes gardent.
    pub async fn apply(
        &self,
        input: Option<Input>,
        web_blocked: Vec<u32>,
        mut uncounted: Vec<String>,
    ) {
        if web_blocked.is_empty() {
            uncounted.clear();
        }
        self.lock().status.warnings =
            warnings(&fs::read_to_string("/etc/nsswitch.conf").unwrap_or_default());
        if !self.managed {
            return;
        }
        // sans relais, la table stricte est chargée quand même : mieux vaut un DNS en
        // panne, et signalé, que des adresses libres
        let relay = self.update_relay(input.as_ref()).await;
        if input.is_none() && web_blocked.is_empty() {
            let _ = fs::remove_file(SAVED);
            let had = self.lock().status.active;
            if had
                || tokio::task::spawn_blocking(table_exists)
                    .await
                    .unwrap_or(true)
            {
                let removed = tokio::task::spawn_blocking(|| {
                    nft_load(&format!("table {TABLE}\ndelete table {TABLE}\n"))
                })
                .await
                .unwrap_or_else(|e| Err(Text::raw(e.to_string())));
                match removed {
                    Ok(()) => eprintln!("{}", t::firewall_removed()),
                    Err(e) => return self.fail(e),
                }
            }
            let mut s = self.lock();
            s.status.active = false;
            s.status.filtered_users.clear();
            s.status.blocked_ipv4 = 0;
            s.status.blocked_ipv6 = 0;
            s.status.strict = false;
            s.status.last_error = None;
            s.fingerprint = None;
            return;
        }

        let (users, uids) = match &input {
            None => Default::default(),
            Some(i) => {
                let config = i.config.clone();
                let read = tokio::task::spawn_blocking(move || {
                    let a = crate::accounts::read(&config)?;
                    Ok((filtered(&config, &a.users), a.filtered_uids(&config)))
                });
                match read.await.unwrap_or_else(|e| Err(Text::raw(e.to_string()))) {
                    Ok(r) => r,
                    Err(e) => return self.fail(e),
                }
            }
        };
        let fp = fingerprint(input.as_ref(), &uids, &web_blocked, &uncounted);
        let same = self.lock().fingerprint.as_deref() == Some(fp.as_str());
        if same
            && tokio::task::spawn_blocking(table_exists)
                .await
                .unwrap_or(false)
        {
            return;
        }
        let gate = self.gate.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            let mut p = match &input {
                Some(i) => plan(i, uids).map_err(|e| t::lists().colon(e))?,
                None => Plan::default(),
            };
            p.web_blocked = web_blocked;
            p.uncounted = Nets::parse(&uncounted);
            gate.reload(|learned| script(&p, learned))?;
            // sans les adresses ouvertes de la liste blanche stricte, qui expirent
            let saved = save(Path::new(SAVED), &script(&p, &[]));
            Ok::<_, Text>((
                p.blocked.v4.len() as u64,
                p.blocked.v6.len() as u64,
                p.strict,
                saved,
            ))
        })
        .await
        .unwrap_or_else(|e| Err(Text::raw(e.to_string())));
        match loaded {
            Ok((v4, v6, strict, saved)) => {
                let accounts = t::filtered_accounts(users.len());
                eprintln!(
                    "{}",
                    if strict {
                        t::firewall_loaded_strict(accounts)
                    } else {
                        t::firewall_loaded(accounts, v4, v6)
                    }
                );
                let mut s = self.lock();
                s.status.active = true;
                s.status.filtered_users = users.into_iter().map(|u| u.name).collect();
                s.status.blocked_ipv4 = v4;
                s.status.blocked_ipv6 = v6;
                s.status.strict = strict;
                s.status.applied = Some(crate::lists::now());
                s.status.last_error = saved.err().map(|e| Text::ctx(SAVED, e));
                s.fingerprint = Some(fp);
                if let Some(e) = &s.status.last_error {
                    eprintln!("{}", e.context(t::firewall()));
                }
            }
            Err(e) => return self.fail(e),
        }
        if let Err(e) = relay {
            self.fail(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::config::User;

    #[test]
    fn adresses() {
        assert_eq!(parse_v4("1.2.3.4"), Some(("1.2.3.4".parse().unwrap(), 32)));
        // bits d'hôte remis à zéro : nft refuserait 10.1.2.3/8
        assert_eq!(
            parse_v4("10.1.2.3/8"),
            Some(("10.0.0.0".parse().unwrap(), 8))
        );
        for bad in [
            "127.0.0.10",
            "127.1.0.0/16",
            "64.0.0.0/2",
            "0.0.0.0",
            "1.2.3.4/0",
            "x",
        ] {
            assert_eq!(parse_v4(bad), None, "{bad}");
        }
        assert_eq!(
            parse_v6("2001:db8::1/32"),
            Some(("2001:db8::".parse().unwrap(), 32))
        );
        for bad in ["::1", "::/1", "::", "1::/129"] {
            assert_eq!(parse_v6(bad), None, "{bad}");
        }
    }

    #[test]
    fn regles_enregistrees() {
        let path = std::env::temp_dir().join(format!("kidwarden-{}.nft", std::process::id()));
        save(&path, "anciennes règles").unwrap();
        save(&path, "table").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "table");
        assert!(!path.with_extension("nft.tmp").exists());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn comptes_filtres() {
        let users = vec![
            SystemUser {
                name: "parent".into(),
                uid: 1000,
                admin: true,
            },
            SystemUser {
                name: "enfant".into(),
                uid: 1001,
                admin: false,
            },
        ];
        let mut c = Config::default();
        let names = |c: &Config| -> Vec<String> {
            filtered(c, &users).into_iter().map(|u| u.name).collect()
        };
        // sans réglage : tous, sauf les administrateurs
        assert_eq!(names(&c), ["enfant"]);
        let mut set = |name: &str, privileged| {
            let user = User {
                privileged: Some(privileged),
                ..User::default()
            };
            c.users.insert(name.into(), user);
        };
        set("parent", false);
        set("enfant", true);
        assert_eq!(names(&c), ["parent"]);
    }

    #[test]
    fn script_nft() {
        let mut p = Plan {
            uids: vec![(1001, 1002), (1004, 1004)],
            v6_loopback: true,
            ..Plan::default()
        };
        p.blocked.v4.insert(("1.2.3.4".parse().unwrap(), 32));
        p.blocked.v4.insert(("10.0.0.0".parse().unwrap(), 8));
        let s = script(&p, &[]);
        assert!(s.starts_with("table inet kidwarden\ndelete table inet kidwarden\n"));
        assert!(s.contains("elements = { 1001-1002, 1004 }"));
        assert!(s.contains("elements = { 1.2.3.4, 10.0.0.0/8 }"));
        assert!(s.contains("dnat ip to 127.0.0.10:54"));
        assert!(s.contains("\t\tmeta l4proto { tcp, udp } th dport 53 reject\n"));
        assert!(s.contains("dnat ip6 to [::1]:54"));
        assert!(s.contains("meta skuid @web_blocked oifname != \"lo\" jump web_over"));
        assert!(!s.contains("set web_blocked {\n\t\ttypeof meta skuid\n\t\telements"));
        let w = script(
            &Plan {
                web_blocked: vec![1003],
                ..Plan::default()
            },
            &[],
        );
        assert!(w.contains("set web_blocked {\n\t\ttypeof meta skuid\n\t\telements = { 1003 }"));
        // ensemble IPv6 vide : pas de ligne elements
        let v6 = s.split("set blocked_v6").nth(1).unwrap();
        assert!(!v6.split('}').next().unwrap().contains("elements"));
        let no6 = script(&Plan::default(), &[]);
        assert!(!no6.contains("dnat ip6"));
        assert!(no6.contains("meta l4proto { tcp, udp } th dport 53 reject"));
        assert!(!no6.contains("flags interval\n\t\telements"));
    }

    #[test]
    fn script_strict() {
        let p = Plan {
            uids: vec![(1001, 1001)],
            allowed: Nets::parse(&["192.168.1.0/24".into()]),
            v6_loopback: true,
            strict: true,
            ..Plan::default()
        };
        let s = script(&p, &[("192.0.2.1".parse().unwrap(), 90)]);
        assert!(!s.contains("blocked_v"));
        assert!(s.contains("elements = { 192.168.1.0/24 }"));
        assert!(s.contains("elements = { 192.0.2.1 timeout 90s }"));
        assert!(s.contains("dnat ip to 127.0.0.10:55") && s.contains("dnat ip6 to [::1]:55"));
        // le port 853 reste rejeté même vers une adresse permise, et tout le reste l'est
        let at = |x: &str| s.find(x).unwrap_or_else(|| panic!("{x}"));
        assert!(at("dport 853 reject") < at("@allowed_v4 accept"));
        assert!(at("@denied_v6 reject") < at("ct state established accept"));
        assert!(s.contains("ip6 daddr @learned_v6 accept\n\t\treject\n\t}\n"));
        assert!(!script(&Plan::default(), &[]).contains("learned"));
    }

    #[test]
    fn ordre_des_regles() {
        let nets = |a: &str| Nets::parse(&[a.into()]);
        let p = Plan {
            uids: vec![(1001, 1001)],
            web_blocked: vec![1001],
            uncounted: nets("192.168.0.0/16"),
            denied: nets("203.0.113.9"),
            allowed: nets("198.51.100.7"),
            blocked: nets("198.51.100.0/24"),
            ..Plan::default()
        };
        let s = script(&p, &[]);
        let at = |x: &str| s.find(x).unwrap_or_else(|| panic!("{x}"));
        for (set, e) in [
            ("uncounted", "192.168.0.0/16"),
            ("denied", "203.0.113.9"),
            ("allowed", "198.51.100.7"),
            ("blocked", "198.51.100.0/24"),
        ] {
            let set = s.split(&format!("set {set}_v4")).nth(1).unwrap();
            let set = set.split("\t}\n").next().unwrap();
            assert!(set.contains(&format!("elements = {{ {e} }}")), "{set}");
        }
        // bloquées pour les seuls comptes filtrés, et avant celles qui sont permises
        assert!(at("\tchain filtered {") < at("ip daddr @denied_v4 reject"));
        assert!(at("ip daddr @denied_v4 reject") < at("ip daddr @allowed_v4 accept"));
        assert!(!s.contains("hook input"));
        assert!(at("jump web_over") < at("jump filtered\n"));
        assert!(at("ip daddr @allowed_v4 accept") < at("ip daddr @blocked_v4 reject"));
        assert!(at("dport 853 reject") < at("ip daddr @allowed_v4 accept"));
    }

    #[test]
    fn appartenance() {
        let n = Nets::parse(&[
            "192.168.0.0/16".into(),
            "203.0.113.9".into(),
            "fc00::/7".into(),
        ]);
        for (a, inside) in [
            ("192.168.255.1", true),
            ("192.169.0.1", false),
            ("203.0.113.9", true),
            ("203.0.113.8", false),
            ("fd00::1", true),
            ("2001:db8::1", false),
        ] {
            assert_eq!(n.contains(a.parse().unwrap()), inside, "{a}");
        }
    }

    #[test]
    fn contournements() {
        let fedora = "passwd: files\nhosts:      files myhostname resolve [!UNAVAIL=return] dns\n";
        assert_eq!(warnings(fedora).len(), 1);
        assert!(warnings("hosts: files dns # resolve\n").is_empty());
        assert!(warnings("hosts: files mdns4_minimal [NOTFOUND=return] dns\n").is_empty());
    }

    #[test]
    fn lecture_des_listes() {
        let base = std::env::temp_dir().join(format!("kidwarden-nft-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("adult")).unwrap();
        fs::write(base.join("adult/ipv4"), "1.2.3.4\n1.2.3.4\n5.6.0.0/16\n").unwrap();
        fs::write(base.join("adult/ipv6"), "2001:db8::/32\n").unwrap();
        let index: Index = serde_json::from_str(
            r#"{"created":1,"fingerprint":"f","toulouse_md5":null,"categories":[
            {"name":"adult","blacklist":true,"whitelist":false,"source":"toulouse","domains":0,"ipv4":3,"ipv6":1}]}"#,
        )
        .unwrap();
        let mut config = Config::default();
        config.filtering.blacklist = vec!["adult".into(), "absente".into()];
        let mut input = Input {
            config,
            index,
            gen_dir: base.clone(),
            v6_loopback: true,
        };
        let p = plan(&input, vec![(1001, 1001)]).unwrap();
        assert_eq!((p.blocked.v4.len(), p.blocked.v6.len()), (2, 1));
        input.config.filtering.mode = Mode::Whitelist;
        let p = plan(&input, vec![(1001, 1001)]).unwrap();
        assert!(p.blocked == Nets::default() && !p.strict);
        // liste blanche stricte : adresses des catégories permises et de la configuration
        input.config.filtering.strict_whitelist = true;
        input.config.filtering.whitelist = vec!["adult".into()];
        input.config.filtering.allowed_addresses =
            vec!["192.168.1.20".into(), "2001:db8:1::/48".into()];
        let p = plan(&input, vec![(1001, 1001)]).unwrap();
        assert!(p.strict);
        assert_eq!((p.allowed.v4.len(), p.allowed.v6.len()), (3, 2));
        assert!(p.blocked == Nets::default());
        let _ = fs::remove_dir_all(&base);
    }
}

/// Écrit le script des listes de `KIDWARDEN_LISTS` (une génération) dans
/// `KIDWARDEN_NFT_OUT`, pour le vérifier avec `unshare -rn nft -c -f` :
/// `cargo test -p kidwardend -- --ignored script_reel`. Avec `KIDWARDEN_STRICT` :
/// liste blanche stricte, toutes les catégories permises.
#[cfg(test)]
#[test]
#[ignore]
fn script_reel() {
    let gen_dir = PathBuf::from(std::env::var("KIDWARDEN_LISTS").expect("KIDWARDEN_LISTS"));
    let index: Index =
        serde_json::from_slice(&fs::read(gen_dir.join("index.json")).unwrap()).unwrap();
    let mut config = Config::default();
    if std::env::var_os("KIDWARDEN_STRICT").is_some() {
        let f = &mut config.filtering;
        f.mode = Mode::Whitelist;
        f.strict_whitelist = true;
        f.allowed_addresses = vec!["192.168.1.0/24".into(), "192.168.1.20".into()];
        f.whitelist = index.categories.iter().map(|c| c.name.clone()).collect();
    }
    let input = Input {
        config,
        index,
        gen_dir,
        v6_loopback: true,
    };
    let p = plan(&input, vec![(1001, 1002), (65536, u32::MAX - 1)]).unwrap();
    fs::write(
        std::env::var("KIDWARDEN_NFT_OUT").expect("KIDWARDEN_NFT_OUT"),
        script(
            &p,
            &[
                ("192.0.2.1".parse().unwrap(), 90),
                ("2001:db8::1".parse().unwrap(), 90),
            ],
        ),
    )
    .unwrap();
}
