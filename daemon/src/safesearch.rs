//! Recherche sécurisée des moteurs qui ne la permettent pas par le DNS seul : Brave
//! Search, Qwant et Lilo.
//!
//! Le résolveur filtrant répond 127.0.0.11 pour leur nom ; le démon y écoute, en
//! HTTP et en HTTPS, et renvoie vers la version sécurisée du moteur :
//! - search.brave.com → safe.search.brave.com (recherche stricte imposée) ;
//! - www.qwant.com, qwant.com et search.lilo.org → www.qwantjunior.com.
//!
//! Le certificat de ces noms est signé par l'autorité locale (voir browsers/ca.rs),
//! que le système et les navigateurs approuvent. Remplace le serveur web
//! (lighttpd, nginx) que CTparental configurait pour ces redirections.

use crate::browsers::ca;
use crate::texts as t;
use kidwarden_core::config::{Config, SafeSearch};
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::SafeSearchStatus;
use rcgen::{CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, KeyPair};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::{self, pki_types};

/// Adresse d'écoute : celle de la page d'administration de CTparental, dans la
/// boucle locale (aucune configuration du réseau à faire).
pub const ADDR: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 11);
/// Durée de validité des certificats des pages.
const LEAF_LIFETIME: i64 = 397 * 86400;
/// Renouvelés quand il leur reste moins de 30 jours.
const LEAF_RENEW: i64 = 30 * 86400;
/// Temps laissé à un client pour envoyer sa requête.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REQUEST: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 128;

/// Où chaque moteur est renvoyé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// Chemin et paramètres gardés (même moteur, version sécurisée).
    Path,
    /// Seul le paramètre de recherche `q` est gardé (autre moteur).
    Query,
}

struct Engine {
    name: &'static str,
    on: fn(&SafeSearch) -> bool,
    hosts: &'static [&'static str],
    target: &'static str,
    keep: Keep,
}

const ENGINES: &[Engine] = &[
    Engine {
        name: "brave",
        on: |s| s.brave,
        hosts: &["search.brave.com"],
        target: "https://safe.search.brave.com",
        keep: Keep::Path,
    },
    Engine {
        name: "qwant",
        on: |s| s.qwant,
        hosts: &["www.qwant.com", "qwant.com"],
        target: "https://www.qwantjunior.com",
        keep: Keep::Query,
    },
    Engine {
        name: "lilo",
        on: |s| s.lilo,
        hosts: &["search.lilo.org"],
        target: "https://www.qwantjunior.com",
        keep: Keep::Query,
    },
];

/// Noms que le résolveur doit renvoyer vers le démon.
pub fn redirected_hosts(s: &SafeSearch) -> Vec<&'static str> {
    ENGINES
        .iter()
        .filter(|e| (e.on)(s))
        .flat_map(|e| e.hosts.iter().copied())
        .collect()
}

/// Moteurs redirigés.
fn engines_on(s: &SafeSearch) -> Vec<String> {
    ENGINES
        .iter()
        .filter(|e| (e.on)(s))
        .map(|e| e.name.to_owned())
        .collect()
}

/// Les serveurs en route.
struct Running {
    ca_fingerprint: String,
    leaf_not_after: i64,
    tasks: Vec<JoinHandle<()>>,
    listen: Vec<String>,
    /// Port 80 occupé par un autre serveur : seul HTTPS est redirigé.
    warning: Option<Text>,
}

impl Drop for Running {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

pub struct Server {
    /// Moteurs redirigés en ce moment, lus à chaque requête.
    engines: Arc<RwLock<SafeSearch>>,
    running: tokio::sync::Mutex<Option<Running>>,
    status: Mutex<SafeSearchStatus>,
    /// Ports d'écoute (80, 443), changés pendant les tests.
    ports: (u16, u16),
}

impl Server {
    pub fn new() -> Arc<Self> {
        Self::with_ports(80, 443)
    }

    fn with_ports(http: u16, https: u16) -> Arc<Self> {
        Arc::new(Self {
            engines: Arc::new(RwLock::new(SafeSearch::default())),
            running: tokio::sync::Mutex::new(None),
            status: Mutex::new(SafeSearchStatus::default()),
            ports: (http, https),
        })
    }

    pub fn status(&self) -> SafeSearchStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_status(&self, s: SafeSearchStatus) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    /// Démarre, met à jour ou arrête les serveurs selon `config` (`None` : navigateurs
    /// non gérés ou filtrage désactivé). `ca_dir` : l'autorité locale.
    pub async fn update(&self, config: Option<&Config>, ca_dir: &Path, now: i64) {
        let mut running = self.running.lock().await;
        // ceux d'au moins un profil : les noms ne mènent ici que pour les comptes qui l'ont
        let wanted = config
            .map(Config::safesearch_any)
            .filter(|s| !redirected_hosts(s).is_empty());
        let Some(engines) = wanted else {
            if running.take().is_some() {
                eprintln!("{}", t::safesearch_stopped());
            }
            self.set_status(SafeSearchStatus::default());
            return;
        };
        *self.engines.write().unwrap_or_else(|e| e.into_inner()) = engines.clone();
        let mut status = SafeSearchStatus {
            wanted: true,
            engines: engines_on(&engines),
            ..SafeSearchStatus::default()
        };

        let (ca, issuer) = match ca::issuer(ca_dir) {
            Ok(x) => x,
            Err(e) => {
                *running = None;
                status.last_error = Some(t::authority().colon(e));
                return self.set_status(status);
            }
        };
        let fresh = running.as_ref().is_some_and(|r| {
            r.ca_fingerprint == ca.fingerprint
                && r.leaf_not_after - now > LEAF_RENEW
                && r.tasks.iter().all(|t| !t.is_finished())
        });
        if !fresh {
            // l'ancien serveur libère ses ports avant que le nouveau ne les prenne
            *running = None;
            match self.start(&ca, &issuer, now).await {
                Ok(r) => {
                    eprintln!("{}", t::safesearch_listening(&r.listen.join(", ")));
                    if let Some(w) = &r.warning {
                        eprintln!("{}", w.context(t::safesearch()));
                    }
                    *running = Some(r);
                }
                Err(e) => status.last_error = Some(e),
            }
        }
        if let Some(r) = running.as_ref() {
            status.running = true;
            status.listen = r.listen.clone();
            status.last_error = r.warning.clone();
        }
        self.set_status(status);
    }

    async fn start(
        &self,
        ca: &ca::Ca,
        issuer: &rcgen::Issuer<'static, KeyPair>,
        now: i64,
    ) -> Result<Running, Text> {
        let (tls, not_after) = tls_config(ca, issuer, now)?;
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        let bind = |port: u16| async move {
            // l'ancien serveur vient d'être arrêté : ses ports se libèrent
            let mut tries = 0;
            loop {
                match TcpListener::bind(SocketAddr::from((ADDR, port))).await {
                    Ok(l) => break Ok(l),
                    Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && tries < 20 => {
                        tries += 1;
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    Err(e) => break Err(Text::ctx(format!("{ADDR}:{port}"), e)),
                }
            }
        };
        // HTTPS d'abord : c'est par lui que passent les navigateurs ; HTTP est un
        // plus, le port 80 peut être pris par un serveur web écoutant sur 0.0.0.0
        let https = bind(self.ports.1).await?;
        let http = bind(self.ports.0).await;
        let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        let mut listen = vec![format!("https://{ADDR}:{}", self.ports.1)];
        let mut tasks = vec![tokio::spawn(serve(
            https,
            Some(acceptor),
            self.engines.clone(),
            slots.clone(),
        ))];
        let warning = match http {
            Ok(l) => {
                listen.insert(0, format!("http://{ADDR}:{}", self.ports.0));
                tasks.push(tokio::spawn(serve(l, None, self.engines.clone(), slots)));
                None
            }
            Err(e) => Some(t::https_only(&e)),
        };
        Ok(Running {
            ca_fingerprint: ca.fingerprint.clone(),
            leaf_not_after: not_after,
            tasks,
            listen,
            warning,
        })
    }
}

/// Certificat des pages (tous les noms redirigeables), signé par l'autorité.
fn tls_config(
    ca: &ca::Ca,
    issuer: &rcgen::Issuer<'static, KeyPair>,
    now: i64,
) -> Result<(rustls::ServerConfig, i64), Text> {
    let err = |e: rcgen::Error| t::page_certificate().colon(e);
    let hosts: Vec<String> = ENGINES
        .iter()
        .flat_map(|e| e.hosts.iter().map(|h| h.to_string()))
        .collect();
    let mut params = CertificateParams::new(hosts).map_err(err)?;
    let mut name = DistinguishedName::new();
    name.push(DnType::OrganizationName, "KidWarden");
    name.push(DnType::CommonName, "KidWarden recherche sécurisée");
    params.distinguished_name = name;
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    let at =
        |t: i64| time::OffsetDateTime::from_unix_timestamp(t).map_err(|e| Text::ctx("date", e));
    let not_after = now + LEAF_LIFETIME;
    params.not_before = at(now - 86400)?;
    params.not_after = at(not_after)?;
    let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let cert = params.signed_by(&key, issuer).map_err(err)?;

    let chain = vec![
        cert.der().clone(),
        pki_types::CertificateDer::from(ca.der.clone()),
    ];
    let key_der = pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into());
    let mut config = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| Text::raw(e.to_string()))?
        .with_no_client_auth()
        .with_single_cert(chain, key_der)
        .map_err(|e| t::page_certificate().colon(e))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok((config, not_after))
}

/// Moteur cryptographique ring, « déprécié » faute d'échange de clés
/// post-quantique : une page de redirection locale, sans donnée à protéger dans la
/// durée, n'en a pas besoin, et ring évite de lier aws-lc (C, cmake).
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    #[allow(deprecated)]
    Arc::new(rustls::crypto::ring::default_provider())
}

async fn serve(
    listener: TcpListener,
    tls: Option<TlsAcceptor>,
    engines: Arc<RwLock<SafeSearch>>,
    slots: Arc<Semaphore>,
) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let tls = tls.clone();
        let engines = engines.clone();
        tokio::spawn(async move {
            let work = async {
                match tls {
                    Some(acceptor) => {
                        if let Ok(s) = acceptor.accept(stream).await {
                            answer(s, &engines).await;
                        }
                    }
                    None => answer(stream, &engines).await,
                }
            };
            let _ = tokio::time::timeout(REQUEST_TIMEOUT, work).await;
            drop(permit);
        });
    }
}

async fn answer<S: AsyncRead + AsyncWrite + Unpin>(mut s: S, engines: &RwLock<SafeSearch>) {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if buf.len() > MAX_REQUEST {
            return;
        }
    }
    let safe = engines.read().unwrap_or_else(|e| e.into_inner()).clone();
    let response = respond(&String::from_utf8_lossy(&buf), &safe);
    let _ = s.write_all(response.as_bytes()).await;
    let _ = s.shutdown().await;
}

/// Réponse HTTP à une requête (en-têtes seulement).
fn respond(request: &str, safe: &SafeSearch) -> String {
    let mut lines = request.split("\r\n");
    let target = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .unwrap_or("/");
    let host = lines
        .take_while(|l| !l.is_empty())
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("host").then(|| v.trim())
        })
        .map(|h| {
            h.rsplit_once(':').map_or(h, |(n, p)| {
                if p.bytes().all(|b| b.is_ascii_digit()) {
                    n
                } else {
                    h
                }
            })
        })
        .unwrap_or("")
        .to_ascii_lowercase();
    match location(&host, target, safe) {
        Some(loc) => format!(
            "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nCache-Control: no-store\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        None => {
            "HTTP/1.1 421 Misdirected Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_owned()
        }
    }
}

/// Adresse de la version sécurisée ; `None` : nom inconnu ou moteur non redirigé.
fn location(host: &str, target: &str, safe: &SafeSearch) -> Option<String> {
    let e = ENGINES
        .iter()
        .find(|e| (e.on)(safe) && e.hosts.contains(&host))?;
    // pas d'espace ni de caractère de contrôle dans l'en-tête Location
    let clean = |t: &str| t.bytes().all(|b| b.is_ascii_graphic());
    let path = if target.starts_with('/') && clean(target) {
        target
    } else {
        "/"
    };
    let tail = match e.keep {
        Keep::Path => path.to_owned(),
        Keep::Query => path
            .split_once('?')
            .and_then(|(_, q)| q.split('&').find_map(|p| p.strip_prefix("q=")))
            .filter(|q| !q.is_empty())
            .map_or_else(|| "/".to_owned(), |q| format!("/?q={q}")),
    };
    Some(format!("{}{tail}", e.target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirections() {
        let s = SafeSearch::default();
        let r = |host: &str, target: &str| location(host, target, &s);
        assert_eq!(
            r("search.brave.com", "/search?q=chat&source=web").as_deref(),
            Some("https://safe.search.brave.com/search?q=chat&source=web")
        );
        assert_eq!(
            r("www.qwant.com", "/?q=chat%20noir&t=web").as_deref(),
            Some("https://www.qwantjunior.com/?q=chat%20noir")
        );
        assert_eq!(
            r("qwant.com", "/maps").as_deref(),
            Some("https://www.qwantjunior.com/")
        );
        assert_eq!(
            r("search.lilo.org", "/results?t=1&q=chat").as_deref(),
            Some("https://www.qwantjunior.com/?q=chat")
        );
        assert_eq!(r("exemple.fr", "/"), None);
        // forme absolue ou caractères interdits : retour à la racine
        assert_eq!(
            r("search.brave.com", "http://x/").as_deref(),
            Some("https://safe.search.brave.com/")
        );
        let off = SafeSearch {
            brave: false,
            ..SafeSearch::default()
        };
        assert_eq!(location("search.brave.com", "/", &off), None);
        assert_eq!(
            redirected_hosts(&off),
            ["www.qwant.com", "qwant.com", "search.lilo.org"]
        );
    }

    #[test]
    fn reponse_http() {
        let s = SafeSearch::default();
        let r = respond(
            "GET /search?q=a HTTP/1.1\r\nUser-Agent: x\r\nHOST: Search.Brave.com:443\r\n\r\n",
            &s,
        );
        assert!(r.starts_with("HTTP/1.1 302 Found\r\n"), "{r}");
        assert!(r.contains("\r\nLocation: https://safe.search.brave.com/search?q=a\r\n"));
        let r = respond("GET / HTTP/1.1\r\nHost: autre.fr\r\n\r\n", &s);
        assert!(r.starts_with("HTTP/1.1 421"));
        let r = respond("n'importe quoi\r\n\r\n", &s);
        assert!(r.starts_with("HTTP/1.1 421"));
    }

    #[tokio::test]
    async fn serveur_https_reel() {
        let dir = std::env::temp_dir().join(format!("kidwarden-ss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let now = crate::lists::now() as i64;
        let ca = ca::ensure(&dir, now).unwrap();
        // ports au-dessus de 1024 : le test ne tourne pas forcément en root
        let base = 20_000 + (std::process::id() % 20_000) as u16;
        let server = Server::with_ports(base, base + 1);
        let config = Config::default();
        server.update(Some(&config), &dir, now).await;
        let st = server.status();
        assert!(st.running, "{st:?}");
        assert_eq!(st.engines, ["brave", "qwant", "lilo"]);

        // client TLS qui n'approuve que l'autorité locale
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(pki_types::CertificateDer::from(ca.der.clone()))
            .unwrap();
        let client = rustls::ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
        let tcp = tokio::net::TcpStream::connect((ADDR, base + 1))
            .await
            .unwrap();
        let name = pki_types::ServerName::try_from("search.lilo.org").unwrap();
        let mut tls = connector.connect(name, tcp).await.unwrap();
        tls.write_all(b"GET /?q=chat HTTP/1.1\r\nHost: search.lilo.org\r\n\r\n")
            .await
            .unwrap();
        let mut out = String::new();
        let _ = tls.read_to_string(&mut out).await;
        assert!(
            out.contains("Location: https://www.qwantjunior.com/?q=chat"),
            "{out}"
        );

        // HTTP simple
        let mut tcp = tokio::net::TcpStream::connect((ADDR, base)).await.unwrap();
        tcp.write_all(b"GET / HTTP/1.1\r\nHost: www.qwant.com\r\n\r\n")
            .await
            .unwrap();
        let mut out = String::new();
        tcp.read_to_string(&mut out).await.unwrap();
        assert!(
            out.contains("Location: https://www.qwantjunior.com/"),
            "{out}"
        );

        // tout désactivé : serveur arrêté, ports libérés
        let mut off = config.clone();
        off.profiles.get_mut("collegien").unwrap().safesearch = SafeSearch {
            brave: false,
            qwant: false,
            lilo: false,
            ..SafeSearch::default()
        };
        server.update(Some(&off), &dir, now).await;
        assert!(!server.status().running);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(tokio::net::TcpStream::connect((ADDR, base)).await.is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
