//! Liste blanche stricte : seules les adresses données par le résolveur sont
//! joignables.
//!
//! Remplace `WHITEIPONLY` du script CTparental, qui n'autorisait que les adresses des
//! catégories. Les listes de Toulouse n'en ont presque pas (des noms seulement) :
//! presque tous les sites permis étaient coupés.
//!
//! Le pare-feu renvoie les requêtes DNS des comptes filtrés à ce relais, qui les
//! passe au résolveur filtrant. Celui-ci ne répond d'adresses que pour les noms
//! permis : le relais ouvre ces adresses dans le pare-feu ([`Gate`]) puis transmet la
//! réponse. Le client peut donc s'y connecter dès qu'il la reçoit.

use crate::firewall::{TABLE, nft_load};
use crate::texts as t;
use kidwarden_core::i18n::Text;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

/// Durée d'ouverture d'une adresse, prolongée à chaque réponse qui la redonne.
const OPEN_FOR: Duration = Duration::from_secs(3600);
/// Durée de vie des réponses transmises, en secondes : les clients redemandent
/// souvent, et retrouvent vite leurs adresses après un rechargement des règles.
const MAX_TTL: u32 = 60;
/// Adresses ouvertes à la fois.
const MAX_OPEN: usize = 50_000;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_QUERIES: usize = 512;
/// Plus grande réponse UDP de dnscrypt-proxy.
const MAX_UDP: usize = 4096;

/// Une adresse ouverte à un profil, désigné par son emplacement (voir dns/render.rs).
type Opened = (u16, IpAddr);

/// Les adresses ouvertes, par profil. Le verrou est gardé pendant les appels à nft : une adresse
/// apprise pendant un rechargement de la table n'est pas perdue.
pub struct Gate {
    open: Mutex<BTreeMap<Opened, Instant>>,
    load: fn(&str) -> Result<(), Text>,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Self::with_loader(nft_load)
    }

    fn with_loader(load: fn(&str) -> Result<(), Text>) -> Arc<Self> {
        Arc::new(Self {
            open: Mutex::default(),
            load,
        })
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<Opened, Instant>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Oublie les adresses d'un profil : ses noms permis ont changé.
    pub fn clear(&self, slot: u16) {
        self.lock().retain(|(s, _), _| *s != slot);
    }

    /// Charge la table ; `script` reçoit les adresses encore ouvertes et les secondes
    /// qu'il leur reste.
    pub fn reload(&self, script: impl FnOnce(&[(Opened, u64)]) -> String) -> Result<(), Text> {
        let mut open = self.lock();
        let now = Instant::now();
        open.retain(|_, until| *until > now);
        let left: Vec<_> = open
            .iter()
            .map(|(a, until)| (*a, (*until - now).as_secs().max(1)))
            .collect();
        (self.load)(&script(&left))
    }

    /// Ouvre des adresses, ou prolonge celles qui vont se refermer.
    fn allow(&self, slot: u16, addrs: &[IpAddr]) -> Result<(), Text> {
        let mut open = self.lock();
        let now = Instant::now();
        let mut due: Vec<IpAddr> = addrs
            .iter()
            .filter(|a| !a.is_loopback() && !a.is_unspecified())
            .filter(|a| {
                open.get(&(slot, **a))
                    .is_none_or(|until| *until < now + OPEN_FOR / 2)
            })
            .copied()
            .collect();
        due.sort();
        due.dedup();
        if due.is_empty() {
            return Ok(());
        }
        if open.len() + due.len() > MAX_OPEN {
            open.retain(|_, until| *until > now);
            if open.len() + due.len() > MAX_OPEN {
                return Err(t::too_many_addresses());
            }
        }
        (self.load)(&allow_script(slot, &due))?;
        open.extend(due.into_iter().map(|a| ((slot, a), now + OPEN_FOR)));
        Ok(())
    }
}

/// Un élément déjà présent garderait son ancienne échéance : il est retiré puis
/// remis dans la même transaction. Le premier « add » évite l'erreur du retrait
/// d'un élément absent.
fn allow_script(slot: u16, addrs: &[IpAddr]) -> String {
    let mut s = String::new();
    for a in addrs {
        let set = if a.is_ipv4() {
            "learned_v4"
        } else {
            "learned_v6"
        };
        let _ = write!(
            s,
            "add element {TABLE} {set}_{slot} {{ {a} }}\n\
             delete element {TABLE} {set}_{slot} {{ {a} }}\n\
             add element {TABLE} {set}_{slot} {{ {a} timeout {}s }}\n",
            OPEN_FOR.as_secs()
        );
    }
    s
}

fn be16(p: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(
        p.get(at..at + 2)?.try_into().ok()?,
    )))
}

/// Position qui suit un nom (étiquettes, ou renvoi vers un nom déjà écrit).
fn skip_name(p: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let n = usize::from(*p.get(at)?);
        match n {
            0 => return Some(at + 1),
            1..=63 => at += n + 1,
            192.. => return Some(at + 2),
            _ => return None,
        }
    }
}

/// Adresses conseillées d'un enregistrement HTTPS ou SVCB (ipv4hint, ipv6hint).
fn hints(data: &[u8]) -> Option<Vec<IpAddr>> {
    let mut out = Vec::new();
    let mut at = skip_name(data, 2)?;
    while at < data.len() {
        let (key, len) = (be16(data, at)?, be16(data, at + 2)?);
        let value = data.get(at + 4..at + 4 + len)?;
        match key {
            4 => out.extend(value.chunks_exact(4).filter_map(address)),
            6 => out.extend(value.chunks_exact(16).filter_map(address)),
            _ => {}
        }
        at += 4 + len;
    }
    Some(out)
}

fn address(b: &[u8]) -> Option<IpAddr> {
    if let Ok(v4) = <[u8; 4]>::try_from(b) {
        return Some(Ipv4Addr::from(v4).into());
    }
    <[u8; 16]>::try_from(b)
        .ok()
        .map(|v6| Ipv6Addr::from(v6).into())
}

/// Adresses d'une réponse DNS, dont les durées de vie sont ramenées à [`MAX_TTL`].
/// `None` : message illisible.
fn read_answer(p: &mut [u8]) -> Option<Vec<IpAddr>> {
    const A: usize = 1;
    const AAAA: usize = 28;
    const OPT: usize = 41;
    const SVCB: usize = 64;
    const HTTPS: usize = 65;
    let is_answer = p.get(2)? & 0x80 != 0;
    let records = be16(p, 6)? + be16(p, 8)? + be16(p, 10)?;
    let mut at = 12;
    for _ in 0..be16(p, 4)? {
        at = skip_name(p, at)? + 4;
    }
    let mut out = Vec::new();
    for _ in 0..records {
        at = skip_name(p, at)?;
        let (kind, len) = (be16(p, at)?, be16(p, at + 8)?);
        // le « TTL » d'OPT porte des drapeaux
        if kind != OPT {
            let ttl = p.get_mut(at + 4..at + 8)?;
            let old = u32::from_be_bytes((&*ttl).try_into().ok()?);
            ttl.copy_from_slice(&old.min(MAX_TTL).to_be_bytes());
        }
        let data = p.get(at + 10..at + 10 + len)?;
        match kind {
            A if len == 4 => out.extend(address(data)),
            AAAA if len == 16 => out.extend(address(data)),
            SVCB | HTTPS => out.extend(hints(data)?),
            _ => {}
        }
        at += 10 + len;
    }
    is_answer.then_some(out)
}

/// Ouvre les adresses d'une réponse avant de la rendre au client.
async fn learn(gate: &Arc<Gate>, slot: u16, mut answer: Vec<u8>) -> Vec<u8> {
    let mut changed = answer.clone();
    let Some(addrs) = read_answer(&mut changed) else {
        return answer;
    };
    std::mem::swap(&mut answer, &mut changed);
    if !addrs.is_empty() {
        let gate = gate.clone();
        let done = tokio::task::spawn_blocking(move || gate.allow(slot, &addrs)).await;
        if let Ok(Err(e)) = done {
            eprintln!("{}", e.context(t::firewall()));
        }
    }
    answer
}

async fn ask_udp(upstream: SocketAddr, query: &[u8]) -> std::io::Result<Vec<u8>> {
    let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    sock.connect(upstream).await?;
    sock.send(query).await?;
    let mut buf = vec![0; MAX_UDP];
    loop {
        let n = sock.recv(&mut buf).await?;
        // même numéro que la question
        if n >= 12 && buf[..2] == query[..2] {
            buf.truncate(n);
            return Ok(buf);
        }
    }
}

async fn read_tcp(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut msg = vec![0; usize::from(s.read_u16().await?)];
    s.read_exact(&mut msg).await?;
    Ok(msg)
}

async fn write_tcp(s: &mut TcpStream, msg: &[u8]) -> std::io::Result<()> {
    let len = u16::try_from(msg.len()).map_err(std::io::Error::other)?;
    s.write_all(&[&len.to_be_bytes()[..], msg].concat()).await
}

async fn serve_udp(sock: Arc<UdpSocket>, upstream: SocketAddr, gate: Arc<Gate>, slot_id: u16) {
    let slots = Arc::new(Semaphore::new(MAX_QUERIES));
    let mut buf = vec![0; MAX_UDP];
    loop {
        let Ok((n, from)) = sock.recv_from(&mut buf).await else {
            // erreur d'un envoi précédent (client parti) : sans conséquence
            tokio::time::sleep(Duration::from_millis(5)).await;
            continue;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        if n < 12 {
            continue;
        }
        let (query, sock, gate) = (buf[..n].to_vec(), sock.clone(), gate.clone());
        tokio::spawn(async move {
            if let Ok(Ok(a)) = tokio::time::timeout(TIMEOUT, ask_udp(upstream, &query)).await {
                let _ = sock.send_to(&learn(&gate, slot_id, a).await, from).await;
            }
            drop(slot);
        });
    }
}

async fn serve_tcp(listener: TcpListener, upstream: SocketAddr, gate: Arc<Gate>, slot_id: u16) {
    let slots = Arc::new(Semaphore::new(MAX_QUERIES));
    loop {
        let Ok((mut client, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let gate = gate.clone();
        tokio::spawn(async move {
            // plusieurs questions peuvent se suivre sur la même connexion
            while let Ok(Ok(query)) = tokio::time::timeout(TIMEOUT, read_tcp(&mut client)).await {
                let answer = tokio::time::timeout(TIMEOUT, async {
                    let mut up = TcpStream::connect(upstream).await?;
                    write_tcp(&mut up, &query).await?;
                    read_tcp(&mut up).await
                });
                let Ok(Ok(a)) = answer.await else { break };
                if write_tcp(&mut client, &learn(&gate, slot_id, a).await)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            drop(slot);
        });
    }
}

/// Le relais en route ; il s'arrête quand il est abandonné.
pub struct Relay {
    listen: Vec<SocketAddr>,
    tasks: Vec<JoinHandle<()>>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

impl Relay {
    pub async fn start(
        listen: &[SocketAddr],
        upstream: SocketAddr,
        gate: &Arc<Gate>,
        slot: u16,
    ) -> Result<Self, Text> {
        let mut relay = Self {
            listen: Vec::new(),
            tasks: Vec::new(),
        };
        for addr in listen {
            let err = |e| Text::ctx(addr, e);
            let udp = UdpSocket::bind(addr).await.map_err(err)?;
            let tcp = TcpListener::bind(addr).await.map_err(err)?;
            relay.listen.push(*addr);
            relay.tasks.push(tokio::spawn(serve_udp(
                udp.into(),
                upstream,
                gate.clone(),
                slot,
            )));
            relay
                .tasks
                .push(tokio::spawn(serve_tcp(tcp, upstream, gate.clone(), slot)));
        }
        Ok(relay)
    }

    /// Écoute-t-il toujours, et sur ces adresses ?
    pub fn serves(&self, listen: &[SocketAddr]) -> bool {
        self.listen == listen && self.tasks.iter().all(|t| !t.is_finished())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Réponse à « a.fr » : CNAME, A, AAAA, HTTPS (avec ipv4hint) et OPT.
    fn answer() -> Vec<u8> {
        let mut p = vec![0x12, 0x34, 0x81, 0x80, 0, 1, 0, 4, 0, 0, 0, 1];
        p.extend(b"\x01a\x02fr\x00\x00\x01\x00\x01");
        let mut rr = |name: &[u8], kind: u16, ttl: u32, data: &[u8]| {
            p.extend(name);
            p.extend(kind.to_be_bytes());
            p.extend([0, 1]);
            p.extend(ttl.to_be_bytes());
            p.extend((data.len() as u16).to_be_bytes());
            p.extend(data);
        };
        rr(&[0xc0, 12], 5, 2400, b"\x01b\xc0\x0e");
        rr(&[0xc0, 12], 1, 2400, &[192, 0, 2, 1]);
        rr(
            &[0xc0, 12],
            28,
            30,
            &"2001:db8::1".parse::<Ipv6Addr>().unwrap().octets(),
        );
        // priorité 1, cible « . », alpn=h2, ipv4hint=192.0.2.2
        rr(
            &[0xc0, 12],
            65,
            2400,
            &[0, 1, 0, 0, 1, 0, 3, 2, b'h', b'2', 0, 4, 0, 4, 192, 0, 2, 2],
        );
        rr(&[0], 41, 0x8000, &[]);
        p
    }

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|a| a.parse().unwrap()).collect()
    }

    #[test]
    fn adresses_d_une_reponse() {
        let mut p = answer();
        assert_eq!(
            read_answer(&mut p),
            Some(ips(&["192.0.2.1", "2001:db8::1", "192.0.2.2"]))
        );
        // durées de vie : 60 au plus, 30 gardée ; les drapeaux d'OPT intacts
        let count = |ttl: u32| p.windows(4).filter(|w| *w == ttl.to_be_bytes()).count();
        assert_eq!((count(60), count(30), count(2400)), (3, 1, 0));
        assert_eq!(count(0x8000), 1);
        // une question n'ouvre rien
        let mut q = answer();
        q[2] = 0x01;
        assert_eq!(read_answer(&mut q), None);
    }

    #[test]
    fn reponses_illisibles() {
        let full = answer();
        for n in 0..full.len() {
            assert_eq!(read_answer(&mut full[..n].to_vec()), None, "{n} octets");
        }
    }

    #[test]
    fn ouverture() {
        static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let gate = Gate::with_loader(|s| {
            CALLS.lock().unwrap().push(s.to_owned());
            Ok(())
        });
        let a = ips(&["192.0.2.1", "2001:db8::1", "192.0.2.1", "127.0.0.11"]);
        gate.allow(3, &a).unwrap();
        // déjà ouvertes : nft n'est pas rappelé
        gate.allow(3, &a).unwrap();
        {
            let calls = CALLS.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].lines().count(), 6);
            assert!(
                calls[0].contains(
                    "add element inet kidwarden learned_v4_3 { 192.0.2.1 timeout 3600s }"
                )
            );
            assert!(calls[0].contains("learned_v6_3 { 2001:db8::1 timeout"));
            assert!(!calls[0].contains("127.0.0.11"));
        }
        // un rechargement de la table les garde
        gate.reload(|open| {
            assert_eq!(open.len(), 2);
            String::new()
        })
        .unwrap();
        // un autre profil garde les siennes
        gate.clear(2);
        assert_eq!(gate.lock().len(), 2);
        gate.clear(3);
        gate.reload(|open| {
            assert!(open.is_empty());
            String::new()
        })
        .unwrap();
        // refusée par nft : pas retenue, donc retentée à la réponse suivante
        let bad = Gate::with_loader(|_| Err(Text::raw("non")));
        assert!(bad.allow(3, &a).is_err() && bad.lock().is_empty());
    }

    #[tokio::test]
    async fn relais() {
        let up = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let upstream = up.local_addr().unwrap();
        let up_tcp = TcpListener::bind(upstream).await.unwrap();
        tokio::spawn(async move {
            let mut b = [0; 512];
            let (_, from) = up.recv_from(&mut b).await.unwrap();
            up.send_to(&answer(), from).await.unwrap();
        });
        tokio::spawn(async move {
            let (mut s, _) = up_tcp.accept().await.unwrap();
            read_tcp(&mut s).await.unwrap();
            write_tcp(&mut s, &answer()).await.unwrap();
        });
        let gate = Gate::with_loader(|_| Ok(()));
        // un port libre
        let addr = {
            let s = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            s.local_addr().unwrap()
        };
        let relay = Relay::start(&[addr], upstream, &gate, 3).await.unwrap();
        assert!(relay.serves(&[addr]) && !relay.serves(&[]));
        let mut expected = answer();
        read_answer(&mut expected).unwrap();
        let query = &answer()[..22];

        let c = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        c.send_to(query, addr).await.unwrap();
        let mut b = [0; 512];
        let n = c.recv(&mut b).await.unwrap();
        assert_eq!(b[..n], expected);
        // ouvertes avant que la réponse n'arrive au client
        assert_eq!(gate.lock().len(), 3);

        gate.clear(3);
        let mut c = TcpStream::connect(addr).await.unwrap();
        write_tcp(&mut c, query).await.unwrap();
        assert_eq!(read_tcp(&mut c).await.unwrap(), expected);
        assert_eq!(gate.lock().len(), 3);
    }
}
