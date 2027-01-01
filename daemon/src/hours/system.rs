//! Ce que les horaires demandent au système : heure locale, sessions (logind),
//! connexions web, verrouillage des comptes, notifications.

use crate::firewall::Nets;
use crate::texts as t;
use kidwarden_core::i18n::{Lang, Text};
use kidwarden_core::schedule::Time;
use std::collections::{BTreeMap, BTreeSet};
use std::future::poll_fn;
use std::net::IpAddr;
use std::path::Path;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::export::futures_core::Stream;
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

impl Local {
    pub fn time(&self) -> Time {
        Time::from_hm(self.minute / 60, self.minute % 60).expect("heure valable")
    }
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
    #[zbus(signal)]
    fn session_new(&self, id: String, path: OwnedObjectPath) -> zbus::Result<()>;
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

/// Appelle `opened` à chaque session ouverte, de n'importe quel compte. Ne revient qu'en
/// cas d'échec : la vérification de chaque minute reste là.
pub async fn watch_sessions(opened: impl Fn()) -> Result<(), Text> {
    let bus = crate::polkit::bus().await?;
    let m = LoginManagerProxy::new(bus).await.map_err(err)?;
    let mut new = m.receive_session_new().await.map_err(err)?;
    while poll_fn(|cx| Pin::new(&mut new).poll_next(cx))
        .await
        .is_some()
    {
        opened();
    }
    Ok(())
}

/// uid réel d'un processus vivant, d'après /proc/PID/status.
fn running_uid(status: &str) -> Option<u32> {
    let field = |name: &str| status.lines().find_map(|l| l.strip_prefix(name));
    if field("State:")?.trim_start().starts_with(['Z', 'X']) {
        return None;
    }
    field("Uid:")?.split_whitespace().next()?.parse().ok()
}

/// Processus lancés par un compte.
fn processes(uid: u32) -> Vec<i32> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/status"))
                .is_ok_and(|s| running_uid(&s) == Some(uid))
        })
        .collect()
}

/// Ferme toutes les sessions d'un compte et arrête ses processus.
///
/// Ses propres processus d'abord : l'écran de connexion voit la session finir et revient.
/// logind seul (`TerminateUser`) arrête aussi l'auxiliaire root de l'écran de connexion ;
/// SDDM le croit alors planté et laisse un écran noir, sans connexion possible. Il ne
/// passe donc qu'ensuite, pour ce qui reste (console, ssh, conteneurs).
pub async fn terminate(uid: u32) -> Result<(), Text> {
    const STEP: Duration = Duration::from_millis(200);
    /// Étapes laissées aux programmes pour finir, puis avant de passer à logind.
    const ASK: u32 = 25;
    const GIVE_UP: u32 = 40;
    if uid == 0 {
        return Ok(());
    }
    let mut asked = BTreeSet::new();
    for step in 0..GIVE_UP {
        let running = processes(uid);
        if running.is_empty() && !logged_in().await?.contains(&uid) {
            break;
        }
        for pid in running {
            let signal = if step >= ASK {
                libc::SIGKILL
            } else if asked.insert(pid) {
                libc::SIGTERM
            } else {
                continue;
            };
            // SAFETY : appel système sans pointeur ; un processus déjà fini est une erreur
            // sans conséquence.
            unsafe { libc::kill(pid, signal) };
        }
        tokio::time::sleep(STEP).await;
    }
    // l'auxiliaire de l'écran de connexion finit juste après la session
    tokio::time::sleep(Duration::from_secs(1)).await;
    let bus = crate::polkit::bus().await?;
    let m = LoginManagerProxy::new(bus).await.map_err(err)?;
    match m.terminate_user(uid).await {
        // plus rien à fermer
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.login1.NoSuchUser" =>
        {
            Ok(())
        }
        r => r.map_err(err),
    }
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

fn find(name: &str) -> Option<String> {
    ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
        .iter()
        .map(|d| format!("{d}/{name}"))
        .find(|p| Path::new(p).is_file())
}

const SHADOW: &str = "/etc/shadow";
/// Expiration posée par le verrouillage : le 2 janvier 1970 (0 est réservé, shadow(5)).
const EXPIRED: &str = "1";

/// Date d'expiration d'un compte, telle qu'écrite dans /etc/shadow (jours depuis 1970,
/// vide : jamais).
fn expiry(shadow: &str, name: &str) -> String {
    shadow
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .find(|f| f[0] == name)
        .and_then(|f| f.get(7).copied())
        .unwrap_or_default()
        .to_owned()
}

pub fn current_expiry(name: &str) -> Result<String, Text> {
    std::fs::read_to_string(SHADOW)
        .map(|s| expiry(&s, name))
        .map_err(|e| Text::ctx(SHADOW, e))
}

/// Réglages de GDM. Avec un compte expiré en connexion automatique, il reste sur l'écran
/// de démarrage et plus personne ne peut se connecter (Fedora, Ubuntu). LightDM, SDDM et
/// Plasma Login affichent l'écran de connexion (Linux Mint, CachyOS).
const GDM: [&str; 3] = [
    "/etc/gdm/custom.conf",
    "/etc/gdm3/custom.conf",
    "/etc/gdm3/daemon.conf",
];

/// Comptes en connexion automatique dans un de ces fichiers.
fn autologin_names(conf: &str) -> BTreeSet<String> {
    let value = |wanted: &str| {
        conf.lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(key, _)| key.trim() == wanted)
            .map(|(_, v)| v.trim().to_owned())
            .next_back()
    };
    ["AutomaticLogin", "TimedLogin"]
        .into_iter()
        .filter(|key| {
            // réglage coupé dans les paramètres de GNOME : le nom reste
            !value(&format!("{key}Enable"))
                .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "false" | "0"))
        })
        .filter_map(value)
        .collect()
}

/// Comptes que le verrouillage ne doit pas faire expirer.
pub fn never_expire() -> BTreeSet<String> {
    GDM.iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .flat_map(|conf| autologin_names(&conf))
        .collect()
}

/// Verrouille : le mot de passe (`-L`) et le compte lui-même, qu'on fait expirer. Sans
/// cela, une connexion sans mot de passe (groupe nopasswdlogin de Linux Mint, connexion
/// automatique, clé ssh) resterait possible.
pub fn lock_args(name: &str, expire: bool) -> Vec<String> {
    let args: &[&str] = if expire {
        &["-L", "-e", EXPIRED, "--", name]
    } else {
        &["-L", "--", name]
    };
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Rend seulement la date d'expiration d'origine : le mot de passe reste verrouillé.
pub fn unexpire_args(name: &str, original: &str) -> Vec<String> {
    ["-e", original, "--", name].map(str::to_owned).into()
}

/// Déverrouille et rend la date d'expiration d'origine. `None` : compte verrouillé par une
/// version qui ne le faisait pas expirer. Une date changée entre-temps par
/// l'administrateur est gardée.
pub fn unlock_args(name: &str, original: Option<&str>) -> Vec<String> {
    let ours = current_expiry(name).map_or(true, |e| e == EXPIRED);
    let mut args = vec!["-U".to_owned()];
    if let Some(date) = original.filter(|_| ours) {
        args.extend(["-e".to_owned(), date.to_owned()]);
    }
    args.extend(["--".to_owned(), name.to_owned()]);
    args
}

/// Lance usermod. Il écrit /etc/shadow, que le démon ne peut pas modifier
/// (ProtectSystem=strict) : systemd le lance hors du bac à sable, comme service éphémère.
pub async fn run_usermod(args: &[String]) -> Result<(), Text> {
    let run = find("systemd-run").ok_or_else(|| t::command_not_found("systemd-run"))?;
    let usermod = find("usermod").ok_or_else(|| t::command_not_found("usermod"))?;
    let out = tokio::process::Command::new(run)
        .args(["--wait", "--quiet", "--collect", "--service-type=oneshot"])
        .arg(usermod)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| Text::ctx("systemd-run", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Text::ctx(
            format!("usermod {}", args.join(" ")),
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

/// `kidwardend --notify RÉSUMÉ TEXTE NUMÉRO [normal]`, lancé par `notify` sous l'identité
/// du compte ; TEXTE est un [`Text`] en JSON, RÉSUMÉ aussi ou un texte simple, NUMÉRO la notification à remplacer
/// (0 : aucune). `urgent` : reste affichée jusqu'à ce qu'on la ferme. Rend le numéro de la notification affichée.
pub async fn notify_child(
    summary: &str,
    body: &str,
    replaces: &str,
    urgent: bool,
) -> Result<u32, Text> {
    let body: Text = serde_json::from_str(body).map_err(|_| t::notify_bad_text())?;
    let summary: Text = serde_json::from_str(summary).unwrap_or_else(|_| Text::raw(summary));
    let bus = zbus::Connection::session()
        .await
        .map_err(|e| t::session_bus(&e.to_string()))?;
    let lang = session_lang(&bus).await.unwrap_or_else(Lang::from_env);
    let n = NotificationsProxy::new(&bus)
        .await
        .map_err(|e| t::notifications(&e.to_string()))?;
    let mut hints = BTreeMap::new();
    hints.insert(
        "urgency",
        zbus::zvariant::Value::U8(if urgent { 2 } else { 1 }),
    );
    n.notify(
        "KidWarden",
        replaces.parse().unwrap_or(0),
        if urgent {
            "dialog-warning"
        } else {
            "kidwarden-time-left"
        },
        summary.get(lang),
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
    fn connexion_automatique() {
        let names = |s: &str| autologin_names(s).into_iter().collect::<Vec<_>>();
        let gdm = "[daemon]\n# AutomaticLogin=autre\nAutomaticLoginEnable=True\nAutomaticLogin = enfant\n";
        assert_eq!(names(gdm), ["enfant"]);
        assert!(names(&gdm.replace("True", "False")).is_empty());
        assert!(names("[daemon]\n").is_empty());
    }

    #[test]
    fn processus() {
        let status = "Name:\tbash\nState:\tS (sleeping)\nPid:\t7\nUid:\t1001\t0\t0\t0\n";
        assert_eq!(running_uid(status), Some(1001));
        assert_eq!(
            running_uid(&status.replace("S (sleeping)", "Z (zombie)")),
            None
        );
        assert_eq!(running_uid(""), None);
        // SAFETY : sans effet de bord
        let uid = unsafe { libc::getuid() };
        assert!(processes(uid).contains(&(std::process::id() as i32)));
    }

    #[test]
    fn expiration() {
        let shadow = "root:*:20000::::::\nenfant:!:20817:0:99999:7:::\nado:$y$x:1:0:9:7::21000:\n";
        assert_eq!(expiry(shadow, "enfant"), "");
        assert_eq!(expiry(shadow, "ado"), "21000");
        assert_eq!(expiry(shadow, "absent"), "");
        assert_eq!(lock_args("enfant", true), ["-L", "-e", "1", "--", "enfant"]);
        assert_eq!(lock_args("enfant", false), ["-L", "--", "enfant"]);
        assert_eq!(unlock_args("absent", None), ["-U", "--", "absent"]);
    }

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
