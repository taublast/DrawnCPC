//! The app's texts in its languages. The code writes English (`tr("Insert disk")`); each other
//! language is a JSON file in `i18n/` that maps the English text to its own. A text a language
//! lacks shows in English. Texts kept in tables are marked with `n_("…")` where they are written
//! and translated with `tr` where they are shown.

use std::collections::HashMap;
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

/// The languages, as Settings lists them after "System": English (the source), then by their own
/// names.
pub const LANGUAGES: [(&str, &str); 6] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pt", "Português"),
];

fn source(lang: &str) -> &'static str {
    match lang {
        "de" => include_str!("../i18n/de.json"),
        "es" => include_str!("../i18n/es.json"),
        "fr" => include_str!("../i18n/fr.json"),
        "it" => include_str!("../i18n/it.json"),
        "pt" => include_str!("../i18n/pt.json"),
        _ => "{}",
    }
}

/// The current language: its place in `LANGUAGES`. One for every thread (downloads report on
/// their own threads); the tests keep one each, as they run side by side.
#[cfg(not(test))]
static CURRENT: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
thread_local! {
    static CURRENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn place() -> usize {
    #[cfg(not(test))]
    return CURRENT.load(Ordering::Relaxed);
    #[cfg(test)]
    return CURRENT.with(std::cell::Cell::get);
}

/// A language's texts, read once and kept for the app's life (at most five small tables).
fn table(lang: &'static str) -> &'static HashMap<String, &'static str> {
    static TABLES: OnceLock<std::sync::Mutex<HashMap<&'static str, &'static HashMap<String, &'static str>>>> = OnceLock::new();
    let mut tables = TABLES.get_or_init(Default::default).lock().unwrap();
    tables.entry(lang).or_insert_with(|| {
        let map: HashMap<String, String> = serde_json::from_str(source(lang)).unwrap_or_default();
        Box::leak(Box::new(map.into_iter().map(|(k, v)| (k, &*Box::leak(v.into_boxed_str()))).collect()))
    })
}

/// A language code of `LANGUAGES`, else English.
fn known(lang: &str) -> &'static str {
    LANGUAGES.iter().find(|(code, _)| *code == lang).map_or("en", |(code, _)| code)
}

/// The language the next build draws with; empty = the system's.
pub fn set(lang: &str) {
    let lang = if lang.is_empty() { system() } else { known(lang) };
    let place = LANGUAGES.iter().position(|(code, _)| *code == lang).unwrap_or(0);
    #[cfg(not(test))]
    CURRENT.store(place, Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|c| c.set(place));
}

/// The current language's code.
pub fn current() -> &'static str {
    LANGUAGES[place()].0
}

/// The system's language when the app has it, else English (the browser's, in the browser).
pub fn system() -> &'static str {
    #[cfg(target_os = "emscripten")]
    let locale = {
        unsafe extern "C" {
            fn emscripten_run_script_string(script: *const std::ffi::c_char) -> *const std::ffi::c_char;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(emscripten_run_script_string(c"navigator.language || 'en'".as_ptr())) };
        Some(text.to_string_lossy().into_owned())
    };
    #[cfg(not(target_os = "emscripten"))]
    let locale = sys_locale::get_locale();
    known(&locale.unwrap_or_default().to_lowercase().split(['-', '_']).next().unwrap_or("en").to_owned())
}

/// A language's own name ("Deutsch").
pub fn native_name(lang: &str) -> &'static str {
    LANGUAGES.iter().find(|(code, _)| *code == lang).map_or("English", |(_, name)| name)
}

/// `english` in the current language.
pub fn tr(english: &'static str) -> &'static str {
    let lang = current();
    if lang == "en" {
        return english;
    }
    table(lang).get(english).copied().unwrap_or(english)
}

/// A text the app keeps as data (a title's kind) in the current language: as it is when no
/// language has it.
pub fn tr_any(english: &str) -> &str {
    let lang = current();
    if lang == "en" {
        return english;
    }
    table(lang).get(english).copied().unwrap_or(english)
}

/// `english` in the current language with its `{name}` values filled in.
pub fn trf(english: &'static str, values: &[(&str, &str)]) -> String {
    values.iter().fold(tr(english).to_string(), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
}

/// Marks a text kept in a table: translated with `tr` where it is shown.
pub const fn n_(english: &'static str) -> &'static str {
    english
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts the code passes to `tr` / `trf` / `n_`.
    fn used() -> Vec<String> {
        let code = [
            include_str!("cpc_keyboard.rs"),
            include_str!("debugger.rs"),
            include_str!("disk_start.rs"),
            include_str!("drive_sound.rs"),
            include_str!("helpers.rs"),
            include_str!("hexedit.rs"),
            include_str!("memmap.rs"),
            include_str!("update.rs"),
            include_str!("whatsnew.rs"),
            include_str!("joystick.rs"),
            include_str!("keys.rs"),
            include_str!("lib.rs"),
            include_str!("menu.rs"),
            include_str!("music.rs"),
            include_str!("remote.rs"),
            include_str!("settings.rs"),
            include_str!("screen.rs"),
            include_str!("shaker.rs"),
            include_str!("software.rs"),
            include_str!("sound.rs"),
            include_str!("tools.rs"),
            include_str!("tune.rs"),
            include_str!("typing.rs"),
        ]
        .concat();
        let mut used: Vec<String> = Vec::new();
        for start in ["tr(\"", "trf(\"", "n_(\""] {
            let mut rest = code.as_str();
            while let Some(i) = rest.find(start) {
                // A call of its own, not the end of another name (measure_str).
                let own = i == 0 || !matches!(rest.as_bytes()[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_');
                rest = &rest[i + start.len()..];
                if !own {
                    continue;
                }
                let mut end = 0;
                while rest.as_bytes()[end] != b'"' || rest.as_bytes()[end - 1] == b'\\' {
                    end += 1;
                }
                used.push(rest[..end].replace("\\\"", "\"").replace("\\n", "\n"));
                rest = &rest[end..];
            }
        }
        used.sort();
        used.dedup();
        used
    }

    /// No translation holds control characters: they draw as empty boxes.
    #[test]
    fn translations_hold_no_control_characters() {
        for (lang, _) in LANGUAGES.iter().skip(1) {
            for (english, text) in table(lang) {
                assert!(!text.chars().any(|c| c.is_control() && c != '\n'), "{lang}: {english}");
            }
        }
    }

    /// Every text the code passes to `tr` / `trf` / `n_` is in every language, with the same
    /// `{values}`, and no language has texts the code no longer uses.
    #[test]
    fn every_language_has_every_text() {
        let used = used();
        let values = |t: &str| {
            let mut v: Vec<String> = t.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect();
            v.sort();
            v
        };
        let mut missing = Vec::new();
        for (lang, _) in LANGUAGES.iter().skip(1) {
            let map: HashMap<String, String> = serde_json::from_str(source(lang)).unwrap_or_else(|e| panic!("{lang}.json: {e}"));
            for text in &used {
                match map.get(text) {
                    None => missing.push(format!("{lang}: {text:?}")),
                    Some(translated) => assert_eq!(values(text), values(translated), "{lang}: the values of {text:?}"),
                }
            }
            for key in map.keys() {
                assert!(used.contains(key), "{lang}.json has {key:?}, which the code does not use");
            }
        }
        assert!(missing.is_empty(), "{} texts missing:\n{}", missing.len(), missing.join("\n"));
    }

    /// DRAWNCPC_TEXTS=<file>: writes the texts the code uses, one JSON object (for translating).
    #[test]
    fn write_texts() {
        let Ok(file) = std::env::var("DRAWNCPC_TEXTS") else { return };
        let map: std::collections::BTreeMap<String, String> = used().into_iter().map(|t| (t.clone(), t)).collect();
        std::fs::write(file, serde_json::to_string_pretty(&map).unwrap()).unwrap();
    }

    #[test]
    fn fills_values() {
        assert_eq!(trf("Play {name}", &[("name", "Disk 1")]), "Play Disk 1");
    }
}
