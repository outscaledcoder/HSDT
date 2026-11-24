//! The tracker window in the player's language. Each English phrase is looked up in
//! the chosen language's table (assets/i18n/<locale>.json, built in); anything a
//! table lacks stays English. The window follows the card language unless another
//! is picked in Settings.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// The languages the window comes in, besides English, as Hearthstone names them.
const TABLES: &[(&str, &str)] = &[
    ("deDE", include_str!("../../assets/i18n/deDE.json")),
    ("esES", include_str!("../../assets/i18n/esES.json")),
    ("esMX", include_str!("../../assets/i18n/esMX.json")),
    ("frFR", include_str!("../../assets/i18n/frFR.json")),
    ("itIT", include_str!("../../assets/i18n/itIT.json")),
    ("jaJP", include_str!("../../assets/i18n/jaJP.json")),
    ("koKR", include_str!("../../assets/i18n/koKR.json")),
    ("plPL", include_str!("../../assets/i18n/plPL.json")),
    ("ptBR", include_str!("../../assets/i18n/ptBR.json")),
    ("ruRU", include_str!("../../assets/i18n/ruRU.json")),
    ("thTH", include_str!("../../assets/i18n/thTH.json")),
    ("zhCN", include_str!("../../assets/i18n/zhCN.json")),
    ("zhTW", include_str!("../../assets/i18n/zhTW.json")),
];

type Table = HashMap<&'static str, &'static str>;

/// Each language's table, read the first time it's used.
fn table(locale: &str) -> Option<&'static Table> {
    static LOADED: OnceLock<HashMap<&'static str, OnceLock<Table>>> = OnceLock::new();
    let loaded = LOADED.get_or_init(|| TABLES.iter().map(|(l, _)| (*l, OnceLock::new())).collect());
    let (locale, json) = TABLES.iter().find(|(l, _)| *l == locale)?;
    Some(loaded[locale].get_or_init(|| {
        let parsed: HashMap<String, String> = serde_json::from_str(json).unwrap_or_default();
        // Kept for the life of the program, so lookups hand out plain &'static str.
        parsed.into_iter().map(|(k, v)| (&*k.leak(), &*v.leak())).collect()
    }))
}

static CURRENT: RwLock<Option<&'static Table>> = RwLock::new(None);
static CURRENT_LOCALE: RwLock<String> = RwLock::new(String::new());

/// Shows the window in `locale` (e.g. "deDE"); English for "enUS" or one without a table.
pub fn set_language(locale: &str) {
    if *CURRENT_LOCALE.read().unwrap() == locale {
        return;
    }
    *CURRENT.write().unwrap() = table(locale);
    *CURRENT_LOCALE.write().unwrap() = locale.to_string();
}

/// `english`, in the window's language.
pub fn tr(english: &'static str) -> &'static str {
    CURRENT.read().unwrap().and_then(|t| t.get(english).copied()).unwrap_or(english)
}

/// A sentence with blanks (`{}`), translated, then the blanks filled in order.
pub fn trf(template: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut rest = tr(template);
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// The languages to offer in Settings: (locale, name in that language).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("enUS", "English"),
    ("deDE", "Deutsch"),
    ("esES", "Español (España)"),
    ("esMX", "Español (Latinoamérica)"),
    ("frFR", "Français"),
    ("itIT", "Italiano"),
    ("jaJP", "日本語"),
    ("koKR", "한국어"),
    ("plPL", "Polski"),
    ("ptBR", "Português (Brasil)"),
    ("ruRU", "Русский"),
    ("thTH", "ไทย"),
    ("zhCN", "简体中文"),
    ("zhTW", "繁體中文"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_reads_and_covers_the_window() {
        let english: Vec<&str> = include_str!("../../assets/i18n/keys.txt").lines().filter(|l| !l.is_empty()).collect();
        for (locale, json) in TABLES {
            let t: HashMap<String, String> = serde_json::from_str(json).unwrap_or_else(|e| panic!("{locale}: {e}"));
            let missing: Vec<&&str> = english.iter().filter(|k| !t.contains_key(**k)).collect();
            assert!(missing.is_empty(), "{locale} lacks {missing:?}");
            // Blanks stay blanks: the same number of {} as the English.
            for (k, v) in &t {
                assert_eq!(k.matches("{}").count(), v.matches("{}").count(), "{locale}: {k} -> {v}");
            }
        }
    }

    #[test]
    fn fills_blanks_and_falls_back_to_english() {
        set_language("enUS");
        assert_eq!(trf("Imported {} decks and {} games{}.", &[&3, &7, &""]), "Imported 3 decks and 7 games.");
        assert_eq!(tr("No such phrase"), "No such phrase");
    }
}
