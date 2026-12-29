//! Horaires d'accès : plages « HH:MM-HH:MM » et limites de temps par jour.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;

/// Nombre maximum de plages horaires par jour.
pub const MAX_RANGES: usize = 4;
/// Minutes dans une journée.
pub const DAY_MINUTES: u16 = 1440;

/// Heure de la journée, en minutes depuis minuit (0 à 1439).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(u16);

impl Time {
    pub const fn from_hm(h: u16, m: u16) -> Option<Self> {
        if h < 24 && m < 60 {
            Some(Self(h * 60 + m))
        } else {
            None
        }
    }

    /// Lit « HH:MM » (deux chiffres de chaque côté).
    pub fn parse(s: &str) -> Option<Self> {
        let (h, m) = s.split_once(':')?;
        if h.len() != 2 || m.len() != 2 || !(h.bytes().chain(m.bytes())).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Self::from_hm(h.parse().ok()?, m.parse().ok()?)
    }

    pub const fn minutes(self) -> u16 {
        self.0
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// Plage horaire autorisée : « 08:00-12:00 », de 8 h à midi. La fin est exclue
/// (la session est fermée à 12:00), sauf « 23:59 », qui va jusqu'à minuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Range {
    pub start: Time,
    pub end: Time,
}

impl Range {
    /// Lit « HH:MM-HH:MM » ; le début doit précéder la fin.
    pub fn parse(s: &str) -> Option<Self> {
        let (a, b) = s.trim().split_once('-')?;
        let r = Self {
            start: Time::parse(a.trim())?,
            end: Time::parse(b.trim())?,
        };
        (r.start < r.end).then_some(r)
    }

    pub fn contains(&self, t: Time) -> bool {
        self.start <= t && (t < self.end || self.end.minutes() == DAY_MINUTES - 1)
    }

    /// Minutes de `t` jusqu'à la fin de la plage (`t` dedans).
    pub fn minutes_left(&self, t: Time) -> u16 {
        let end = if self.end.minutes() == DAY_MINUTES - 1 {
            DAY_MINUTES
        } else {
            self.end.minutes()
        };
        end.saturating_sub(t.minutes())
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.start, self.end)
    }
}

impl Serialize for Range {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Range {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Range::parse(&s).ok_or_else(|| {
            de::Error::custom(format!(
                "plage horaire « {s} » invalide : attendu HH:MM-HH:MM, le début avant la fin"
            ))
        })
    }
}

/// Limites d'une journée. Tout est facultatif : rien = aucune limite ce jour-là.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DayLimits {
    /// Temps maximum de session sur la journée, en minutes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u16>,
    /// Temps maximum de navigation web sur la journée, en minutes (au plus `minutes`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_minutes: Option<u16>,
    /// Plages autorisées ; vide = toute la journée.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hours: Vec<Range>,
}

impl DayLimits {
    pub fn is_unlimited(&self) -> bool {
        self.minutes.is_none() && self.web_minutes.is_none() && self.hours.is_empty()
    }

    /// La connexion est permise à cette heure (sans compter le temps déjà utilisé).
    pub fn allows(&self, t: Time) -> bool {
        self.hours.is_empty() || self.hours.iter().any(|r| r.contains(t))
    }

    /// Problèmes de la journée, en français.
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (name, v) in [("minutes", self.minutes), ("web_minutes", self.web_minutes)] {
            if let Some(v) = v {
                if v == 0 || v > DAY_MINUTES {
                    out.push(format!("{name} : {v} hors de 1 à {DAY_MINUTES}"));
                }
            }
        }
        if let (Some(pc), Some(web)) = (self.minutes, self.web_minutes) {
            if web > pc {
                out.push(format!(
                    "le temps web ({web} min) dépasse le temps de session ({pc} min)"
                ));
            }
        }
        if self.hours.len() > MAX_RANGES {
            out.push(format!("au plus {MAX_RANGES} plages horaires par jour"));
        }
        for w in self.hours.windows(2) {
            if w[1].start <= w[0].end {
                out.push(format!(
                    "les plages {} et {} se chevauchent ou ne sont pas dans l'ordre",
                    w[0], w[1]
                ));
            }
        }
        out
    }
}

/// Les sept jours, du lundi au dimanche.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Week {
    pub monday: DayLimits,
    pub tuesday: DayLimits,
    pub wednesday: DayLimits,
    pub thursday: DayLimits,
    pub friday: DayLimits,
    pub saturday: DayLimits,
    pub sunday: DayLimits,
}

/// Noms des jours dans le fichier de configuration, du lundi au dimanche.
pub const DAY_KEYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

impl Week {
    /// Jours du lundi (0) au dimanche (6).
    pub fn days(&self) -> [&DayLimits; 7] {
        [
            &self.monday,
            &self.tuesday,
            &self.wednesday,
            &self.thursday,
            &self.friday,
            &self.saturday,
            &self.sunday,
        ]
    }

    pub fn day(&self, index: usize) -> &DayLimits {
        self.days()[index % 7]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heures() {
        assert_eq!(Time::parse("08:30").unwrap().minutes(), 510);
        assert_eq!(Time::parse("23:59").unwrap().to_string(), "23:59");
        for bad in ["8:30", "24:00", "12:60", "1a:00", "", "12h00", "+1:00"] {
            assert!(Time::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn plages() {
        let r = Range::parse("08:00-12:00").unwrap();
        assert!(r.contains(Time::parse("08:00").unwrap()));
        assert!(r.contains(Time::parse("11:59").unwrap()));
        assert!(!r.contains(Time::parse("12:00").unwrap()));
        assert_eq!(r.minutes_left(Time::parse("11:50").unwrap()), 10);
        let soir = Range::parse("20:00-23:59").unwrap();
        assert!(soir.contains(Time::parse("23:59").unwrap()));
        assert_eq!(soir.minutes_left(Time::parse("23:59").unwrap()), 1);
        assert!(Range::parse("12:00-08:00").is_none());
        assert!(Range::parse("12:00-12:00").is_none());
        assert_eq!(r.to_string(), "08:00-12:00");
    }

    #[test]
    fn verification_d_une_journee() {
        let ok = DayLimits {
            minutes: Some(120),
            web_minutes: Some(60),
            hours: vec![
                Range::parse("08:00-12:00").unwrap(),
                Range::parse("14:00-20:00").unwrap(),
            ],
        };
        assert!(ok.check().is_empty());
        assert!(ok.allows(Time::parse("09:00").unwrap()));
        assert!(!ok.allows(Time::parse("13:00").unwrap()));

        let bad = DayLimits {
            minutes: Some(0),
            web_minutes: Some(1500),
            hours: vec![
                Range::parse("14:00-20:00").unwrap(),
                Range::parse("08:00-15:00").unwrap(),
            ],
        };
        assert_eq!(bad.check().len(), 4);
    }
}
