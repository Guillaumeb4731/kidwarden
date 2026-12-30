//! Langues de KidWarden : français, anglais, espagnol et italien.
//!
//! Un message est un [`Text`] : ses quatre traductions à la fois. Le démon les
//! envoie toutes et chaque client prend la sienne ; il n'a donc pas à connaître la
//! langue de ses clients. Pour écrire (journal, terminal), `Text` s'affiche dans la
//! langue du processus, choisie par [`set_lang`] ou lue dans l'environnement.
//!
//! Les messages se déclarent avec [`texts!`] : chaque langue est obligatoire et
//! chaque paramètre doit paraître dans chaque traduction, sinon la compilation
//! échoue.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Fr,
    En,
    Es,
    It,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::Fr, Lang::En, Lang::Es, Lang::It];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::It => "it",
        }
    }

    /// Langue d'une étiquette de paramètres régionaux : `fr_FR.UTF-8`, `es`,
    /// `it-IT`… `None` si elle n'est pas traduite.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let lower = tag.trim().to_ascii_lowercase();
        let code = lower.split(['_', '-', '.', '@']).next().unwrap_or("");
        match code {
            "fr" => Some(Lang::Fr),
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            "it" => Some(Lang::It),
            _ => None,
        }
    }

    /// Langue de l'environnement, dans l'ordre de gettext : `LANGUAGE` (liste
    /// séparée par des deux-points, si la locale n'est pas C), puis `LC_ALL`,
    /// `LC_MESSAGES` et `LANG`. Anglais par défaut.
    pub fn from_env() -> Lang {
        Self::from_vars(|k| std::env::var(k).ok()).unwrap_or(Lang::En)
    }

    /// Comme [`Lang::from_env`], avec un autre environnement (celui d'une
    /// session). `None` si aucune variable ne désigne une langue traduite.
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Option<Lang> {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(&get)
            .find(|v| !v.is_empty());
        let c_locale = matches!(locale.as_deref(), None | Some("C" | "POSIX"))
            || locale.as_deref().is_some_and(|l| l.starts_with("C."));
        if !c_locale {
            if let Some(l) = get("LANGUAGE").and_then(|v| v.split(':').find_map(Lang::from_tag)) {
                return Some(l);
            }
        }
        locale.as_deref().and_then(Lang::from_tag)
    }
}

static LANG: OnceLock<Lang> = OnceLock::new();

/// Fixe la langue du processus. Sans effet si elle est déjà choisie.
pub fn set_lang(lang: Lang) {
    let _ = LANG.set(lang);
}

/// Langue du processus : celle de [`set_lang`], sinon celle de l'environnement.
pub fn lang() -> Lang {
    *LANG.get_or_init(Lang::from_env)
}

/// Le pluriel s'emploie-t-il pour `n` ? En français dès 2, ailleurs sauf pour 1.
pub fn plural(lang: Lang, n: u64) -> bool {
    match lang {
        Lang::Fr => n > 1,
        _ => n != 1,
    }
}

/// Deux-points entre un contexte et un message : espacé en français.
pub fn colon(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => " : ",
        _ => ": ",
    }
}

/// Un message dans les quatre langues.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Text {
    pub fr: String,
    pub en: String,
    pub es: String,
    pub it: String,
}

impl Text {
    /// Construit chaque traduction.
    pub fn new(f: impl Fn(Lang) -> String) -> Self {
        Self {
            fr: f(Lang::Fr),
            en: f(Lang::En),
            es: f(Lang::Es),
            it: f(Lang::It),
        }
    }

    /// Même texte dans toutes les langues (message d'un autre programme, nom).
    pub fn raw(s: impl Into<String>) -> Self {
        let s = s.into();
        Self {
            fr: s.clone(),
            en: s.clone(),
            es: s.clone(),
            it: s,
        }
    }

    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr => &self.fr,
            Lang::En => &self.en,
            Lang::Es => &self.es,
            Lang::It => &self.it,
        }
    }

    /// Transforme chaque traduction (ajout d'un préfixe, assemblage).
    pub fn map(&self, f: impl Fn(Lang, &str) -> String) -> Self {
        Self::new(|l| f(l, self.get(l)))
    }

    /// « contexte : détail » (chemin, nom de programme, erreur du système : rien à
    /// traduire), avec la ponctuation de chaque langue.
    pub fn ctx(context: impl fmt::Display, detail: impl fmt::Display) -> Self {
        Self::new(|l| format!("{context}{}{detail}", colon(l)))
    }

    /// « ce message : détail ».
    pub fn colon(&self, detail: impl fmt::Display) -> Self {
        self.map(|l, s| format!("{s}{}{detail}", colon(l)))
    }

    /// « contexte : ce message ».
    pub fn context(&self, context: impl fmt::Display) -> Self {
        self.map(|l, s| format!("{context}{}{s}", colon(l)))
    }

    /// « ce message : autre message ».
    pub fn colon_text(&self, other: &Text) -> Self {
        Self::new(|l| format!("{}{}{}", self.get(l), colon(l), other.get(l)))
    }

    /// Assemble des messages, langue par langue.
    pub fn join(parts: &[Text], sep: &str) -> Self {
        Self::new(|l| parts.iter().map(|p| p.get(l)).collect::<Vec<_>>().join(sep))
    }
}

/// Dans la langue du processus.
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get(lang()))
    }
}

/// Paramètre d'un message : un [`Text`] donne sa traduction, le reste (nombres,
/// noms, chemins) s'écrit tel quel.
pub trait Piece {
    fn piece(&self, lang: Lang, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

impl Piece for Text {
    fn piece(&self, lang: Lang, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get(lang))
    }
}

impl<T: Piece + ?Sized> Piece for &T {
    fn piece(&self, lang: Lang, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).piece(lang, f)
    }
}

macro_rules! plain_piece {
    ($($t:ty),*) => {$(
        impl Piece for $t {
            fn piece(&self, _: Lang, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}
plain_piece!(str, String, char, u8, u16, u32, u64, usize, i32, i64);

/// Un paramètre écrit dans une langue (pour [`texts!`]).
pub struct In<'a, T: ?Sized>(pub &'a T, pub Lang);

impl<T: Piece + ?Sized> fmt::Display for In<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.piece(self.1, f)
    }
}

/// Déclare des messages : une fonction par message, qui rend un [`Text`].
///
/// ```
/// kidwarden_core::texts! {
///     /// Catégorie absente du catalogue.
///     pub fn unknown_category(name: &str) {
///         fr: "catégorie inconnue « {name} »",
///         en: "unknown category “{name}”",
///         es: "categoría desconocida «{name}»",
///         it: "categoria sconosciuta «{name}»",
///     }
/// }
/// assert_eq!(unknown_category("x").en, "unknown category “x”");
/// ```
#[macro_export]
macro_rules! texts {
    ($(
        $(#[$meta:meta])*
        $vis:vis fn $name:ident($($arg:ident : $ty:ty),* $(,)?) {
            fr: $fr:literal,
            en: $en:literal,
            es: $es:literal,
            it: $it:literal $(,)?
        }
    )*) => {$(
        $(#[$meta])*
        #[allow(clippy::useless_format)]
        $vis fn $name($($arg: $ty),*) -> $crate::i18n::Text {
            $crate::i18n::Text {
                fr: format!($fr $(, $arg = $crate::i18n::In(&$arg, $crate::i18n::Lang::Fr))*),
                en: format!($en $(, $arg = $crate::i18n::In(&$arg, $crate::i18n::Lang::En))*),
                es: format!($es $(, $arg = $crate::i18n::In(&$arg, $crate::i18n::Lang::Es))*),
                it: format!($it $(, $arg = $crate::i18n::In(&$arg, $crate::i18n::Lang::It))*),
            }
        }
    )*};
}

#[cfg(test)]
mod tests {
    use super::*;

    texts! {
        fn compose(t: &Text) {
            fr: "<{t}>",
            en: "<{t}>",
            es: "<{t}>",
            it: "<{t}>",
        }
        fn essai(n: u32, nom: &str) {
            fr: "{nom} : {n}",
            en: "{nom}: {n}",
            es: "{nom}: {n}",
            it: "{nom}: {n}",
        }
        fn sans_parametre() {
            fr: "oui",
            en: "yes",
            es: "sí",
            it: "sì",
        }
    }

    #[test]
    fn messages() {
        let t = essai(3, "a");
        assert_eq!(t.fr, "a : 3");
        assert_eq!(t.get(Lang::It), "a: 3");
        assert_eq!(sans_parametre().es, "sí");
        assert_eq!(compose(&sans_parametre()).it, "<sì>");
        let j = Text::join(&[sans_parametre(), Text::raw("x")], ", ");
        assert_eq!(j.en, "yes, x");
        assert_eq!(t.map(|_, s| format!("[{s}]")).fr, "[a : 3]");
    }

    #[test]
    fn langue_de_l_environnement() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(Lang::from_vars(env(&[])), None);
        assert_eq!(
            Lang::from_vars(env(&[("LANG", "fr_FR.UTF-8")])),
            Some(Lang::Fr)
        );
        assert_eq!(
            Lang::from_vars(env(&[("LANG", "fr_FR.UTF-8"), ("LC_ALL", "it_IT.UTF-8")])),
            Some(Lang::It)
        );
        assert_eq!(
            Lang::from_vars(env(&[("LANG", "de_DE.UTF-8"), ("LANGUAGE", "de:es")])),
            Some(Lang::Es)
        );
        // LANGUAGE est ignorée avec la locale C
        assert_eq!(
            Lang::from_vars(env(&[("LANG", "C"), ("LANGUAGE", "fr")])),
            None
        );
        assert_eq!(Lang::from_vars(env(&[("LANG", "pt_BR.UTF-8")])), None);
        assert_eq!(Lang::from_tag("es-ES"), Some(Lang::Es));
    }

    #[test]
    fn pluriel() {
        assert!(!plural(Lang::Fr, 0));
        assert!(plural(Lang::En, 0));
        assert!(!plural(Lang::It, 1));
        assert!(plural(Lang::Es, 2));
    }
}
