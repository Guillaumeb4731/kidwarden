//! Autorité de certification locale de KidWarden.
//!
//! Créée par le démon dans /var/lib/kidwarden/browsers/ca (clé lisible par root
//! seulement), elle signera les certificats des pages de recherche sécurisée que
//! le démon servira en HTTPS. Elle est limitée à ces noms (contrainte de noms) :
//! même volée, sa clé ne permettrait pas d'usurper un autre site.

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, GeneralSubtree, IsCa, Issuer,
    KeyPair, KeyUsagePurpose, NameConstraints, SerialNumber,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use time::OffsetDateTime;

/// Noms que l'autorité peut certifier (et leurs sous-domaines) : les moteurs dont
/// la recherche sécurisée demande une page servie par la machine. Changer cette
/// liste recrée l'autorité.
pub const HOSTS: &[&str] = &["search.brave.com", "qwant.com", "search.lilo.org"];

const CERT: &str = "ca.crt";
const KEY: &str = "ca.key";
const META: &str = "ca.json";
/// Durée de validité.
const LIFETIME: i64 = 10 * 365 * 86400;
/// Recréée quand il lui reste moins d'un an.
const RENEW_BEFORE: i64 = 365 * 86400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Meta {
    hosts: Vec<String>,
    not_after: i64,
    /// Nom commun du sujet : il faut le même pour signer (absent : autorité d'une
    /// version précédente, recréée).
    #[serde(default)]
    common_name: Option<String>,
}

/// L'autorité en place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ca {
    pub pem: String,
    pub der: Vec<u8>,
    /// SHA-256 du certificat, en hexadécimal par paires (AB:CD:…).
    pub fingerprint: String,
}

impl Ca {
    fn from_pem(pem: String) -> io::Result<Self> {
        let der = pem_body(&pem)
            .ok_or_else(|| invalid(&crate::texts::unreadable_certificate().to_string()))?;
        let digest = ring::digest::digest(&ring::digest::SHA256, &der);
        let fingerprint = digest
            .as_ref()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":");
        Ok(Self {
            pem,
            der,
            fingerprint,
        })
    }

    /// Le certificat en base64 sur une ligne (DER), pour les politiques de Chromium.
    pub fn base64(&self) -> String {
        self.pem
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .map(str::trim)
            .collect()
    }
}

fn invalid(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_owned())
}

/// Corps d'un PEM, décodé.
fn pem_body(pem: &str) -> Option<Vec<u8>> {
    let b64: String = pem
        .lines()
        .skip_while(|l| !l.starts_with("-----BEGIN CERTIFICATE-----"))
        .skip(1)
        .take_while(|l| !l.starts_with("-----END"))
        .map(str::trim)
        .collect();
    base64_decode(&b64)
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let s = s.trim_end_matches('=').as_bytes();
    if s.is_empty() || s.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn hostname() -> String {
    // le noyau le connaît même sans /etc/hostname (Fedora le reçoit du DHCP)
    ["/proc/sys/kernel/hostname", "/etc/hostname"]
        .iter()
        .filter_map(|f| fs::read_to_string(f).ok())
        .map(|h| h.trim().to_owned())
        .find(|h| !h.is_empty() && h.len() <= 40 && h != "localhost")
        .unwrap_or_else(|| "localhost".into())
}

/// L'autorité de `dir`, créée ou recréée si besoin (absente, illisible, limitée à
/// d'autres noms, bientôt expirée).
pub fn ensure(dir: &Path, now: i64) -> io::Result<Ca> {
    let wanted: Vec<String> = HOSTS.iter().map(|h| h.to_string()).collect();
    let meta: Option<Meta> = fs::read(dir.join(META))
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok());
    let reusable = meta.as_ref().is_some_and(|m| {
        m.hosts == wanted && m.not_after - now > RENEW_BEFORE && m.common_name.is_some()
    }) && fs::read_to_string(dir.join(KEY))
        .ok()
        .is_some_and(|k| KeyPair::from_pem(&k).is_ok());
    if reusable {
        if let Ok(ca) = fs::read_to_string(dir.join(CERT)).and_then(Ca::from_pem) {
            return Ok(ca);
        }
    }
    create(dir, &wanted, now)
}

fn create(dir: &Path, hosts: &[String], now: i64) -> io::Result<Ca> {
    let err = |e: rcgen::Error| io::Error::other(e.to_string());
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;

    let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let common_name = format!("KidWarden CA {}", hostname());
    let mut params = ca_params(&common_name);
    params.name_constraints = Some(NameConstraints {
        permitted_subtrees: hosts
            .iter()
            .map(|h| GeneralSubtree::DnsName(h.clone()))
            .collect(),
        excluded_subtrees: Vec::new(),
    });
    let mut serial = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut serial)
        .map_err(|_| io::Error::other(crate::texts::no_random().to_string()))?;
    serial[0] &= 0x7f;
    params.serial_number = Some(SerialNumber::from_slice(&serial));
    let at = |t: i64| OffsetDateTime::from_unix_timestamp(t).map_err(|e| invalid(&e.to_string()));
    let not_after = now + LIFETIME;
    params.not_before = at(now - 86400)?;
    params.not_after = at(not_after)?;
    let cert = params.self_signed(&key).map_err(err)?;

    // la clé d'abord, puis le certificat, puis la description : une autorité
    // interrompue en route est recréée au passage suivant
    write_private(&dir.join(KEY), key.serialize_pem().as_bytes())?;
    write_atomic(&dir.join(CERT), cert.pem().as_bytes(), 0o644)?;
    let meta = Meta {
        hosts: hosts.to_vec(),
        not_after,
        common_name: Some(common_name),
    };
    write_atomic(
        &dir.join(META),
        &serde_json::to_vec_pretty(&meta).expect("sérialisable"),
        0o644,
    )?;
    eprintln!("{}", crate::texts::ca_created());
    Ca::from_pem(cert.pem())
}

/// Sujet et usages de l'autorité : ce que l'émetteur doit reprendre à l'identique.
fn ca_params(common_name: &str) -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut name = DistinguishedName::new();
    name.push(DnType::OrganizationName, "KidWarden");
    name.push(DnType::CommonName, common_name);
    params.distinguished_name = name;
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params
}

/// L'autorité en place dans `dir` et de quoi signer avec elle (créée auparavant
/// par [`ensure`]).
pub fn issuer(dir: &Path) -> io::Result<(Ca, Issuer<'static, KeyPair>)> {
    let meta: Meta =
        serde_json::from_slice(&fs::read(dir.join(META))?).map_err(|e| invalid(&e.to_string()))?;
    let cn = meta
        .common_name
        .ok_or_else(|| invalid(&crate::texts::no_common_name().to_string()))?;
    let key = KeyPair::from_pem(&fs::read_to_string(dir.join(KEY))?)
        .map_err(|e| invalid(&e.to_string()))?;
    let ca = Ca::from_pem(fs::read_to_string(dir.join(CERT))?)?;
    Ok((ca, Issuer::new(ca_params(&cn), key)))
}

fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&tmp, path)
}

/// Remplace `path` d'un coup (fichier temporaire puis renommage).
pub fn write_atomic(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fichier");
    let tmp = path.with_file_name(format!(".{name}.kidwarden.tmp"));
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    // le masque de création ne doit pas retirer la lecture aux autres
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("kidwarden-ca-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn base64() {
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(base64_decode("TQ==").unwrap(), b"M");
        assert!(base64_decode("T").is_none());
        assert!(base64_decode("T!==").is_none());
    }

    #[test]
    fn creee_puis_reprise() {
        let d = tmp("reprise");
        let now = 1_800_000_000;
        let a = ensure(&d, now).unwrap();
        assert!(a.pem.starts_with("-----BEGIN CERTIFICATE-----"));
        assert_eq!(a.fingerprint.len(), 32 * 3 - 1);
        assert_eq!(base64_decode(&a.base64()).unwrap(), a.der);
        let mode = |f: &str| fs::metadata(d.join(f)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(KEY), 0o600);
        assert_eq!(mode(CERT), 0o644);
        assert_eq!(mode(""), 0o700);
        // reprise telle quelle
        assert_eq!(ensure(&d, now + 86400).unwrap(), a);
        // recréée près de l'expiration
        assert_ne!(ensure(&d, now + LIFETIME - 100 * 86400).unwrap(), a);
        // recréée si la clé manque
        let b = ensure(&d, now).unwrap();
        fs::remove_file(d.join(KEY)).unwrap();
        assert_ne!(ensure(&d, now).unwrap(), b);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn contrainte_de_noms() {
        let d = tmp("noms");
        let a = ensure(&d, 1_800_000_000).unwrap();
        // les noms permis figurent en clair dans le certificat (dNSName, IA5String)
        for h in HOSTS {
            assert!(
                a.der.windows(h.len()).any(|w| w == h.as_bytes()),
                "{h} absent"
            );
        }
        fs::remove_dir_all(&d).unwrap();
    }
}
