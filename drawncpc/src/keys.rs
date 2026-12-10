//! PC keys to CPC keys by position (DOM `code` names to drawncpc-core key names), for the keys that
//! type no character (Enter, the arrows, Ctrl, Escape, the numeric pad) and when the host sends
//! no text. Keys that type a character go by that character (`typing::key_of`).
//!
//! The CPC's special keys (COPY, ESC, f0 to f9...) and the key that takes the keyboard to the menu
//! bar are the user's to choose (Settings > Keyboard), kept in the data folder (`keys.txt`).

use std::path::PathBuf;

use drawnui::KEY_CODES;
use drawnui::prelude::InputKey;

/// The CPC keys the user can put on another PC key: their name on the CPC, drawncpc-core's name, and
/// the PC key they sit on by default. In the order of the CPC's keyboard: the editing keys, then
/// the function keys. The numeric pad stays the CPC's f0 to f9 whatever is chosen here.
pub const KEYS: [(&str, &str, Option<InputKey>); 18] = [
    ("COPY", "Copy", Some("AltLeft")),
    ("ESC", "Escape", Some("Escape")),
    ("TAB", "Tab", Some("Tab")),
    ("CAPS LOCK", "CapsLock", Some("CapsLock")),
    ("CONTROL", "Control", Some("ControlLeft")),
    ("CLR", "Clear", Some("Delete")),
    ("DEL", "Delete", Some("Backspace")),
    ("RETURN", "Enter", Some("Enter")),
    ("f0", "Numpad0", None),
    ("f1", "Numpad1", Some("F1")),
    ("f2", "Numpad2", Some("F2")),
    ("f3", "Numpad3", Some("F3")),
    ("f4", "Numpad4", Some("F4")),
    ("f5", "Numpad5", Some("F5")),
    ("f6", "Numpad6", Some("F6")),
    ("f7", "Numpad7", Some("F7")),
    ("f8", "Numpad8", Some("F8")),
    ("f9", "Numpad9", Some("F9")),
];

/// The PC key that takes the keyboard from the CPC to the menu bar, by default.
pub const MENU_KEY: InputKey = "F10";

/// The PC key that saves a screenshot of the CPC's picture, by default, with Alt held
/// (`SCREENSHOT_ALT`): Alt+S.
pub const SCREENSHOT_KEY: InputKey = "KeyS";
pub const SCREENSHOT_ALT: bool = true;

/// The user's choices: a PC key for each of `KEYS` and for the menu bar (`None`: none).
pub struct KeyMap {
    pub keys: [Option<InputKey>; KEYS.len()],
    pub menu: Option<InputKey>,
    /// The PC key that saves a screenshot.
    pub screenshot: Option<InputKey>,
    /// The screenshot key is pressed with Alt held: alone, the key stays the CPC's.
    pub screenshot_alt: bool,
    /// Screenshots keep the screen's 2x2 pixels (768x544) instead of the CPC's own.
    pub screenshot_doubled: bool,
    /// The CPC's keyboard shows under its screen.
    pub shown: bool,
    /// The CPC model: English (QWERTY) or French (AZERTY) 6128.
    pub model: crate::typing::Model,
    /// PC keys that type a character press the CPC key in the same place instead (for games that
    /// read keys by place, such as QAOP), whatever the PC's layout.
    pub by_place: bool,
    /// The CRTC chip the CPC has (types 0, 1, 2 or 4).
    pub crtc: drawncpc_core::system::CrtcType,
    /// How the CPC's pixels are scaled to the window (Commands > Pixel smoothing, Settings > Hardware).
    pub pixels: crate::screen::Pixels,
    /// The picture drawn on the CTM644's curved glass (Commands > Curved screen, Settings > Hardware).
    pub curved: bool,
    file: Option<PathBuf>,
}

impl KeyMap {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut map = KeyMap { keys: KEYS.map(|(_, _, key)| key), menu: Some(MENU_KEY), screenshot: Some(SCREENSHOT_KEY), screenshot_alt: SCREENSHOT_ALT, screenshot_doubled: false, shown: false, model: Default::default(), by_place: false, crtc: drawncpc_core::system::CrtcType::Type0, pixels: Default::default(), curved: false, file };
        let text = map.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let known = |value: &str| KEY_CODES.iter().copied().find(|k| *k == value.trim());
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            if name == "Menu" {
                map.menu = known(value);
            } else if name == "Screenshot" {
                let alt = value.trim().strip_prefix("Alt+");
                map.screenshot_alt = alt.is_some();
                map.screenshot = known(alt.unwrap_or(value));
            } else if name == "Screenshot size" {
                map.screenshot_doubled = value.trim() == "Doubled";
            } else if name == "Keyboard shown" {
                map.shown = value.trim() == "1";
            } else if name == "Model" {
                map.model = if value.trim() == "French" { crate::typing::Model::French } else { crate::typing::Model::English };
            } else if name == "CRTC type" {
                use drawncpc_core::system::CrtcType;
                map.crtc = match value.trim() {
                    "1" => CrtcType::Type1,
                    "2" => CrtcType::Type2,
                    "4" => CrtcType::Type4,
                    _ => CrtcType::Type0,
                };
            } else if name == "Pixels" {
                use crate::screen::Pixels;
                map.pixels = match value.trim() {
                    "Sharp" => Pixels::Sharp,
                    "Smooth" => Pixels::Smooth,
                    _ => Pixels::Raw,
                };
            } else if name == "Screen" {
                map.curved = value.trim() == "Curved";
            } else if name == "Keys by place" {
                map.by_place = value.trim() == "1";
            } else if let Some(i) = KEYS.iter().position(|(n, _, _)| *n == name) {
                map.keys[i] = known(value);
            }
        }
        map
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        use drawncpc_core::system::CrtcType;
        let crtc = match self.crtc {
            CrtcType::Type0 => 0,
            CrtcType::Type1 => 1,
            CrtcType::Type2 => 2,
            CrtcType::Type4 => 4,
        };
        let mut text = format!("Model={:?}\nCRTC type={crtc}\nPixels={:?}\nScreen={}\nKeys by place={}\nKeyboard shown={}\nMenu={}\nScreenshot={}{}\nScreenshot size={}", self.model, self.pixels, if self.curved { "Curved" } else { "Flat" }, self.by_place as u8, self.shown as u8, self.menu.unwrap_or(""), if self.screenshot_alt && self.screenshot.is_some() { "Alt+" } else { "" }, self.screenshot.unwrap_or(""), if self.screenshot_doubled { "Doubled" } else { "CPC" });
        for (i, (name, _, _)) in KEYS.iter().enumerate() {
            text.push_str(&format!("\n{name}={}", self.keys[i].unwrap_or("")));
        }
        let _ = std::fs::write(file, text);
    }

    /// The CPC key a chosen PC key presses, before the keyboard's fixed places.
    pub fn chosen(&self, code: &str) -> Option<&'static str> {
        self.keys.iter().position(|k| *k == Some(code)).map(|i| KEYS[i].1)
    }

    /// The CPC key PC key `code` presses: the user's choice, else the fixed place.
    #[cfg(test)]
    pub fn cpc_key(&self, code: &str) -> Option<&'static str> {
        self.chosen(code).or_else(|| cpc_key(code))
    }

    /// Row `i` of `KEYS` (or the menu bar's, `None`) goes on `key`: it leaves the row it had.
    pub fn assign(&mut self, row: Option<usize>, key: Option<InputKey>) {
        if let Some(key) = key {
            self.free(key);
        }
        match row {
            Some(i) => self.keys[i] = key,
            None => self.menu = key,
        }
        self.save();
    }

    /// `key` does nothing chosen here any more (another setting takes it).
    pub fn free(&mut self, key: InputKey) {
        // Alt + a key is not that key alone: the screenshot keeps its Alt combination.
        let shot = (!self.screenshot_alt).then_some(&mut self.screenshot);
        for k in self.keys.iter_mut().chain([&mut self.menu]).chain(shot) {
            if *k == Some(key) {
                *k = None;
            }
        }
        self.save();
    }

    /// The screenshot goes on `key` (`None`: no key), with Alt held when `alt`; without Alt, the
    /// setting that had the key leaves it.
    pub fn assign_screenshot(&mut self, key: Option<InputKey>, alt: bool) {
        if let Some(key) = key.filter(|_| !alt) {
            self.free(key);
        }
        self.screenshot = key;
        self.screenshot_alt = alt;
        self.save();
    }

    pub fn set_model(&mut self, model: crate::typing::Model) {
        self.model = model;
        self.save();
    }

    pub fn set_crtc(&mut self, crtc: drawncpc_core::system::CrtcType) {
        self.crtc = crtc;
        self.save();
    }

    pub fn set_pixels(&mut self, pixels: crate::screen::Pixels) {
        self.pixels = pixels;
        self.save();
    }

    pub fn set_curved(&mut self, curved: bool) {
        self.curved = curved;
        self.save();
    }

    pub fn set_screenshot_doubled(&mut self, doubled: bool) {
        self.screenshot_doubled = doubled;
        self.save();
    }

    pub fn set_by_place(&mut self, by_place: bool) {
        self.by_place = by_place;
        self.save();
    }

    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        self.save();
    }

    pub fn reset(&mut self) {
        self.keys = KEYS.map(|(_, _, key)| key);
        self.menu = Some(MENU_KEY);
        self.save();
    }
}

/// The fixed places: the keys no setting moves (letters, digits, the arrows, the numeric pad).
pub fn cpc_key(code: &str) -> Option<&'static str> {
    Some(match code {
        "Digit1" => "Key1",
        "Digit2" => "Key2",
        "Digit3" => "Key3",
        "Digit4" => "Key4",
        "Digit5" => "Key5",
        "Digit6" => "Key6",
        "Digit7" => "Key7",
        "Digit8" => "Key8",
        "Digit9" => "Key9",
        "Digit0" => "Key0",
        "Minus" => "Minus",
        "Equal" => "Caret",
        "KeyQ" => "Q",
        "KeyW" => "W",
        "KeyE" => "E",
        "KeyR" => "R",
        "KeyT" => "T",
        "KeyY" => "Y",
        "KeyU" => "U",
        "KeyI" => "I",
        "KeyO" => "O",
        "KeyP" => "P",
        "BracketLeft" => "At",
        "BracketRight" => "BracketLeft",
        "KeyA" => "A",
        "KeyS" => "S",
        "KeyD" => "D",
        "KeyF" => "F",
        "KeyG" => "G",
        "KeyH" => "H",
        "KeyJ" => "J",
        "KeyK" => "K",
        "KeyL" => "L",
        "Semicolon" => "Colon",
        "Quote" => "Semicolon",
        "Backslash" => "BracketRight",
        "ShiftLeft" | "ShiftRight" => "Shift",
        "IntlBackslash" => "Backslash",
        "KeyZ" => "Z",
        "KeyX" => "X",
        "KeyC" => "C",
        "KeyV" => "V",
        "KeyB" => "B",
        "KeyN" => "N",
        "KeyM" => "M",
        "Comma" => "Comma",
        "Period" => "Period",
        "Slash" => "Slash",
        "Space" => "Space",
        // Right Ctrl is CONTROL too (Left Ctrl is a setting, `KEYS`).
        "ControlRight" => "Control",
        // The CPC's function keys f0 to f9 are its numeric pad.
        "ArrowUp" => "ArrowUp",
        "ArrowDown" => "ArrowDown",
        "ArrowLeft" => "ArrowLeft",
        "ArrowRight" => "ArrowRight",
        "Numpad0" => "Numpad0",
        "Numpad1" => "Numpad1",
        "Numpad2" => "Numpad2",
        "Numpad3" => "Numpad3",
        "Numpad4" => "Numpad4",
        "Numpad5" => "Numpad5",
        "Numpad6" => "Numpad6",
        "Numpad7" => "Numpad7",
        "Numpad8" => "Numpad8",
        "Numpad9" => "Numpad9",
        "NumpadDecimal" => "NumpadPeriod",
        "NumpadEnter" => "NumpadEnter",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    /// Every mapped key is one drawncpc-core knows: a typo would be a dead key.
    #[test]
    fn the_settings_move_keys_and_a_key_does_one_thing() {
        let mut map = super::KeyMap::load(None);
        assert_eq!(map.cpc_key("AltLeft"), Some("Copy"), "COPY starts on Left Alt");
        assert_eq!(map.cpc_key("F1"), Some("Numpad1"));
        assert_eq!(map.cpc_key("Numpad0"), Some("Numpad0"), "the numeric pad stays f0 to f9");
        assert_eq!(map.menu, Some("F10"));
        // COPY on End: Left Alt does nothing more; F1 on the menu bar: f1 loses it.
        map.assign(Some(0), Some("End"));
        assert_eq!((map.cpc_key("End"), map.cpc_key("AltLeft")), (Some("Copy"), None));
        map.assign(None, Some("F1"));
        assert_eq!((map.menu, map.cpc_key("F1")), (Some("F1"), None));
        map.reset();
        assert_eq!((map.cpc_key("AltLeft"), map.menu), (Some("Copy"), Some("F10")));
    }

    #[test]
    fn every_target_is_a_cpc_key() {
        let known: Vec<&str> = drawncpc_core::constants::KEYS.iter().map(|(name, _)| *name).collect();
        for code in drawnui::KEY_CODES {
            if let Some(key) = super::KeyMap::load(None).cpc_key(code) {
                assert!(known.contains(&key), "{code} maps to unknown CPC key {key}");
            }
        }
    }
}
