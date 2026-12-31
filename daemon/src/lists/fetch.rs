//! Téléchargements : FTP pour l'université de Toulouse, avec repli en HTTPS (réseaux qui
//! bloquent le FTP) ; HTTPS pour les sources complémentaires. Tout est borné en temps et
//! en taille.

use crate::texts as t;
use kidwarden_core::i18n::Text;
use md5::{Digest, Md5};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;
use suppaftp::types::FileType;
use suppaftp::{FtpError, FtpStream};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Durée maximum du téléchargement de l'archive en HTTPS.
const ARCHIVE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Plus grande archive acceptée (elle fait environ 26 Mo).
const MAX_ARCHIVE: u64 = 512 << 20;
/// Plus grande liste complémentaire acceptée.
const MAX_LIST: u64 = 64 << 20;

/// Où prendre la liste de Toulouse : serveur et dossier FTP, dossier HTTPS, fichiers.
pub struct Server {
    pub host: &'static str,
    pub dir: &'static str,
    pub https: &'static str,
    pub archive: &'static str,
    pub sums: &'static str,
}

pub const TOULOUSE: Server = Server {
    host: "ftp.ut-capitole.fr",
    dir: "/pub/reseau/cache/squidguard_contrib",
    https: "https://dsi.ut-capitole.fr/blacklists/download",
    archive: "blacklists.tar.gz",
    sums: "MD5SUM.LST",
};

/// Moyen d'accès au serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Ftp,
    Https,
}

/// Essaie le FTP puis, s'il échoue, le HTTPS. Si les deux échouent, l'erreur dit pourquoi
/// pour chacun.
fn ftp_or_https<T>(
    ftp: impl FnOnce() -> Result<T, Text>,
    https: impl FnOnce() -> Result<T, Text>,
) -> Result<(T, Via), Text> {
    let ftp_error = match ftp() {
        Ok(v) => return Ok((v, Via::Ftp)),
        Err(e) => e,
    };
    eprintln!("{}", t::ftp_failed(&ftp_error).context(t::lists()));
    match https() {
        Ok(v) => Ok((v, Via::Https)),
        Err(e) => Err(Text::join(&[ftp_error, e], " ; ")),
    }
}

impl Server {
    /// Connexion anonyme, en IPv4 : le serveur n'a pas d'adresse IPv6 et la
    /// recherche AAAA met une quinzaine de secondes à échouer.
    fn connect(&self) -> Result<FtpStream, Text> {
        let addr: SocketAddr = (self.host, 21)
            .to_socket_addrs()
            .map_err(|e| Text::ctx(self.host, e))?
            .find(SocketAddr::is_ipv4)
            .ok_or_else(|| t::no_ipv4(self.host))?;
        let mut ftp = FtpStream::connect_timeout(addr, CONNECT_TIMEOUT)
            .map_err(|e| Text::ctx(self.host, e))?
            // certains pare-feu ne bloquent que cette seconde connexion, celle des données
            .passive_stream_builder(|addr| {
                let data = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                    .map_err(FtpError::ConnectionError)?;
                data.set_read_timeout(Some(READ_TIMEOUT))
                    .map_err(FtpError::ConnectionError)?;
                Ok(data)
            });
        let _ = ftp.get_ref().set_read_timeout(Some(READ_TIMEOUT));
        ftp.login("anonymous", "anonymous@")
            .map_err(|e| t::login_refused(self.host, &e.to_string()))?;
        ftp.transfer_type(FileType::Binary)
            .map_err(|e| Text::ctx(self.host, e))?;
        Ok(ftp)
    }

    /// Somme MD5 de l'archive, lue dans MD5SUM.LST, et le moyen d'accès qui a marché.
    pub fn archive_md5(&self) -> Result<(String, Via), Text> {
        ftp_or_https(|| self.md5_ftp(), || self.md5_https())
    }

    /// Télécharge l'archive dans `dest` et vérifie sa somme MD5. `via` : le moyen d'accès
    /// qui a donné la somme ; après un repli, le FTP n'est pas réessayé.
    pub fn download_archive(&self, dest: &Path, md5: &str, via: Via) -> Result<u64, Text> {
        match via {
            Via::Ftp => ftp_or_https(
                || self.archive_ftp(dest, md5),
                || self.archive_https(dest, md5),
            )
            .map(|(size, _)| size),
            Via::Https => self.archive_https(dest, md5),
        }
    }

    fn md5_https(&self) -> Result<String, Text> {
        let url = format!("{}/{}", self.https, self.sums);
        let text = http_get(&archive_agent(), &url)?;
        parse_md5_list(&text, self.archive).ok_or_else(|| t::sum_not_found(&url, self.archive))
    }

    fn archive_https(&self, dest: &Path, md5: &str) -> Result<u64, Text> {
        let url = format!("{}/{}", self.https, self.archive);
        let mut resp = archive_agent()
            .get(&url)
            .call()
            .map_err(|e| Text::ctx(&url, e))?;
        // au-delà de la limite de save(), pour que ce soit elle qui donne l'erreur
        let mut body = resp
            .body_mut()
            .with_config()
            .limit(MAX_ARCHIVE + 1)
            .reader();
        save(&mut body, dest, md5, &url)
    }

    fn md5_ftp(&self) -> Result<String, Text> {
        let mut ftp = self.connect()?;
        let path = format!("{}/{}", self.dir, self.sums);
        let text = ftp
            .retr_as_buffer(&path)
            .map_err(|e| Text::ctx(&path, e))?
            .into_inner();
        let _ = ftp.quit();
        parse_md5_list(&String::from_utf8_lossy(&text), self.archive)
            .ok_or_else(|| t::sum_not_found(&path, self.archive))
    }

    fn archive_ftp(&self, dest: &Path, md5: &str) -> Result<u64, Text> {
        let mut ftp = self.connect()?;
        let path = format!("{}/{}", self.dir, self.archive);
        let mut stream = ftp.retr_as_stream(&path).map_err(|e| Text::ctx(&path, e))?;
        let total = save(&mut stream, dest, md5, &path)?;
        ftp.finalize_retr_stream(stream)
            .map_err(|e| Text::ctx(&path, e))?;
        let _ = ftp.quit();
        Ok(total)
    }
}

/// Écrit l'archive reçue dans `dest` et vérifie sa somme MD5. `from` : sa provenance,
/// pour les erreurs.
fn save(stream: &mut impl Read, dest: &Path, md5: &str, from: &str) -> Result<u64, Text> {
    let mut file = std::fs::File::create(dest).map_err(|e| Text::ctx(dest.display(), e))?;
    let mut hasher = Md5::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut total = 0u64;
    loop {
        let n = stream.read(&mut buf).map_err(|e| Text::ctx(from, e))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_ARCHIVE {
            return Err(t::archive_too_big(from));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])
            .map_err(|e| Text::ctx(dest.display(), e))?;
    }
    file.sync_all().map_err(|e| Text::ctx(dest.display(), e))?;
    let got = hex(&hasher.finalize());
    if got != md5 {
        return Err(t::bad_md5(from, &got, md5));
    }
    Ok(total)
}

/// Ligne « <md5>  <fichier> » de MD5SUM.LST.
pub fn parse_md5_list(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let sum = it.next()?;
        (it.next()? == file && sum.len() == 32 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| sum.to_ascii_lowercase())
    })
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Client HTTPS (TLS rustls avec ring, racines de confiance de Mozilla intégrées).
pub fn http_agent() -> ureq::Agent {
    install_crypto();
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Client du serveur de Toulouse : IPv4 comme pour le FTP, HTTPS exigé même après une
/// redirection, et le temps de recevoir l'archive avec une connexion lente.
fn archive_agent() -> ureq::Agent {
    install_crypto();
    ureq::Agent::config_builder()
        .https_only(true)
        .ip_family(ureq::config::IpFamily::Ipv4Only)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .timeout_global(Some(ARCHIVE_TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

const USER_AGENT: &str = concat!("kidwarden/", env!("CARGO_PKG_VERSION"));

fn install_crypto() {
    // fournisseur cryptographique de rustls, une fois par processus. ring est
    // « déprécié » faute d'échange de clés post-quantique ; pour télécharger des
    // listes publiques ce n'est pas un enjeu, et il évite de lier aws-lc (C, cmake).
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

pub fn http_get(agent: &ureq::Agent, url: &str) -> Result<String, Text> {
    let mut resp = agent.get(url).call().map_err(|e| Text::ctx(url, e))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_LIST)
        .read_to_string()
        .map_err(|e| Text::ctx(url, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repli_en_https() {
        let ko = |m: &'static str| move || Err::<u8, _>(Text::raw(m));
        // le FTP répond : le HTTPS n'est pas essayé
        assert_eq!(
            ftp_or_https(|| Ok(1), || panic!("HTTPS essayé")).unwrap(),
            (1, Via::Ftp)
        );
        assert_eq!(
            ftp_or_https(ko("bloqué"), || Ok(2)).unwrap(),
            (2, Via::Https)
        );
        // les deux échouent : les deux raisons sont données
        let e = ftp_or_https(ko("bloqué"), ko("éteint"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("bloqué") && e.contains("éteint"), "{e}");
    }

    #[test]
    fn archive_enregistree_et_verifiee() {
        let dest = std::env::temp_dir().join(format!("kidwarden-save-{}", std::process::id()));
        let sum = hex(&Md5::digest(b"archive"));
        assert_eq!(save(&mut &b"archive"[..], &dest, &sum, "x").unwrap(), 7);
        assert_eq!(std::fs::read(&dest).unwrap(), b"archive");
        assert!(save(&mut &b"abimee"[..], &dest, &sum, "x").is_err());
        let _ = std::fs::remove_file(&dest);
    }

    #[test]
    fn liste_des_sommes() {
        let text = "0a3ba3e172bfdfdbe89a11dc9c5527ec  ads.tar.gz\n\
                    AC4A8FADDC55C33A2BFDF1B8EE50DFC5  blacklists.tar.gz\n\
                    nimporte  autre.tar.gz\n";
        assert_eq!(
            parse_md5_list(text, "blacklists.tar.gz").as_deref(),
            Some("ac4a8faddc55c33a2bfdf1b8ee50dfc5")
        );
        assert_eq!(parse_md5_list(text, "autre.tar.gz"), None);
        assert_eq!(parse_md5_list(text, "absent.tar.gz"), None);
        assert_eq!(hex(&Md5::digest(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    }
}
