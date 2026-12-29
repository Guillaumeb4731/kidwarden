//! Téléchargements : FTP pour l'université de Toulouse, HTTPS pour les sources
//! complémentaires. Tout est borné en temps et en taille.

use md5::{Digest, Md5};
use std::io::{Read, Write};
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;
use suppaftp::FtpStream;
use suppaftp::types::FileType;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Plus grande archive acceptée (elle fait environ 26 Mo).
const MAX_ARCHIVE: u64 = 512 << 20;
/// Plus grande liste complémentaire acceptée.
const MAX_LIST: u64 = 64 << 20;

/// Serveur FTP, dossier et fichiers de la liste de Toulouse.
pub struct Ftp {
    pub host: &'static str,
    pub dir: &'static str,
    pub archive: &'static str,
    pub sums: &'static str,
}

pub const TOULOUSE: Ftp = Ftp {
    host: "ftp.ut-capitole.fr",
    dir: "/pub/reseau/cache/squidguard_contrib",
    archive: "blacklists.tar.gz",
    sums: "MD5SUM.LST",
};

impl Ftp {
    /// Connexion anonyme, en IPv4 : le serveur n'a pas d'adresse IPv6 et la
    /// recherche AAAA met une quinzaine de secondes à échouer.
    fn connect(&self) -> Result<FtpStream, String> {
        let addr: SocketAddr = (self.host, 21)
            .to_socket_addrs()
            .map_err(|e| format!("{} : {e}", self.host))?
            .find(SocketAddr::is_ipv4)
            .ok_or_else(|| format!("{} : pas d'adresse IPv4", self.host))?;
        let mut ftp = FtpStream::connect_timeout(addr, CONNECT_TIMEOUT)
            .map_err(|e| format!("{} : {e}", self.host))?;
        let _ = ftp.get_ref().set_read_timeout(Some(READ_TIMEOUT));
        ftp.login("anonymous", "anonymous@")
            .map_err(|e| format!("{} : connexion refusée : {e}", self.host))?;
        ftp.transfer_type(FileType::Binary)
            .map_err(|e| format!("{} : {e}", self.host))?;
        Ok(ftp)
    }

    /// Somme MD5 de l'archive, lue dans MD5SUM.LST.
    pub fn archive_md5(&self) -> Result<String, String> {
        let mut ftp = self.connect()?;
        let path = format!("{}/{}", self.dir, self.sums);
        let text = ftp
            .retr_as_buffer(&path)
            .map_err(|e| format!("{path} : {e}"))?
            .into_inner();
        let _ = ftp.quit();
        parse_md5_list(&String::from_utf8_lossy(&text), self.archive)
            .ok_or_else(|| format!("{path} : somme de {} introuvable", self.archive))
    }

    /// Télécharge l'archive dans `dest` et vérifie sa somme MD5.
    pub fn download_archive(&self, dest: &Path, md5: &str) -> Result<u64, String> {
        let mut ftp = self.connect()?;
        let path = format!("{}/{}", self.dir, self.archive);
        let mut stream = ftp
            .retr_as_stream(&path)
            .map_err(|e| format!("{path} : {e}"))?;
        let _ = stream.get_ref().set_read_timeout(Some(READ_TIMEOUT));
        let mut file =
            std::fs::File::create(dest).map_err(|e| format!("{} : {e}", dest.display()))?;
        let mut hasher = Md5::new();
        let mut buf = vec![0u8; 64 << 10];
        let mut total = 0u64;
        loop {
            let n = stream.read(&mut buf).map_err(|e| format!("{path} : {e}"))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > MAX_ARCHIVE {
                return Err(format!("{path} : archive anormalement grande"));
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n])
                .map_err(|e| format!("{} : {e}", dest.display()))?;
        }
        ftp.finalize_retr_stream(stream)
            .map_err(|e| format!("{path} : {e}"))?;
        let _ = ftp.quit();
        file.sync_all()
            .map_err(|e| format!("{} : {e}", dest.display()))?;
        let got = hex(&hasher.finalize());
        if got != md5 {
            return Err(format!(
                "{path} : somme MD5 incorrecte ({got} au lieu de {md5}), archive abîmée"
            ));
        }
        Ok(total)
    }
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
    // fournisseur cryptographique de rustls, une fois par processus. ring est
    // « déprécié » faute d'échange de clés post-quantique ; pour télécharger des
    // listes publiques ce n'est pas un enjeu, et il évite de lier aws-lc (C, cmake).
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("kidwarden/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub fn http_get(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut resp = agent.get(url).call().map_err(|e| format!("{url} : {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_LIST)
        .read_to_string()
        .map_err(|e| format!("{url} : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
