//! Interface language.
//!
//! The English text is the key: `t("Trash")` returns the translation, or the text itself when there is
//! none. Translations live in `locales/<code>.json` and are shared with the window's scripts. To add a
//! language, add its file there and one line to `CATALOGS`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// (code, name in its own language, translations). English is built in and not listed.
const CATALOGS: &[(&str, &str, &str)] = &[("vi", "Tiếng Việt", include_str!("../../../locales/vi.json"))];

/// Marks a text for translation where it is only stored, for example in a constant table.
/// `ui-test/i18n.test.mjs` checks that every marked text has a translation.
#[macro_export]
macro_rules! tr {
    ($text:literal) => {
        $text
    };
}

/// 0 = English, otherwise 1 + index into `CATALOGS`.
static LANG: AtomicUsize = AtomicUsize::new(0);

type Catalog = HashMap<&'static str, &'static str>;

fn catalog(index: usize) -> &'static Catalog {
    static LOADED: OnceLock<Vec<Catalog>> = OnceLock::new();
    &LOADED.get_or_init(|| CATALOGS.iter().map(|c| parse(c.2)).collect())[index]
}

/// Texts live as long as the program, so they are leaked once instead of being copied on every use.
fn parse(json: &str) -> Catalog {
    let map: HashMap<String, String> = serde_json::from_str(json).expect("locale files are checked by the tests");
    map.into_iter().map(|(k, v)| (&*k.leak(), &*v.leak())).collect()
}

/// Switches the language. An unknown code selects English. Returns the code now in use.
pub fn set_lang(code: &str) -> &'static str {
    match CATALOGS.iter().position(|c| code.eq_ignore_ascii_case(c.0)) {
        Some(i) => {
            LANG.store(i + 1, Relaxed);
            CATALOGS[i].0
        }
        None => {
            LANG.store(0, Relaxed);
            "en"
        }
    }
}

/// Every language on offer: (code, name in its own language).
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once(("en", "English")).chain(CATALOGS.iter().map(|c| (c.0, c.1))).collect()
}

/// All translations of the current language, for the window's scripts. Empty for English.
pub fn strings() -> Option<&'static Catalog> {
    match LANG.load(Relaxed) {
        0 => None,
        i => Some(catalog(i - 1)),
    }
}

/// Translates a text into the current language.
pub fn t(text: &'static str) -> &'static str {
    strings().and_then(|c| c.get(text).copied()).unwrap_or(text)
}

/// Translates a text and fills in its `{name}` placeholders.
pub fn tf(text: &'static str, args: &[(&str, &dyn Display)]) -> String {
    args.iter().fold(t(text).to_string(), |s, (k, v)| s.replace(&format!("{{{k}}}"), &v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_match_the_source_text() {
        let names = |s: &str| -> Vec<String> {
            let mut v: Vec<String> =
                s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(n, _)| n.to_string()).collect();
            v.sort();
            v.dedup();
            v
        };
        for (i, (code, ..)) in CATALOGS.iter().enumerate() {
            for (en, other) in catalog(i) {
                assert_eq!(names(en), names(other), "placeholders differ in {code}: {en}");
                assert!(!other.trim().is_empty(), "empty translation in {code}: {en}");
            }
        }
    }

    #[test]
    fn texts_with_escapes_are_translated() {
        let key = "The path has to look like C:\\ or C:\\folder";
        assert!(catalog(0).get(key).is_some_and(|v| v.contains("C:\\")));
    }

    #[test]
    fn unknown_text_and_placeholders() {
        assert_eq!(t("no such text"), "no such text");
        assert_eq!(tf("{a} of {b}", &[("a", &1), ("b", &"two")]), "1 of two");
    }
}
