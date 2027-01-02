//! Fichiers de dnscrypt-proxy, écrits à partir de la configuration et des listes.
//!
//! Remplace `dnscryptproxyon`, `catChoice` et `reabdomaine` du script CTparental.

use kidwarden_core::config::{Dns, Mode, Profile, SafeSearch};
use kidwarden_core::lists::Index;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;

/// Adresse d'écoute IPv4 des résolveurs (celle de CTparental) ; le pare-feu y renvoie les
/// requêtes DNS des comptes filtrés. En IPv6 : ::1, toujours présente quand IPv6 est
/// actif (CTparental ajoutait fd00::127:10 à lo par systemd-networkd).
pub const ADDR: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 10);

/// Emplacement de chaque profil, de 0 à `MAX_PROFILES` - 1. Il donne ses ports, tous
/// réservés à root (moins de 1024) pour qu'aucun compte ne puisse répondre à la place
/// d'un résolveur arrêté, et hors de ceux qu'un service connu utilise.
pub type Slots = BTreeMap<String, u16>;

pub fn resolver_port(slot: u16) -> u16 {
    225 + slot
}

/// Port du relais de la liste blanche stricte (relay.rs).
pub fn relay_port(slot: u16) -> u16 {
    288 + slot
}

/// Nom de vérification : le résolveur le répond lui-même (règle de « cloaking »).
pub const PROBE_NAME: &str = "ready.kidwarden.invalid";
pub const PROBE_ANSWER: [u8; 4] = [127, 0, 0, 10];

/// Clé de signature de la liste publique des résolveurs (projet DNSCrypt).
const MINISIGN_KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
const RESOLVERS: &[&str] = &[
    "https://raw.githubusercontent.com/DNSCrypt/dnscrypt-resolvers/master/v3/public-resolvers.md",
    "https://download.dnscrypt.info/resolvers-list/v3/public-resolvers.md",
];
/// Dossiers du service kidwarden-dnscrypt (CacheDirectory et LogsDirectory).
pub const CACHE_DIR: &str = "/var/cache/kidwarden-dnscrypt";
pub const LOG_DIR: &str = "/var/log/kidwarden-dnscrypt";

pub const CONFIG_FILE: &str = "dnscrypt-proxy.toml";
const BLOCKED_FILE: &str = "blocked-names.txt";
const ALLOWED_FILE: &str = "allowed-names.txt";
const CLOAKING_FILE: &str = "cloaking-rules.txt";

/// Règles ajoutées avec la catégorie `ADULT`, pour ce que le tri des listes écarte :
/// - les blogs Blogspot, de tous les pays : les listes en nomment des millions ;
/// - les extensions réservées aux adultes, que la liste de Toulouse bloque en entier.
///
/// Un site reste permis s'il est dans `allowed_domains`.
const ADULT_RULES: &[&str] = &["*.blogspot.*", "*.adult", "*.porn", "*.sex", "*.xxx"];
const ADULT: &str = "adult";

/// Ce qui, du réseau, change la configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Net {
    /// ::1 existe : on peut écouter en IPv6.
    pub v6_loopback: bool,
    /// Une adresse IPv6 globale : serveurs IPv6 et réponses AAAA.
    pub v6_global: bool,
}

impl Net {
    pub fn detect() -> Self {
        Self::parse(&fs::read_to_string("/proc/net/if_inet6").unwrap_or_default())
    }

    /// Lit /proc/net/if_inet6 : adresse, index, préfixe, portée, drapeaux, interface.
    pub fn parse(text: &str) -> Self {
        let mut net = Self {
            v6_loopback: false,
            v6_global: false,
        };
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            let [addr, _, _, scope, _, iface] = f[..] else {
                continue;
            };
            if addr == "00000000000000000000000000000001" {
                net.v6_loopback = true;
            } else if scope == "00" && iface != "lo" {
                net.v6_global = true;
            }
        }
        net
    }

    pub fn listen(&self, slot: u16) -> Vec<String> {
        let port = resolver_port(slot);
        let mut out = vec![SocketAddr::from((ADDR, port)).to_string()];
        if self.v6_loopback {
            out.push(SocketAddr::from((Ipv6Addr::LOCALHOST, port)).to_string());
        }
        out
    }
}

pub fn cloaking(s: &SafeSearch) -> String {
    let mut out = String::from("# Écrit par kidwardend : ne pas modifier.\n");
    out.push_str(&format!("={PROBE_NAME} {}\n", Ipv4Addr::from(PROBE_ANSWER)));
    if s.google {
        out.push_str("www.google.* forcesafesearch.google.com\n");
        // mêmes pages de résultats, sans renvoi vers www
        for n in ["ipv4.google.com", "ipv6.google.com"] {
            out.push_str(&format!("={n} forcesafesearch.google.com\n"));
        }
    }
    if s.youtube {
        for n in [
            "www.youtube.com",
            "m.youtube.com",
            "youtubei.googleapis.com",
            "youtube.googleapis.com",
            "www.youtube-nocookie.com",
        ] {
            out.push_str(&format!("={n} restrictmoderate.youtube.com\n"));
        }
    }
    if s.bing {
        // noms exacts : « *.bing.com » contiendrait sa propre cible et
        // dnscrypt-proxy refuserait de démarrer (règle récursive)
        for n in ["bing.com", "www.bing.com", "cn.bing.com"] {
            out.push_str(&format!("={n} strict.bing.com\n"));
        }
    }
    if s.duckduckgo {
        // « html » et « lite » : rien ne montre que la version sûre y est imposée, donc bloqués
        // par adultsearchengine
        for n in [
            "duckduckgo.com",
            "www.duckduckgo.com",
            "noai.duckduckgo.com",
            "start.duckduckgo.com",
        ] {
            out.push_str(&format!("={n} safe.duckduckgo.com\n"));
        }
    }
    if s.ecosia {
        out.push_str("=www.ecosia.org strict-safe-search.ecosia.org\n");
    }
    // Brave Search, Qwant et Lilo : la page de redirection servie par le démon
    for n in crate::safesearch::redirected_hosts(s) {
        out.push_str(&format!("={n} {}\n", crate::safesearch::ADDR));
    }
    out
}

fn quote(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

fn list(items: &[String]) -> String {
    let q: Vec<String> = items.iter().map(|s| quote(s)).collect();
    format!("[{}]", q.join(", "))
}

/// `dir` : dossier du profil, dont les journaux portent le nom.
pub fn proxy_toml(dir: &Path, dns: &Dns, net: Net, slot: u16) -> String {
    let profile = dir.file_name().unwrap_or_default().to_string_lossy();
    let path = |f: &str| quote(&dir.join(f).display().to_string());
    let log = |f: &str| quote(&format!("{LOG_DIR}/{profile}/{f}"));
    let resolvers: Vec<String> = RESOLVERS.iter().map(|s| s.to_string()).collect();
    let mut out = format!(
        "# Écrit par kidwardend à partir de /etc/kidwarden/kidwarden.toml : ne pas modifier.\n\
         listen_addresses = {listen}\n\
         server_names = {servers}\n\
         ipv4_servers = true\n\
         ipv6_servers = {v6}\n\
         dnscrypt_servers = true\n\
         doh_servers = true\n\
         require_dnssec = true\n\
         # sans IPv6 sur la machine, les adresses IPv6 ne servent à rien\n\
         block_ipv6 = {no_v6}\n\
         cloaking_rules = {cloaking}\n\
         cache = true\n\
         cache_size = 4096\n\
         cache_min_ttl = 2400\n\
         cache_max_ttl = 86400\n\
         cache_neg_min_ttl = 60\n\
         cache_neg_max_ttl = 600\n\
         log_files_max_size = 10\n\
         log_files_max_age = 7\n\
         log_files_max_backups = 4\n\n",
        listen = list(&net.listen(slot)),
        servers = list(&dns.servers),
        v6 = net.v6_global,
        no_v6 = !net.v6_global,
        cloaking = path(CLOAKING_FILE),
    );
    if dns.log {
        out.push_str(&format!(
            "[query_log]\nfile = {}\n\n[nx_log]\nfile = {}\n\n",
            log("query.log"),
            log("nx.log")
        ));
    }
    out.push_str(&format!(
        "[blocked_names]\nblocked_names_file = {}\n",
        path(BLOCKED_FILE)
    ));
    if dns.log {
        out.push_str(&format!("log_file = {}\n", log("blocked-names.log")));
    }
    out.push_str(&format!(
        "\n[allowed_names]\nallowed_names_file = {}\n",
        path(ALLOWED_FILE)
    ));
    if dns.log {
        out.push_str(&format!("log_file = {}\n", log("allowed-names.log")));
    }
    out.push_str(&format!(
        "\n[sources.public-resolvers]\nurls = {}\ncache_file = {}\nminisign_key = {}\nrefresh_delay = 72\nprefix = ''\n",
        list(&resolvers),
        quote(&format!("{CACHE_DIR}/public-resolvers.md")),
        quote(MINISIGN_KEY)
    ));
    out
}

/// Ce qui a été écrit.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Written {
    pub blocked: u64,
    pub allowed: u64,
    pub missing: Vec<String>,
}

/// Écrit un fichier en entier puis le met en place d'un coup.
fn replace(
    dir: &Path,
    name: &str,
    fill: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut w = BufWriter::new(File::create(&tmp)?);
    fill(&mut w)?;
    let f = w.into_inner().map_err(|e| e.into_error())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, dir.join(name))
}

/// Recopie les domaines des catégories choisies, puis ceux de la configuration.
fn names(
    out: &mut dyn Write,
    gen_dir: &Path,
    index: &Index,
    categories: &[String],
    domains: &[String],
    missing: &mut Vec<String>,
) -> io::Result<u64> {
    let mut n = 0;
    for c in categories {
        if !index.categories.iter().any(|i| i.name == *c) {
            missing.push(c.clone());
            continue;
        }
        let file = File::open(gen_dir.join(c).join("domains"))?;
        for line in BufReader::new(file).lines() {
            let line = line?;
            if !line.is_empty() {
                out.write_all(line.as_bytes())?;
                out.write_all(b"\n")?;
                n += 1;
            }
        }
    }
    for d in domains {
        writeln!(out, "{d}")?;
        n += 1;
    }
    Ok(n)
}

/// Écrit les quatre fichiers d'un profil dans `dir`. `gen_dir` : la génération de listes en
/// service (dossier réel, pas le lien `current`).
pub fn write_all(
    dir: &Path,
    (f, dns): (&Profile, &Dns),
    gen_dir: &Path,
    index: &Index,
    net: Net,
    slot: u16,
) -> io::Result<Written> {
    fs::create_dir_all(dir)?;
    let mut w = Written::default();
    match f.mode {
        Mode::Blacklist => {
            replace(dir, BLOCKED_FILE, |o| {
                w.blocked = names(
                    o,
                    gen_dir,
                    index,
                    &f.blacklist,
                    &f.blocked_domains,
                    &mut w.missing,
                )?;
                if f.blacklist.iter().any(|c| c == ADULT) {
                    for rule in ADULT_RULES {
                        writeln!(o, "{rule}")?;
                        w.blocked += 1;
                    }
                }
                Ok(())
            })?;
            replace(dir, ALLOWED_FILE, |o| {
                w.allowed = names(o, gen_dir, index, &[], &f.allowed_domains, &mut w.missing)?;
                Ok(())
            })?;
        }
        Mode::Whitelist => {
            // tout nom qui contient un point, sauf ceux de la liste d'autorisation
            replace(dir, BLOCKED_FILE, |o| {
                o.write_all(b"*.*\n")?;
                w.blocked = 1;
                Ok(())
            })?;
            replace(dir, ALLOWED_FILE, |o| {
                // le blocage passe avant les règles de « cloaking » : sans cette
                // ligne, la vérification du démon serait bloquée elle aussi
                writeln!(o, "={PROBE_NAME}")?;
                w.allowed = names(
                    o,
                    gen_dir,
                    index,
                    &f.whitelist,
                    &f.allowed_domains,
                    &mut w.missing,
                )?;
                Ok(())
            })?;
        }
    }
    replace(dir, CLOAKING_FILE, |o| {
        o.write_all(cloaking(&f.safesearch).as_bytes())
    })?;
    replace(dir, CONFIG_FILE, |o| {
        o.write_all(proxy_toml(dir, dns, net, slot).as_bytes())
    })?;
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::lists::{ListCategory, Source};

    const IF_INET6: &str = "\
00000000000000000000000000000001 01 80 10 80       lo
fe800000000000005054fffe123456 02 40 20 80     enp1s0
";

    #[test]
    fn reseau() {
        let n = Net::parse(IF_INET6);
        assert_eq!(
            n,
            Net {
                v6_loopback: true,
                v6_global: false
            }
        );
        assert_eq!(n.listen(0), ["127.0.0.10:225", "[::1]:225"]);
        let g = Net::parse(&format!(
            "{IF_INET6}2a010e0a000000000000000000000042 02 40 00 00     enp1s0\n"
        ));
        assert!(g.v6_global);
        assert_eq!(Net::parse("").listen(15), ["127.0.0.10:240"]);
        // résolveurs et relais ne se marchent pas dessus
        let max = kidwarden_core::config::MAX_PROFILES as u16;
        assert!(resolver_port(max) < relay_port(0) && relay_port(max) < 512);
    }

    #[test]
    fn configuration_lisible_par_toml() {
        let dns = Dns {
            log: true,
            ..Dns::default()
        };
        let text = proxy_toml(
            Path::new("/var/lib/kidwarden/dnscrypt/ado"),
            &dns,
            Net::parse(IF_INET6),
            0,
        );
        let t: toml::Table = text.parse().expect("TOML valable");
        assert_eq!(t["server_names"].as_array().unwrap().len(), 2);
        assert_eq!(t["block_ipv6"].as_bool(), Some(true));
        assert_eq!(
            t["blocked_names"]["blocked_names_file"].as_str(),
            Some("/var/lib/kidwarden/dnscrypt/ado/blocked-names.txt")
        );
        assert!(t["sources"]["public-resolvers"]["minisign_key"].is_str());
        assert_eq!(
            t["query_log"]["file"].as_str(),
            Some("/var/log/kidwarden-dnscrypt/ado/query.log")
        );
        let quiet = proxy_toml(Path::new("/x"), &Dns::default(), Net::parse(""), 0);
        assert!(!quiet.contains("query_log") && !quiet.contains("log_file ="));
    }

    #[test]
    fn recherche_securisee() {
        let all = cloaking(&SafeSearch::default());
        assert!(all.contains("=ready.kidwarden.invalid 127.0.0.10"));
        assert!(all.contains("=www.bing.com strict.bing.com"));
        // jamais de règle qui contiendrait sa cible
        assert!(!all.contains("*.bing.com"));
        assert!(all.contains("=search.brave.com 127.0.0.11"));
        assert!(all.contains("=qwant.com 127.0.0.11"));
        assert!(all.contains("=search.lilo.org 127.0.0.11"));
        let none = SafeSearch {
            google: false,
            youtube: false,
            bing: false,
            duckduckgo: false,
            qwant: false,
            brave: false,
            ecosia: false,
            lilo: false,
        };
        assert_eq!(cloaking(&none).lines().count(), 2);
    }

    fn category(name: &str) -> ListCategory {
        ListCategory {
            name: name.into(),
            blacklist: true,
            whitelist: true,
            source: Source::Toulouse,
            domains: 2,
            ipv4: 0,
            ipv6: 0,
        }
    }

    #[test]
    fn fichiers_selon_le_mode() {
        let base = std::env::temp_dir().join(format!("kidwarden-dns-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let gen_dir = base.join("gen");
        for (c, text) in [("adult", "a.com\nb.com\n"), ("chat", "c.com\n")] {
            fs::create_dir_all(gen_dir.join(c)).unwrap();
            fs::write(gen_dir.join(c).join("domains"), text).unwrap();
        }
        let index = Index {
            created: 1,
            fingerprint: "x".into(),
            toulouse_md5: None,
            categories: vec![category("adult"), category("chat")],
        };
        let out = base.join("dns");
        let dns = Dns::default();
        let mut f = Profile {
            blacklist: vec!["adult".into(), "absente".into()],
            blocked_domains: vec!["perso.fr".into()],
            allowed_domains: vec!["ok.fr".into()],
            ..Profile::default()
        };
        let w = write_all(&out, (&f, &dns), &gen_dir, &index, Net::parse(""), 0).unwrap();
        assert_eq!(w.blocked, 8);
        assert_eq!(w.allowed, 1);
        assert_eq!(w.missing, ["absente"]);
        assert_eq!(
            fs::read_to_string(out.join(BLOCKED_FILE)).unwrap(),
            "a.com\nb.com\nperso.fr\n*.blogspot.*\n*.adult\n*.porn\n*.sex\n*.xxx\n"
        );
        assert_eq!(
            fs::read_to_string(out.join(ALLOWED_FILE)).unwrap(),
            "ok.fr\n"
        );
        assert!(out.join(CONFIG_FILE).is_file() && out.join(CLOAKING_FILE).is_file());

        // sans la catégorie adult, rien de plus
        f.blacklist = vec!["chat".into()];
        write_all(&out, (&f, &dns), &gen_dir, &index, Net::parse(""), 0).unwrap();
        assert_eq!(
            fs::read_to_string(out.join(BLOCKED_FILE)).unwrap(),
            "c.com\nperso.fr\n"
        );

        f.mode = Mode::Whitelist;
        f.whitelist = vec!["chat".into()];
        let w = write_all(&out, (&f, &dns), &gen_dir, &index, Net::parse(""), 0).unwrap();
        assert_eq!(fs::read_to_string(out.join(BLOCKED_FILE)).unwrap(), "*.*\n");
        assert_eq!(
            fs::read_to_string(out.join(ALLOWED_FILE)).unwrap(),
            "=ready.kidwarden.invalid\nc.com\nok.fr\n"
        );
        assert_eq!((w.blocked, w.allowed), (1, 2));
        // aucun fichier temporaire laissé
        assert!(
            fs::read_dir(&out).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with('.'))
        );
        let _ = fs::remove_dir_all(&base);
    }
}
