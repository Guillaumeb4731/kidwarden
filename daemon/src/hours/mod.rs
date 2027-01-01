//! Horaires et temps maximum.
//!
//! Remplace `updatetimelogin`, `readTimeFILECONF`, pam_time, les minuteurs
//! CTparentalskill et CTparentalnotify du script CTparental. Chaque minute, pour
//! chaque compte qui a des horaires :
//! - le temps de session (sessions logind) et de navigation (connexions vers les
//!   ports 80 et 443) est décompté ;
//! - hors de ses plages, ou son temps du jour épuisé, le compte est verrouillé
//!   et ses sessions fermées ; il est déverrouillé quand il retrouve le droit ;
//! - son temps de navigation épuisé, le pare-feu lui coupe le réseau ;
//! - il est prévenu 10, 5, 2 et 1 minutes avant.
//!
//! Les compteurs repartent de zéro à minuit (heure locale).

mod system;

pub use system::notify_child;

use crate::firewall::Nets;
use crate::server::Shared;
use crate::texts as t;
use kidwarden_core::config::Config;
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::{HoursStatus, UserTime};
use kidwarden_core::schedule::{DAY_MINUTES, DayLimits, Time};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

pub const DEFAULT_FILE: &str = "/var/lib/kidwarden/hours.json";
/// Avertissements, en minutes restantes.
const WARN_AT: [u16; 4] = [10, 5, 2, 1];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    pub minutes: u16,
    pub web: u16,
}

/// Gardé entre deux démarrages (hours.json).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// Jour des compteurs (AAAA-MM-JJ).
    date: String,
    /// Dernière minute décomptée : une vérification en plus dans la même minute
    /// (configuration enregistrée, redémarrage) ne compte pas deux fois.
    last_minute: Option<u16>,
    used: BTreeMap<String, Used>,
    /// Comptes verrouillés par le démon : les seuls qu'il déverrouille.
    locked: BTreeSet<String>,
    /// Date d'expiration d'origine des comptes verrouillés. Écrite avant le verrouillage :
    /// un arrêt brutal entre les deux ne doit pas laisser un compte expiré pour toujours.
    #[serde(default)]
    expires: BTreeMap<String, String>,
}

impl Saved {
    fn read(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default()
    }

    fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(self).expect("sérialisable");
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, path))
    }

    /// Verrouillé, et expiré s'il le faut ; faux après une mise à jour depuis une version
    /// qui ne verrouillait que le mot de passe.
    fn fully_locked(&self, name: &str, expire: bool) -> bool {
        self.locked.contains(name) && (!expire || self.expires.contains_key(name))
    }

    /// Comptes à déverrouiller un jour, même si leur verrouillage a été interrompu.
    fn held(&self) -> BTreeSet<String> {
        let started = self.expires.keys().cloned();
        self.locked.iter().cloned().chain(started).collect()
    }

    fn unlock_args(&self, name: &str) -> Vec<String> {
        system::unlock_args(name, self.expires.get(name).map(String::as_str))
    }

    fn released(&mut self, name: &str) {
        self.locked.remove(name);
        self.expires.remove(name);
    }

    /// Comptes verrouillés qui ont retrouvé le droit, ou n'ont plus d'horaires.
    fn due_unlocks(&self, accounts: &[Account], date: &str, now: Time) -> Vec<String> {
        let mut names = self.held();
        names.retain(|n| match accounts.iter().find(|a| a.name == *n) {
            Some(a) => {
                let used = self.used.get(n).filter(|_| self.date == date);
                decide(&a.day, used.copied().unwrap_or_default(), now).allowed
            }
            None => true,
        });
        names.into_iter().collect()
    }
}

/// `kidwardend --unlock-due`, avant l'écran de connexion : un compte verrouillé la veille
/// au soir et permis ce matin doit pouvoir ouvrir sa session automatique. Un compte mis
/// depuis en connexion automatique ne doit plus être expiré (system::never_expire).
pub fn unlock_due() -> Result<(), Text> {
    let mut saved = Saved::read(Path::new(DEFAULT_FILE));
    if saved.held().is_empty() {
        return Ok(());
    }
    let config = kidwarden_core::DEFAULT_CONFIG;
    let store = crate::store::Store::open(config.into()).map_err(|e| Text::ctx(config, e))?;
    let accounts = Hours::accounts(store.config())?;
    let local = system::local_now();
    let names = saved.due_unlocks(&accounts, &local.date, local.time());
    let result = unlock(&mut saved, names);
    for name in system::never_expire() {
        if let Some(date) = saved.expires.get(&name) {
            let args = system::unexpire_args(&name, date);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            crate::setup::run("usermod", &args)?;
            saved.expires.remove(&name);
            saved
                .write(Path::new(DEFAULT_FILE))
                .map_err(|e| Text::ctx(DEFAULT_FILE, e))?;
        }
    }
    result
}

/// À la désinstallation : aucun compte ne doit rester verrouillé.
pub fn unlock_all() -> Result<(), Text> {
    let mut saved = Saved::read(Path::new(DEFAULT_FILE));
    let names = saved.held().into_iter().collect();
    unlock(&mut saved, names)
}

/// Hors du bac à sable du démon : usermod est lancé directement.
fn unlock(saved: &mut Saved, names: Vec<String>) -> Result<(), Text> {
    let mut errors = Vec::new();
    for name in names {
        let args = saved.unlock_args(&name);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match crate::setup::run("usermod", &args) {
            Ok(()) => {
                println!("{}", t::account_unlocked(&name));
                saved.released(&name);
                if let Err(e) = saved.write(Path::new(DEFAULT_FILE)) {
                    errors.push(Text::ctx(DEFAULT_FILE, e));
                }
            }
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Text::join(&errors, "\n"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    /// Le compte peut être utilisé maintenant.
    pub allowed: bool,
    /// Minutes avant la fermeture (fin de plage ou temps du jour), si limité.
    pub remaining: Option<u16>,
    /// Minutes de navigation restantes, si limité.
    pub web_left: Option<u16>,
}

pub fn decide(day: &DayLimits, used: Used, t: Time) -> Decision {
    let range = day.hours.iter().find(|r| r.contains(t));
    let in_range = day.hours.is_empty() || range.is_some();
    let time_left = day.minutes.map(|m| m.saturating_sub(used.minutes));
    let allowed = in_range && time_left != Some(0);
    let remaining = if allowed {
        match (time_left, range.map(|r| r.minutes_left(t))) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    } else {
        Some(0)
    };
    Decision {
        allowed,
        remaining,
        web_left: day.web_minutes.map(|w| w.saturating_sub(used.web)),
    }
}

/// Un compte qui a des horaires, tel que le système le connaît.
struct Account {
    name: String,
    uid: u32,
    gid: u32,
    /// Dans /etc/passwd : son mot de passe peut être verrouillé. Sinon (annuaire), ses
    /// sessions sont seulement fermées, à chaque minute.
    local: bool,
    day: DayLimits,
}

enum Action {
    /// Verrouille, et fait expirer le compte si c'est vrai.
    Lock(String, bool),
    Unexpire(String),
    Unlock(String),
    Terminate(String, u32),
    Notify(u32, u32, Text),
}

pub struct Hours {
    path: PathBuf,
    managed: bool,
    kick: Notify,
    shown: system::Shown,
    inner: Mutex<State>,
}

#[derive(Default)]
struct State {
    saved: Saved,
    status: HoursStatus,
    /// Dernier avertissement donné, par compte et par sorte.
    warned: BTreeMap<(String, &'static str), u16>,
    web_blocked: Vec<u32>,
}

impl Hours {
    pub fn open(path: PathBuf, managed: bool) -> Arc<Self> {
        let saved = if managed {
            Saved::read(&path)
        } else {
            Saved::default()
        };
        Arc::new(Self {
            path,
            managed,
            kick: Notify::new(),
            shown: system::Shown::default(),
            inner: Mutex::new(State {
                saved,
                ..State::default()
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> HoursStatus {
        self.lock().status.clone()
    }

    /// Comptes dont la navigation est coupée, pour le pare-feu.
    pub fn web_blocked(&self) -> Vec<u32> {
        self.lock().web_blocked.clone()
    }

    /// Au démarrage, avant le premier passage : comptes dont le temps de navigation du
    /// jour est déjà épuisé, pour que le premier pare-feu les coupe.
    pub fn restore(&self, config: &Config) {
        if !self.managed {
            return;
        }
        let Ok(accounts) = Self::accounts(config) else {
            return; // signalé par le premier passage
        };
        let today = system::local_now().date;
        let mut st = self.lock();
        if st.saved.date != today {
            return;
        }
        st.web_blocked = accounts
            .iter()
            .filter(|a| {
                let web = st.saved.used.get(&a.name).map_or(0, |u| u.web);
                a.day.web_minutes.is_some_and(|max| web >= max)
            })
            .map(|a| a.uid)
            .collect();
    }

    /// Vérification tout de suite (configuration enregistrée).
    pub fn kick(&self) {
        self.kick.notify_one();
    }

    pub async fn run(self: Arc<Self>, shared: Arc<Shared>) {
        if !self.managed {
            return;
        }
        // une session ouverte hors horaires est refermée sans attendre la minute suivante
        let opened = Arc::new(Notify::new());
        let signal = opened.clone();
        tokio::spawn(async move {
            if let Err(e) = system::watch_sessions(|| signal.notify_one()).await {
                eprintln!("{}", e.context(t::hours()));
            }
        });
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            self.tick(&shared).await;
            tokio::select! {
                _ = self.kick.notified() => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                _ = opened.notified() => {
                    // le temps que la session et l'écran de connexion se posent
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                _ = tokio::time::sleep(system::until_next_minute()) => {}
            }
        }
    }

    fn accounts(config: &Config) -> Result<Vec<Account>, Text> {
        if !config.time_limits.enabled {
            return Ok(Vec::new());
        }
        let accounts = crate::accounts::read(config)?;
        let now = system::local_now();
        Ok(accounts
            .users
            .iter()
            // un administrateur n'est jamais limité : il ne doit pas pouvoir s'enfermer dehors
            .filter(|u| !u.admin)
            .filter_map(|u| {
                let c = config.users.get(&u.name).filter(|c| c.time_limits)?;
                let (gid, local) = accounts.primary_gid(&u.name)?;
                Some(Account {
                    gid,
                    local,
                    day: c.schedule.day(now.weekday).clone(),
                    uid: u.uid,
                    name: u.name.clone(),
                })
            })
            .collect())
    }

    async fn tick(&self, shared: &Shared) {
        let config = {
            let mut store = shared.store.lock().await;
            store.refresh();
            store.config().clone()
        };
        let accounts = match Self::accounts(&config) {
            Ok(a) => a,
            Err(e) => return self.fail(e),
        };
        let sessions = if accounts.is_empty() {
            BTreeSet::new()
        } else {
            match system::logged_in().await {
                Ok(s) => s,
                Err(e) => return self.fail(e),
            }
        };
        system::forget_notifications(&self.shown, &sessions);
        let browsing = system::browsing(
            Path::new("/proc/net"),
            &Nets::parse(&config.time_limits.uncounted_addresses),
        );
        let local = system::local_now();
        let now = local.time();

        let never_expire = system::never_expire();
        let mut actions = Vec::new();
        let web_changed;
        {
            let mut st = self.lock();
            let st = &mut *st;
            if st.saved.date != local.date {
                st.saved.date = local.date.clone();
                st.saved.used.clear();
                st.saved.last_minute = None;
                st.warned.clear();
            }
            let count = st.saved.last_minute != Some(local.minute);
            st.saved.last_minute = Some(local.minute);
            let mut users = Vec::new();
            let mut web_blocked = Vec::new();
            for a in &accounts {
                let session = sessions.contains(&a.uid);
                let used = st.saved.used.entry(a.name.clone()).or_default();
                if count && session {
                    used.minutes = (used.minutes + 1).min(DAY_MINUTES);
                    // une fois la navigation coupée, ses connexions restent ouvertes
                    // côté noyau : elles ne comptent plus
                    let web_left = a.day.web_minutes.is_none_or(|w| used.web < w);
                    if web_left && browsing.contains(&a.uid) {
                        used.web = (used.web + 1).min(DAY_MINUTES);
                    }
                }
                let used = *used;
                let d = decide(&a.day, used, now);
                let web_out = d.web_left == Some(0);
                if d.allowed {
                    if st.saved.held().contains(&a.name) {
                        actions.push(Action::Unlock(a.name.clone()));
                    }
                } else {
                    let expire = !never_expire.contains(&a.name);
                    if a.local && !st.saved.fully_locked(&a.name, expire) {
                        actions.push(Action::Lock(a.name.clone(), expire));
                    }
                    if !expire && st.saved.expires.contains_key(&a.name) {
                        actions.push(Action::Unexpire(a.name.clone()));
                    }
                    if session {
                        actions.push(Action::Terminate(a.name.clone(), a.uid));
                    }
                }
                if web_out {
                    web_blocked.push(a.uid);
                }
                if session {
                    let mut texts = Vec::new();
                    let mut warn = |kind: &'static str, value: u16, text: Text| {
                        let key = (a.name.clone(), kind);
                        if st.warned.get(&key) != Some(&value) {
                            st.warned.insert(key, value);
                            texts.push(text);
                        }
                    };
                    if let Some(r) = d.remaining.filter(|r| d.allowed && WARN_AT.contains(r)) {
                        warn("session", r, t::session_closing(r));
                    }
                    match d.web_left {
                        Some(0) => warn("web", 0, t::web_time_over()),
                        Some(w) if WARN_AT.contains(&w) && w != 2 => {
                            warn("web", w, t::web_time_left(w))
                        }
                        _ => {}
                    }
                    // un seul message par minute : chacun remplace le précédent
                    if !texts.is_empty() {
                        actions.push(Action::Notify(a.uid, a.gid, Text::join(&texts, "\n")));
                    }
                }
                users.push(UserTime {
                    name: a.name.clone(),
                    uid: a.uid,
                    session,
                    allowed: d.allowed,
                    minutes: used.minutes,
                    max_minutes: a.day.minutes,
                    web_minutes: used.web,
                    max_web_minutes: a.day.web_minutes,
                    remaining: d.remaining,
                    locked: false,
                    web_blocked: web_out,
                });
            }
            // comptes verrouillés qui n'ont plus d'horaires (retirés, désactivés, ou
            // compte devenu administrateur)
            for name in st.saved.held() {
                if !accounts.iter().any(|a| a.name == name) {
                    actions.push(Action::Unlock(name));
                }
            }
            web_changed = st.web_blocked != web_blocked;
            st.web_blocked = web_blocked;
            st.status.enabled = config.time_limits.enabled;
            st.status.users = users;
            st.status.last_error = None;
        }

        for action in actions {
            match action {
                Action::Lock(name, expire) => match self.lock_account(&name, expire).await {
                    Ok(()) => {
                        eprintln!("{}", t::hours_locked(&name));
                        self.lock().saved.locked.insert(name);
                    }
                    Err(e) => self.fail(e),
                },
                Action::Unexpire(name) => {
                    let date = self.lock().saved.expires.get(&name).cloned();
                    let args = system::unexpire_args(&name, &date.unwrap_or_default());
                    match system::run_usermod(&args).await {
                        Ok(()) => drop(self.lock().saved.expires.remove(&name)),
                        Err(e) => self.fail(e),
                    }
                }
                Action::Unlock(name) => {
                    let args = self.lock().saved.unlock_args(&name);
                    match system::run_usermod(&args).await {
                        Ok(()) => {
                            eprintln!("{}", t::hours_unlocked(&name));
                            self.lock().saved.released(&name);
                        }
                        Err(e) => self.fail(e),
                    }
                }
                Action::Terminate(name, uid) => match system::terminate(uid).await {
                    Ok(()) => eprintln!("{}", t::hours_session_closed(&name)),
                    Err(e) => self.fail(e),
                },
                Action::Notify(uid, gid, text) => {
                    system::notify(uid, gid, "KidWarden", &text, &self.shown)
                }
            }
        }
        {
            let mut st = self.lock();
            let st = &mut *st;
            for u in &mut st.status.users {
                u.locked = st.saved.locked.contains(&u.name);
            }
        }
        self.save();
        if web_changed {
            // le pare-feu prend la nouvelle liste des comptes sans navigation
            shared.dns.kick();
        }
    }

    async fn lock_account(&self, name: &str, expire: bool) -> Result<(), Text> {
        if expire {
            let original = system::current_expiry(name)?;
            // déjà notée : verrouillage interrompu, la date lue serait la nôtre
            let mut st = self.lock();
            st.saved.expires.entry(name.to_owned()).or_insert(original);
            st.saved
                .write(&self.path)
                .map_err(|e| Text::ctx(self.path.display(), e))?;
        }
        system::run_usermod(&system::lock_args(name, expire)).await
    }

    fn fail(&self, e: Text) {
        eprintln!("{}", e.context(t::hours()));
        self.lock().status.last_error = Some(e);
    }

    fn save(&self) {
        if let Err(e) = self.lock().saved.write(&self.path) {
            eprintln!("{}", Text::ctx(self.path.display(), e).context(t::hours()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::schedule::Range;

    fn t(s: &str) -> Time {
        Time::parse(s).unwrap()
    }

    #[test]
    fn decisions() {
        let day = DayLimits {
            minutes: Some(120),
            web_minutes: Some(30),
            hours: vec![
                Range::parse("08:00-12:00").unwrap(),
                Range::parse("14:00-20:00").unwrap(),
            ],
        };
        let none = Used::default();
        // dans une plage : fermeture à la fin de la plage ou du temps, le plus tôt
        let d = decide(&day, none, t("11:50"));
        assert!(d.allowed);
        assert_eq!(d.remaining, Some(10));
        assert_eq!(d.web_left, Some(30));
        let d = decide(
            &day,
            Used {
                minutes: 115,
                web: 30,
            },
            t("15:00"),
        );
        assert_eq!(d.remaining, Some(5));
        assert_eq!(d.web_left, Some(0));
        // hors plage, et temps épuisé
        assert!(!decide(&day, none, t("12:00")).allowed);
        assert!(!decide(&day, none, t("07:59")).allowed);
        assert!(
            !decide(
                &day,
                Used {
                    minutes: 120,
                    web: 0
                },
                t("15:00")
            )
            .allowed
        );
        // sans limite ce jour-là
        let free = decide(
            &DayLimits::default(),
            Used {
                minutes: 900,
                web: 900,
            },
            t("03:00"),
        );
        assert_eq!(
            free,
            Decision {
                allowed: true,
                remaining: None,
                web_left: None
            }
        );
        // plages seules : jusqu'à minuit pour 23:59
        let soir = DayLimits {
            hours: vec![Range::parse("20:00-23:59").unwrap()],
            ..DayLimits::default()
        };
        assert_eq!(decide(&soir, none, t("23:55")).remaining, Some(5));
    }

    #[test]
    fn deverrouillages() {
        // fichier d'une version qui ne faisait pas expirer les comptes
        let mut s: Saved = serde_json::from_str(
            r#"{"date":"2027-01-01","last_minute":null,
                "used":{"ado":{"minutes":60,"web":0}},"locked":["enfant","ado","parti"]}"#,
        )
        .unwrap();
        assert!(!s.fully_locked("enfant", true));
        assert!(s.fully_locked("enfant", false));
        // verrouillage interrompu : date notée, compte pas encore dans `locked`
        s.expires.insert("coupure".into(), "21000".into());
        assert_eq!(s.held().len(), 4);

        let account = |name: &str, minutes, hours: &str| Account {
            name: name.into(),
            uid: 1001,
            gid: 1001,
            local: true,
            day: DayLimits {
                minutes,
                web_minutes: None,
                hours: vec![Range::parse(hours).unwrap()],
            },
        };
        let accounts = [
            account("enfant", None, "08:00-20:00"),
            account("ado", Some(60), "08:00-20:00"),
            account("coupure", None, "08:00-20:00"),
        ];
        let due = |date, time| s.due_unlocks(&accounts, date, t(time));
        // « parti » n'a plus d'horaires ; « ado » a épuisé son temps jusqu'à demain
        assert_eq!(due("2027-01-01", "07:59"), ["parti"]);
        assert_eq!(due("2027-01-01", "08:00"), ["coupure", "enfant", "parti"]);
        assert_eq!(due("2027-01-02", "08:00").len(), 4);

        s.released("coupure");
        assert!(!s.held().contains("coupure"));
    }

    #[test]
    fn pluriels() {
        assert_eq!(
            t::session_closing(1).fr,
            "Ta session sera fermée dans 1 minute."
        );
        assert_eq!(
            t::web_time_left(5).en,
            "You have 5 minutes of browsing left."
        );
        assert_eq!(
            t::web_time_left(1).it,
            "Ti restano 1 minuto di navigazione."
        );
    }
}
