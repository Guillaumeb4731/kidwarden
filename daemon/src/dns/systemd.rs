//! Pilotage du service kidwarden-dnscrypt par systemd (D-Bus), et vérification
//! que le résolveur répond.

use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::UdpSocket;
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait Manager {
    fn load_unit(&self, name: &str) -> zbus::Result<OwnedObjectPath>;
    fn start_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
    fn restart_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
    fn stop_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Unit",
    default_service = "org.freedesktop.systemd1"
)]
trait Unit {
    #[zbus(property)]
    fn active_state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn load_state(&self) -> zbus::Result<String>;
}

pub struct Service {
    name: String,
}

fn err(e: zbus::Error) -> String {
    format!("systemd : {e}")
}

impl Service {
    pub fn new(name: String) -> Self {
        Self { name }
    }

    async fn manager(&self) -> Result<ManagerProxy<'static>, String> {
        ManagerProxy::new(crate::polkit::bus().await?)
            .await
            .map_err(err)
    }

    /// État du service : active, inactive, failed, activating…
    pub async fn state(&self) -> Result<String, String> {
        let path = self
            .manager()
            .await?
            .load_unit(&self.name)
            .await
            .map_err(err)?;
        let unit = UnitProxy::builder(crate::polkit::bus().await?)
            .path(path)
            .map_err(err)?
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(err)?;
        if unit.load_state().await.map_err(err)? == "not-found" {
            return Err(format!(
                "le service {} n'est pas installé (paquet incomplet)",
                self.name
            ));
        }
        unit.active_state().await.map_err(err)
    }

    pub async fn start(&self) -> Result<(), String> {
        self.manager()
            .await?
            .start_unit(&self.name, "replace")
            .await
            .map(drop)
            .map_err(err)
    }

    pub async fn restart(&self) -> Result<(), String> {
        self.manager()
            .await?
            .restart_unit(&self.name, "replace")
            .await
            .map(drop)
            .map_err(err)
    }

    pub async fn stop(&self) -> Result<(), String> {
        self.manager()
            .await?
            .stop_unit(&self.name, "replace")
            .await
            .map(drop)
            .map_err(err)
    }

    /// Attend que le résolveur réponde ; il charge d'abord la liste des serveurs
    /// et les règles (plusieurs millions de noms).
    pub async fn wait_ready(&self, addr: SocketAddr, limit: Duration) -> Result<(), String> {
        let begin = tokio::time::Instant::now();
        let until = begin + limit;
        loop {
            let state = self.state().await?;
            // « inactive » un instant pendant un redémarrage : on lui laisse 5 s
            let stopped = state == "failed"
                || (state == "inactive" && begin.elapsed() > Duration::from_secs(5));
            if stopped {
                return Err(format!(
                    "dnscrypt-proxy s'est arrêté ({state}) : voir « journalctl -u {} »",
                    self.name
                ));
            }
            if probe(addr).await {
                return Ok(());
            }
            if tokio::time::Instant::now() >= until {
                return Err(format!(
                    "dnscrypt-proxy ne répond pas après {} s : voir « journalctl -u {} »",
                    limit.as_secs(),
                    self.name
                ));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// Requête DNS (type A) pour `name`.
fn query(id: u16, name: &str) -> Vec<u8> {
    let mut q = Vec::with_capacity(64);
    q.extend_from_slice(&id.to_be_bytes());
    // récursion demandée, une question
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}

/// Passe un nom (étiquettes, ou pointeur de compression).
fn skip_name(r: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let len = *r.get(i)?;
        match len {
            0 => return Some(i + 1),
            l if l & 0xc0 == 0xc0 => return Some(i + 2),
            l => i += 1 + usize::from(l),
        }
    }
}

/// La réponse donne-t-elle `want` pour la requête `id` ?
fn answers(r: &[u8], id: u16, want: [u8; 4]) -> bool {
    let check = || -> Option<bool> {
        if r.len() < 12 || r[0..2] != id.to_be_bytes() || r[3] & 0x0f != 0 {
            return Some(false);
        }
        let qd = u16::from_be_bytes([r[4], r[5]]);
        let an = u16::from_be_bytes([r[6], r[7]]);
        let mut i = 12;
        for _ in 0..qd {
            i = skip_name(r, i)? + 4;
        }
        for _ in 0..an {
            i = skip_name(r, i)?;
            let head = r.get(i..i + 10)?;
            let (kind, len) = (
                u16::from_be_bytes([head[0], head[1]]),
                usize::from(u16::from_be_bytes([head[8], head[9]])),
            );
            let data = r.get(i + 10..i + 10 + len)?;
            if kind == 1 && data == want {
                return Some(true);
            }
            i += 10 + len;
        }
        Some(false)
    };
    check().unwrap_or(false)
}

/// Le résolveur répond-il au nom de vérification ?
pub async fn probe(addr: SocketAddr) -> bool {
    use super::render::{PROBE_ANSWER, PROBE_NAME};
    let Ok(sock) = UdpSocket::bind("127.0.0.1:0").await else {
        return false;
    };
    let id = (std::process::id() as u16) ^ 0x4b57;
    if sock.send_to(&query(id, PROBE_NAME), addr).await.is_err() {
        return false;
    }
    let mut buf = [0u8; 512];
    match tokio::time::timeout(Duration::from_secs(2), sock.recv(&mut buf)).await {
        Ok(Ok(n)) => answers(&buf[..n], id, PROBE_ANSWER),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requete_et_reponse() {
        let q = query(7, "ready.kidwarden.invalid");
        assert_eq!(&q[12..18], b"\x05ready");
        // réponse : la question recopiée puis un A par pointeur sur le nom
        let mut r = q.clone();
        r[2] = 0x81;
        r[3] = 0x80;
        r[7] = 1;
        r.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 127, 0, 0, 10]);
        assert!(answers(&r, 7, [127, 0, 0, 10]));
        assert!(!answers(&r, 8, [127, 0, 0, 10]));
        assert!(!answers(&r, 7, [127, 0, 0, 1]));
        // NXDOMAIN
        let mut nx = r.clone();
        nx[3] = 0x83;
        assert!(!answers(&nx, 7, [127, 0, 0, 10]));
        // tronquée
        assert!(!answers(&r[..r.len() - 2], 7, [127, 0, 0, 10]));
    }
}
