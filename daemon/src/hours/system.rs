//! Ce que les horaires demandent au système : heure locale, sessions (logind),
//! connexions web, verrouillage des comptes, notifications.

use crate::firewall::Nets;
use crate::texts as t;
use kidwarden_core::i18n::{Lang, Text};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::zvariant::OwnedObjectPath;

/// L'heure locale (fuseau de /etc/localtime).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    /// AAAA-MM-JJ : change à minuit, remet les compteurs à zéro.
    pub date: String,
    /// 0 = lundi … 6 = dimanche.
    pub weekday: usize,
    /// Minutes depuis minuit.
    pub minute: u16,
}

pub fn local_now() -> Local {
    // SAFETY : localtime_r écrit dans `tm`, que nous possédons ; tzset lit TZ et /etc/localtime.
    let tm = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::tzset();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    Local {
        date: format!(
            "{:04}-{:02}-{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        ),
        weekday: ((tm.tm_wday + 6) % 7) as usize,
        minute: (tm.tm_hour * 60 + tm.tm_min) as u16,
    }
}

/// Secondes jusqu'à la prochaine minute pleine.
pub fn until_next_minute() -> Duration {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    Duration::from_millis(60_000 - (now.as_millis() % 60_000) as u64 + 200)
}

#[zbus::proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait LoginManager {
    fn list_users(&self) -> zbus::Result<Vec<(u32, String, OwnedObjectPath)>>;
    fn terminate_user(&self, uid: u32) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.login1.User",
    default_service = "org.freedesktop.login1"
)]
trait LoginUser {
    #[zbus(property)]
    fn state(&self) -> zbus::Result<String>;
}

fn err(e: zbus::Error) -> Text {
    Text::ctx("logind", e)
}

/// Comptes qui ont une session ouverte (état « active » ou « online » ; une
/// session qui se ferme ou un compte « lingering » sans session ne comptent pas).
pub async fn logged_in() -> Result<BTreeSet<u32>, Text> {
    let bus = crate::polkit::bus().await?;
    let m = LoginManagerProxy::new(bus).await.map_err(err)?;
    let mut out = BTreeSet::new();
    for (uid, _, path) in m.list_users().await.map_err(err)? {
        let user = LoginUserProxy::builder(bus)
            .path(path)
            .map_err(err)?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .map_err(err)?;
        if matches!(user.state().await.as_deref(), Ok("active" | "online")) {
            out.insert(uid);
        }
    }
    Ok(out)
}

/// Ferme toutes les sessions d'un compte et arrête ses processus.
pub async fn terminate(uid: u32) -> Result<(), Text> {
    let bus = crate::polkit::bus().await?;
    LoginManagerProxy::new(bus)
        .await
        .map_err(err)?
        .terminate_user(uid)
        .await
        .map_err(err)
}

/// Lit une ligne de /proc/net/{tcp,tcp6,udp,udp6} : (uid, adresse distante, port
/// distant, état). Une adresse IPv4 vue par une socket IPv6 est rendue en IPv4.
fn socket_line(line: &str) -> Option<(u32, IpAddr, u16, u8)> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let (remote, state, uid) = (f.get(2)?, f.get(3)?, f.get(7)?);
    let (addr, port) = remote.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let state = u8::from_str_radix(state, 16).ok()?;
    let addr = match addr.len() {
        8 => IpAddr::V4(u32::from_str_radix(addr, 16).ok()?.swap_bytes().into()),
        32 => {
            // quatre mots de 32 bits, chacun dans l'ordre de la machine
            let mut b = [0u8; 16];
            for i in 0..4 {
                let w = u32::from_str_radix(&addr[i * 8..i * 8 + 8], 16).ok()?;
                b[i * 4..i * 4 + 4].copy_from_slice(&w.swap_bytes().to_be_bytes());
            }
            IpAddr::from(b).to_canonical()
        }
        _ => return None,
    };
    Some((uid.parse().ok()?, addr, port, state))
}

/// Comptes qui naviguent : une connexion établie vers le port 80 ou 443 (TCP,
/// ou UDP connecté pour QUIC/HTTP3), hors boucle locale et hors de `uncounted`.
pub fn browsing(proc_net: &Path, uncounted: &Nets) -> BTreeSet<u32> {
    const ESTABLISHED: u8 = 1;
    let mut out = BTreeSet::new();
    for f in ["tcp", "tcp6", "udp", "udp6"] {
        let text = std::fs::read_to_string(proc_net.join(f)).unwrap_or_default();
        for line in text.lines().skip(1) {
            if let Some((uid, addr, port, state)) = socket_line(line) {
                if state == ESTABLISHED
                    && (port == 80 || port == 443)
                    && !addr.is_loopback()
                    && !uncounted.contains(addr)
                {
                    out.insert(uid);
                }
            }
        }
    }
    out
}

/// Comptes membres de wheel, sudo ou admin (groupe secondaire ou principal).
pub fn administrators(group: &str, passwd: &str) -> BTreeSet<String> {
    let mut gids = BTreeSet::new();
    let mut out = BTreeSet::new();
    for line in group.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 4 && matches!(f[0], "wheel" | "sudo" | "admin") {
            gids.insert(f[2].to_owned());
            out.extend(f[3].split(',').filter(|u| !u.is_empty()).map(str::to_owned));
        }
    }
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 4 && gids.contains(f[3]) {
            out.insert(f[0].to_owned());
        }
    }
    out
}

fn find(name: &str) -> Option<String> {
    ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
        .iter()
        .map(|d| format!("{d}/{name}"))
        .find(|p| Path::new(p).is_file())
}

/// Verrouille (`-L`) ou déverrouille (`-U`) le mot de passe d'un compte. usermod
/// écrit /etc/shadow, que le démon ne peut pas modifier (ProtectSystem=strict) :
/// systemd le lance hors du bac à sable, comme service éphémère.
pub async fn set_locked(name: &str, lock: bool) -> Result<(), Text> {
    let run = find("systemd-run").ok_or_else(|| t::command_not_found("systemd-run"))?;
    let usermod = find("usermod").ok_or_else(|| t::command_not_found("usermod"))?;
    let out = tokio::process::Command::new(run)
        .args(["--wait", "--quiet", "--collect", "--service-type=oneshot"])
        .arg(usermod)
        .arg(if lock { "-L" } else { "-U" })
        .arg("--")
        .arg(name)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| Text::ctx("systemd-run", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Text::ctx(
            format!("usermod {} {name}", if lock { "-L" } else { "-U" }),
            String::from_utf8_lossy(&out.stderr).trim(),
        ))
    }
}

/// Dernière notification de chaque compte (uid), donnée par son bureau.
pub type Shown = Arc<Mutex<BTreeMap<u32, u32>>>;

/// Affiche une notification sur le bureau d'un compte : le démon se relance
/// sous l'identité du compte (`--notify`), qui seul peut joindre son bus D-Bus
/// de session. Le texte part dans toutes les langues : le compte y prend la sienne.
///
/// Elle remplace la précédente du compte (`shown`) : GNOME garde une notification
/// critique à l'écran, et cacherait les suivantes derrière elle.
pub fn notify(uid: u32, gid: u32, summary: &str, body: &Text, shown: &Shown) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let bus = format!("/run/user/{uid}/bus");
    if !Path::new(&bus).exists() {
        return;
    }
    let replaces = lock(shown).get(&uid).copied().unwrap_or(0);
    let child = tokio::process::Command::new(exe)
        .arg("--notify")
        .arg(summary)
        .arg(serde_json::to_string(body).expect("texte sérialisable"))
        .arg(replaces.to_string())
        .env_clear()
        // langue du système, si la session n'en indique pas
        .env("LANG", kidwarden_core::i18n::lang().code())
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={bus}"))
        .env("XDG_RUNTIME_DIR", format!("/run/user/{uid}"))
        .uid(uid)
        .gid(gid)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    if let Ok(child) = child {
        let shown = shown.clone();
        tokio::spawn(async move {
            // délai dépassé : le processus est arrêté (kill_on_drop)
            let out = tokio::time::timeout(Duration::from_secs(10), child.wait_with_output()).await;
            if let Ok(Ok(out)) = out {
                if let Ok(id) = String::from_utf8_lossy(&out.stdout).trim().parse() {
                    lock(&shown).insert(uid, id);
                }
            }
        });
    }
}

/// Oublie les notifications des comptes sans session : leurs numéros ne valent
/// plus rien sur le bureau de la session suivante.
pub fn forget_notifications(shown: &Shown, sessions: &BTreeSet<u32>) {
    lock(shown).retain(|uid, _| sessions.contains(uid));
}

fn lock(shown: &Shown) -> std::sync::MutexGuard<'_, BTreeMap<u32, u32>> {
    shown.lock().unwrap_or_else(|e| e.into_inner())
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: BTreeMap<&str, zbus::zvariant::Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait UserManager {
    #[zbus(property)]
    fn environment(&self) -> zbus::Result<Vec<String>>;
}

/// Langue de la session : environnement du gestionnaire systemd du compte, où
/// le bureau importe LANG.
async fn session_lang(bus: &zbus::Connection) -> Option<Lang> {
    let env = UserManagerProxy::new(bus)
        .await
        .ok()?
        .environment()
        .await
        .ok()?;
    Lang::from_vars(|k| {
        env.iter()
            .find_map(|e| e.strip_prefix(k)?.strip_prefix('='))
            .map(str::to_owned)
    })
}

/// `kidwardend --notify RÉSUMÉ TEXTE NUMÉRO`, lancé par `notify` sous l'identité
/// du compte ; TEXTE est un [`Text`] en JSON, NUMÉRO la notification à remplacer
/// (0 : aucune). Rend le numéro de la notification affichée.
pub async fn notify_child(summary: &str, body: &str, replaces: &str) -> Result<u32, Text> {
    let body: Text = serde_json::from_str(body).map_err(|_| t::notify_bad_text())?;
    let bus = zbus::Connection::session()
        .await
        .map_err(|e| t::session_bus(&e.to_string()))?;
    let lang = session_lang(&bus).await.unwrap_or_else(Lang::from_env);
    let n = NotificationsProxy::new(&bus)
        .await
        .map_err(|e| t::notifications(&e.to_string()))?;
    let mut hints = BTreeMap::new();
    // urgence critique : reste affichée
    hints.insert("urgency", zbus::zvariant::Value::U8(2));
    n.notify(
        "KidWarden",
        replaces.parse().unwrap_or(0),
        "dialog-warning",
        summary,
        body.get(lang),
        &[],
        hints,
        -1,
    )
    .await
    .map_err(|e| t::notifications(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sockets() {
        let ip = |a: &str| a.parse::<IpAddr>().unwrap();
        // 192.168.1.10:51000 -> 93.184.215.14:443, établie, uid 1001
        let v4 = "   3: 0A01A8C0:C738 0ED7B85D:01BB 01 00000000:00000000 02:00000A3B 00000000  1001        0 123 2 0 20 4 30 10 -1";
        assert_eq!(socket_line(v4), Some((1001, ip("93.184.215.14"), 443, 1)));
        // vers 127.0.0.10:54
        let lo = "   4: 0100007F:C739 0A00007F:0036 01 00000000:00000000 00:00000000 00000000  1001        0 124 1";
        assert_eq!(socket_line(lo), Some((1001, ip("127.0.0.10"), 54, 1)));
        // IPv6 ::1 port 443
        let v6lo = "   0: 00000000000000000000000001000000:D431 00000000000000000000000001000000:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 9 1";
        assert_eq!(socket_line(v6lo), Some((1000, ip("::1"), 443, 1)));
        // 2a00:1450:4007:80e::200e port 443 (Google)
        let v6 = "   1: 00000000000000000000000000000000:D432 5014002A0E080740000000000E200000:01BB 01 00000000:00000000 00:00000000 00000000  1001        0 9 1";
        assert_eq!(
            socket_line(v6),
            Some((1001, ip("2a00:1450:4007:80e::200e"), 443, 1))
        );
        // ::ffff:192.168.1.20
        let mapped = "   1: 00000000000000000000000000000000:D432 0000000000000000FFFF00001401A8C0:01BB 01 00000000:00000000 00:00000000 00000000  1001        0 9 1";
        assert_eq!(
            socket_line(mapped),
            Some((1001, ip("192.168.1.20"), 443, 1))
        );
        assert_eq!(socket_line("  sl  local_address rem_address   st"), None);
    }

    #[test]
    fn navigation() {
        let d = std::env::temp_dir().join(format!("kidwarden-net-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let head = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
        std::fs::write(
            d.join("tcp"),
            format!("{head}   3: 0A01A8C0:C738 0ED7B85D:01BB 01 00000000:00000000 02:00000A3B 00000000  1001        0 1\n   5: 0A01A8C0:C739 0ED7B85D:01BB 06 00000000:00000000 02:00000A3B 00000000  1002        0 1\n"),
        )
        .unwrap();
        std::fs::write(
            d.join("udp"),
            format!("{head}   7: 0A01A8C0:C740 0ED7B85D:01BB 01 00000000:00000000 00:00000000 00000000  1003        0 1\n"),
        )
        .unwrap();
        // 1002 : TIME_WAIT, ne compte pas ; 1003 : QUIC
        assert_eq!(browsing(&d, &Nets::default()), BTreeSet::from([1001, 1003]));
        let site = Nets::parse(&["93.184.215.0/24".into()]);
        assert!(browsing(&d, &site).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn administrateurs() {
        let group = "root:x:0:\nwheel:x:10:parent\nsudo:x:27:\nusers:x:100:enfant\n";
        let passwd = "admin2:x:1005:10::/home/admin2:/bin/bash\nenfant:x:1001:1001::/home/enfant:/bin/bash\n";
        assert_eq!(
            administrators(group, passwd),
            BTreeSet::from(["admin2".to_owned(), "parent".to_owned()])
        );
    }

    #[test]
    fn notifications_oubliees() {
        let shown = Shown::default();
        lock(&shown).extend([(1001, 7), (1002, 9)]);
        forget_notifications(&shown, &BTreeSet::from([1002]));
        assert_eq!(*lock(&shown), BTreeMap::from([(1002, 9)]));
    }

    #[test]
    fn heure_locale() {
        let l = local_now();
        assert_eq!(l.date.len(), 10);
        assert!(l.weekday < 7 && l.minute < 1440);
    }
}
