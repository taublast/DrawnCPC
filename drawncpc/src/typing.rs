//! Text and the CPC keyboard: which CPC key types which character (read from the ROM of the CPC
//! model in use: the English 6128 is QWERTY, the French one AZERTY), typing a command line into the
//! CPC key by key, recording the lines the user types, and the recent ones.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::cell::RefCell;

use drawncpc_core::Driver;

/// The CPC model: its ROMs and its keyboard.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Model {
    /// The English 6128: QWERTY.
    #[default]
    English,
    /// The French 6128: AZERTY, its character set with é, è, à, ù and ç.
    French,
    /// The English 464 (64 KB) with its DDI-1 disk drive: QWERTY.
    English464,
    /// The French 464 (64 KB) with its DDI-1 disk drive: AZERTY, the French character set.
    French464,
}

impl Model {
    /// The lower (OS) ROM and the BASIC ROM of the model.
    pub fn roms(self) -> (&'static [u8], &'static [u8]) {
        match self {
            Model::English => (crate::OS_ROM, crate::BASIC_ROM),
            Model::French => (crate::FR_OS_ROM, crate::FR_BASIC_ROM),
            Model::English464 => (crate::OS_464_ROM, crate::BASIC_464_ROM),
            Model::French464 => (crate::FR_OS_464_ROM, crate::FR_BASIC_464_ROM),
        }
    }

    pub fn is_464(self) -> bool {
        matches!(self, Model::English464 | Model::French464)
    }

    pub fn is_french(self) -> bool {
        matches!(self, Model::French | Model::French464)
    }

    /// The name the settings file keeps.
    pub fn parse(name: &str) -> Model {
        match name.trim() {
            "French" => Model::French,
            "English464" => Model::English464,
            "French464" => Model::French464,
            _ => Model::English,
        }
    }
}

/// The firmware's key translation tables (normal and with Shift), by key number (line * 8 + bit),
/// as the OS ROM holds them.
struct Layout {
    normal: [u8; 80],
    shift: [u8; 80],
    model: Model,
}

/// Where the 6128's OS ROM keeps its key tables (the 464's: &1D69); found by their first bytes (the
/// cursor keys, f9, f6, f3, ENTER, f.) wherever the ROM has them.
const TABLES_AT: usize = 0x1EEF;
const TABLES_START: [u8; 8] = [0xF0, 0xF3, 0xF1, 0x89, 0x86, 0x83, 0x8B, 0x8A];

impl Layout {
    fn of(model: Model) -> Layout {
        let rom = model.roms().0;
        let at = rom.windows(8).position(|w| w == TABLES_START).unwrap_or(TABLES_AT);
        let table = |i: usize| -> [u8; 80] { rom[at + 80 * i..at + 80 * (i + 1)].try_into().expect("80 bytes") };
        Layout { normal: table(0), shift: table(1), model }
    }

    /// The character a code shows on the model: ASCII, the pound sign, and on the French CPC its
    /// accented letters in place of @ \ { | }.
    fn shown(&self, code: u8) -> Option<char> {
        Some(match (self.model, code) {
            (m, 0x40) if m.is_french() => 'à',
            (m, 0x5C) if m.is_french() => 'ç',
            (m, 0x7B) if m.is_french() => 'é',
            (m, 0x7C) if m.is_french() => 'ù',
            (m, 0x7D) if m.is_french() => 'è',
            (_, 0xA3) => '£',
            (_, 0x20..=0x7E) => code as char,
            _ => return None,
        })
    }
}

// The app's thread's model: one app per thread (the UI thread; each test has its own).
thread_local! {
    static LAYOUT: RefCell<Layout> = RefCell::new(Layout::of(Model::English));
}

/// The model whose keyboard the characters follow from now on.
pub fn set_model(model: Model) {
    LAYOUT.with_borrow_mut(|layout| {
        if layout.model != model {
            *layout = Layout::of(model);
        }
    });
}

pub fn model() -> Model {
    LAYOUT.with_borrow(|l| l.model)
}

/// The key number of CPC key `key` (drawncpc-core's name).
fn number(key: &str) -> Option<usize> {
    drawncpc_core::constants::KEYS.iter().find(|(name, _)| *name == key).map(|(_, d)| d.line * 8 + d.bit as usize)
}

fn name(number: usize) -> Option<&'static str> {
    drawncpc_core::constants::KEYS.iter().find(|(_, d)| d.line * 8 + d.bit as usize == number).map(|(name, _)| *name)
}

/// The character a CPC key types, Shift held or not.
// ponytail: Caps Lock is not followed (BASIC reads either case the same).
pub fn char_of(key: &str, shift: bool) -> Option<char> {
    LAYOUT.with_borrow(|l| l.char_of(key, shift))
}

/// The CPC key, and whether Shift goes with it, that types `c`.
pub fn key_of(c: char) -> Option<(&'static str, bool)> {
    LAYOUT.with_borrow(|l| l.key_of(c))
}

impl Layout {
    fn char_of(&self, key: &str, shift: bool) -> Option<char> {
        let k = number(key)?;
        self.shown(if shift { self.shift[k] } else { self.normal[k] })
    }

    fn key_of(&self, c: char) -> Option<(&'static str, bool)> {
        let find = |table: &[u8; 80]| (0..80).find(|&k| self.shown(table[k]) == Some(c));
        find(&self.normal).map(|k| (k, false)).or_else(|| find(&self.shift).map(|k| (k, true))).and_then(|(k, shift)| Some((name(k)?, shift)))
    }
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
        self.type_text(line);
        self.queue.push_back(("Enter", false));
    }

    /// Types `text` and leaves the line open, without Enter.
    pub fn type_text(&mut self, text: &str) {
        self.queue.extend(text.chars().filter_map(key_of));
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
    fn the_french_cpc_is_azerty_with_its_accents() {
        // Read from the ROMs: A where the English 6128 has Q, the digits with Shift, é on 2, M
        // after L (the English ':' key).
        let fr = Layout::of(Model::French);
        assert_eq!(
            (fr.key_of('a'), fr.key_of('1'), fr.key_of('é'), fr.key_of('m'), fr.char_of("Q", false)),
            (Some(("Q", false)), Some(("Key1", true)), Some(("Key2", false)), Some(("Colon", false)), Some('a'))
        );
        let uk = Layout::of(Model::English);
        assert_eq!((uk.key_of('a'), uk.key_of('1'), uk.key_of('£')), (Some(("A", false)), Some(("Key1", false)), Some(("Caret", true))));
    }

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
