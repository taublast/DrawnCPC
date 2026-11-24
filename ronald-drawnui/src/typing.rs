//! Text and the CPC keyboard: which CPC key types which character (the CPC 6128 layout), typing a
//! command line into the CPC key by key, recording the lines the user types, and the recent ones.

use std::collections::VecDeque;
use std::path::PathBuf;

use ronald_core::Driver;

const LETTERS: [&str; 26] =
    ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];

/// The other keys that type: (CPC key, without Shift, with Shift).
const KEYS: [(&str, char, char); 22] = [
    ("Space", ' ', ' '),
    ("Key1", '1', '!'),
    ("Key2", '2', '"'),
    ("Key3", '3', '#'),
    ("Key4", '4', '$'),
    ("Key5", '5', '%'),
    ("Key6", '6', '&'),
    ("Key7", '7', '\''),
    ("Key8", '8', '('),
    ("Key9", '9', ')'),
    ("Key0", '0', '_'),
    ("Minus", '-', '='),
    ("Caret", '^', '£'),
    ("At", '@', '|'),
    ("BracketLeft", '[', '{'),
    ("Colon", ':', '*'),
    ("Semicolon", ';', '+'),
    ("BracketRight", ']', '}'),
    ("Comma", ',', '<'),
    ("Period", '.', '>'),
    ("Slash", '/', '?'),
    ("Backslash", '\\', '`'),
];

/// The character a CPC key types, Shift held or not.
// ponytail: Caps Lock is not followed (BASIC reads either case the same).
pub fn char_of(key: &str, shift: bool) -> Option<char> {
    if let Some(letter) = LETTERS.iter().find(|l| **l == key) {
        let c = letter.chars().next()?;
        return Some(if shift { c } else { c.to_ascii_lowercase() });
    }
    KEYS.iter().find(|(k, _, _)| *k == key).map(|(_, plain, shifted)| if shift { *shifted } else { *plain })
}

/// The CPC key, and whether Shift goes with it, that types `c`.
pub fn key_of(c: char) -> Option<(&'static str, bool)> {
    if c.is_ascii_alphabetic() {
        let letter = LETTERS[(c.to_ascii_uppercase() as u8 - b'A') as usize];
        return Some((letter, c.is_ascii_uppercase()));
    }
    KEYS.iter().find_map(|(k, plain, shifted)| match () {
        _ if *plain == c => Some((*k, false)),
        _ if *shifted == c => Some((*k, true)),
        _ => None,
    })
}

/// Types command lines into the CPC as a person would: each key held for two keyboard scans, then
/// up for two (the same letter twice needs the key up in between). About 80 ms a character.
#[derive(Default)]
pub struct Typer {
    /// Steps to wait before typing (the CPC booting after a reset).
    delay: u32,
    queue: VecDeque<(&'static str, bool)>,
    /// The key down now (or just let go), with its Shift, and the 20 ms steps it has had.
    current: Option<(&'static str, bool, bool)>,
    steps: u8,
    /// Shift went down a step before its key: the firmware takes a Shift change only in a
    /// keyboard scan of its own (pressed with the key, `$` can come out as `4`).
    shift_down: bool,
}

impl Typer {
    /// `line` then Enter.
    pub fn type_line(&mut self, line: &str) {
        self.queue.extend(line.chars().filter_map(key_of));
        self.queue.push_back(("Enter", false));
    }

    /// Waits `steps` emulator steps (20 ms each) before what is typed next.
    pub fn pause(&mut self, steps: u32) {
        self.queue.extend((0..steps).map(|_| ("", false)));
    }

    /// Nothing left to type.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.queue.is_empty() && self.current.is_none()
    }

    /// `line` then Enter, once `steps` emulator steps (20 ms each) have passed.
    #[cfg_attr(target_os = "emscripten", allow(dead_code))]
    pub fn type_line_after(&mut self, line: &str, steps: u32) {
        self.delay = steps;
        self.type_line(line);
    }

    /// One 20 ms emulator step.
    pub fn step(&mut self, driver: &mut Driver) {
        if self.delay > 0 {
            self.delay -= 1;
            return;
        }
        match self.current {
            None => {
                if let Some(&(key, shift)) = self.queue.front() {
                    if key.is_empty() {
                        self.queue.pop_front();
                        return;
                    }
                    if shift && !self.shift_down {
                        driver.press_key("Shift");
                        self.shift_down = true;
                        return;
                    }
                    self.queue.pop_front();
                    driver.press_key(key);
                    (self.current, self.steps) = (Some((key, shift, true)), 0);
                }
            }
            Some((key, shift, down)) => {
                self.steps += 1;
                if self.steps < 2 {
                    return;
                }
                if down {
                    driver.release_key(key);
                    if shift {
                        driver.release_key("Shift");
                        self.shift_down = false;
                    }
                    (self.current, self.steps) = (Some((key, shift, false)), 0);
                } else {
                    self.current = None;
                }
            }
        }
    }
}

/// Follows what the user types on the CPC, to keep the lines entered with Enter.
// ponytail: a line edited with the cursor keys or COPY is dropped, not reconstructed (that needs
// reading the screen).
#[derive(Default)]
pub struct LineRecorder {
    line: String,
    edited: bool,
}

impl LineRecorder {
    /// A CPC key went down; returns the line when Enter ends one.
    pub fn key(&mut self, key: &str, shift: bool) -> Option<String> {
        match key {
            "Enter" | "NumpadEnter" => {
                let line = std::mem::take(&mut self.line);
                let line = line.trim();
                let done = (!std::mem::take(&mut self.edited) && !line.is_empty()).then(|| line.to_owned());
                return done;
            }
            "Delete" => {
                self.line.pop();
            }
            "Escape" => (self.line, self.edited) = (String::new(), false),
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Copy" | "Clear" | "Tab" => self.edited = true,
            _ => {
                if let Some(c) = char_of(key, shift) {
                    self.line.push(c);
                }
            }
        }
        None
    }
}

/// The command lines used last, newest first, kept in a file on the desktop.
#[derive(Default)]
pub struct Recent {
    pub items: Vec<String>,
    file: Option<PathBuf>,
}

const RECENT_MAX: usize = 6;

impl Recent {
    /// Recent lines kept in `file` (`None`: for this run only).
    pub fn load(file: Option<PathBuf>) -> Self {
        let items = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|text| text.lines().map(str::to_owned).take(RECENT_MAX).collect()).unwrap_or_default();
        Recent { items, file }
    }

    pub fn add(&mut self, line: &str) {
        self.items.retain(|item| !item.eq_ignore_ascii_case(line));
        self.items.insert(0, line.to_owned());
        self.items.truncate(RECENT_MAX);
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, self.items.join("\n"));
        }
    }
}

/// Where the app keeps its files (recent lines, settings): the user's app data folder; in the
/// browser, a folder the page keeps in the browser's storage (IndexedDB, mounted by `index.html`).
pub fn data_folder() -> Option<PathBuf> {
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "windows") {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else if cfg!(target_os = "emscripten") {
        return Some(PathBuf::from("/drawncpc"));
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join("DrawnCPC"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_typed_character_maps_back_to_its_key() {
        for c in "run\"boulder.bas cat |cpm 10 print 1+2*3".chars() {
            let (key, shift) = key_of(c).unwrap_or_else(|| panic!("no key types {c:?}"));
            assert_eq!(char_of(key, shift), Some(c), "{c:?}");
        }
    }

    #[test]
    fn a_line_is_kept_on_enter_and_dropped_when_edited() {
        let mut r = LineRecorder::default();
        for (k, s) in [("R", false), ("U", false), ("N", false), ("Key2", true), ("B", false), ("X", false), ("Delete", false)] {
            assert_eq!(r.key(k, s), None);
        }
        assert_eq!(r.key("Enter", false).as_deref(), Some("run\"b"));
        r.key("L", false);
        r.key("ArrowLeft", false);
        assert_eq!(r.key("Enter", false), None);
        assert_eq!(r.key("Enter", false), None);
    }

    #[test]
    fn recent_keeps_one_of_each_newest_first() {
        let mut recent = Recent::load(None);
        for line in ["cat", "run\"boulder", "CAT"] {
            recent.add(line);
        }
        assert_eq!(recent.items, ["CAT", "run\"boulder"]);
    }
}
