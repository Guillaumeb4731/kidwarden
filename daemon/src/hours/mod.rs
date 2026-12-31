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
    day: DayLimits,
}

enum Action {
    Lock(String),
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

/// gid principal de chaque compte (/etc/passwd).
fn gids(passwd: &str) -> BTreeMap<String, u32> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            Some((f.first()?.to_string(), f.get(3)?.parse().ok()?))
        })
        .collect()
}

impl Hours {
    pub fn open(path: PathBuf, managed: bool) -> Arc<Self> {
        let saved = if managed {
            fs::read(&path)
                .ok()
                .and_then(|t| serde_json::from_slice(&t).ok())
                .unwrap_or_default()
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
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            self.tick(&shared).await;
            tokio::select! {
                _ = self.kick.notified() => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                _ = tokio::time::sleep(system::until_next_minute()) => {}
            }
        }
    }

    fn accounts(config: &Config) -> Result<Vec<Account>, Text> {
        if !config.time_limits.enabled {
            return Ok(Vec::new());
        }
        let passwd = fs::read_to_string("/etc/passwd").map_err(|e| Text::ctx("/etc/passwd", e))?;
        let gids = gids(&passwd);
        let local = system::local_now();
        Ok(crate::server::system_users()?
            .into_iter()
            // un administrateur n'est jamais limité : il ne doit pas pouvoir s'enfermer dehors
            .filter(|u| !u.admin)
            .filter_map(|u| {
                let c = config.users.get(&u.name).filter(|c| c.time_limits)?;
                Some(Account {
                    gid: *gids.get(&u.name)?,
                    day: c.schedule.day(local.weekday).clone(),
                    uid: u.uid,
                    name: u.name,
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
        let now = Time::from_hm(local.minute / 60, local.minute % 60).expect("heure valable");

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
                    if st.saved.locked.contains(&a.name) {
                        actions.push(Action::Unlock(a.name.clone()));
                    }
                } else {
                    if !st.saved.locked.contains(&a.name) {
                        actions.push(Action::Lock(a.name.clone()));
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
            for name in &st.saved.locked {
                if !accounts.iter().any(|a| a.name == *name) {
                    actions.push(Action::Unlock(name.clone()));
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
                Action::Lock(name) => match system::set_locked(&name, true).await {
                    Ok(()) => {
                        eprintln!("{}", t::hours_locked(&name));
                        self.lock().saved.locked.insert(name);
                    }
                    Err(e) => self.fail(e),
                },
                Action::Unlock(name) => match system::set_locked(&name, false).await {
                    Ok(()) => {
                        eprintln!("{}", t::hours_unlocked(&name));
                        self.lock().saved.locked.remove(&name);
                    }
                    Err(e) => self.fail(e),
                },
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

    fn fail(&self, e: Text) {
        eprintln!("{}", e.context(t::hours()));
        self.lock().status.last_error = Some(e);
    }

    fn save(&self) {
        let text = serde_json::to_vec_pretty(&self.lock().saved).expect("sérialisable");
        let tmp = self.path.with_extension("json.tmp");
        if let Err(e) = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &self.path)) {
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

    #[test]
    fn groupes_principaux() {
        let g = gids("enfant:x:1001:1001::/home/enfant:/bin/bash\nbad\n");
        assert_eq!(g.get("enfant"), Some(&1001));
        assert_eq!(g.len(), 1);
    }
}
