//! The CPC joystick on the keyboard: each direction and fire button on a PC key the user picks
//! (arrows, Left Ctrl and Right Ctrl by default). While it is on, those keys move the joystick instead of
//! typing; switched off, the arrows are the CPC's cursor keys again. Kept in the app data folder;
//! set in Settings > Joystick.

use crate::i18n::{n_, tr, trf};
use std::path::PathBuf;

use drawnui::KEY_CODES;
use drawnui::prelude::*;

/// A Mac: the desktop app built for macOS, or the browser version on a Mac.
pub fn mac() -> bool {
    cfg!(target_os = "macos") || browser_on_mac()
}

#[cfg(target_os = "emscripten")]
fn browser_on_mac() -> bool {
    unsafe extern "C" {
        fn emscripten_run_script_int(script: *const std::ffi::c_char) -> i32;
    }
    static MAC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *MAC.get_or_init(|| {
        let script = c"(navigator.userAgentData && navigator.userAgentData.platform === 'macOS') || /^Mac/.test(navigator.platform || '') ? 1 : 0";
        unsafe { emscripten_run_script_int(script.as_ptr()) != 0 }
    })
}

#[cfg(not(target_os = "emscripten"))]
fn browser_on_mac() -> bool {
    false
}

/// The fire buttons' default keys: Left and Right Ctrl; on a Mac Left and Right Command, as macOS
/// keeps Ctrl + arrow for its own shortcuts (Mission Control, desktops) and fire is held while
/// moving.
pub fn fire() -> [InputKey; 2] {
    if mac() { ["MetaLeft", "MetaRight"] } else { ["ControlLeft", "ControlRight"] }
}

/// How many inputs the joystick has.
pub const INPUTS: usize = 6;

/// The joystick's inputs, as the CPC knows them, with their names and default keys.
pub fn actions() -> [(&'static str, &'static str, InputKey); INPUTS] {
    let fire = fire();
    [
        (n_("Up"), "JoystickUp", "ArrowUp"),
        (n_("Down"), "JoystickDown", "ArrowDown"),
        (n_("Left"), "JoystickLeft", "ArrowLeft"),
        (n_("Right"), "JoystickRight", "ArrowRight"),
        (n_("Fire 1"), "JoystickFire1", fire[0]),
        (n_("Fire 2"), "JoystickFire2", fire[1]),
    ]
}

pub struct Joystick {
    pub on: bool,
    pub keys: [Option<InputKey>; INPUTS],
    file: Option<PathBuf>,
}

impl Joystick {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut joystick = Joystick { on: true, keys: actions().map(|(_, _, key)| Some(key)), file };
        let text = joystick.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            if name == "Use joystick" {
                joystick.on = value.trim() != "0";
            } else if let Some(i) = actions().iter().position(|(n, _, _)| *n == name) {
                joystick.keys[i] = KEY_CODES.iter().copied().find(|k| *k == value.trim());
            }
        }
        joystick
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let mut text = format!("Use joystick={}", self.on as u8);
        for (i, (name, _, _)) in actions().iter().enumerate() {
            text.push_str(&format!("\n{name}={}", self.keys[i].unwrap_or("")));
        }
        let _ = std::fs::write(file, text);
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        self.save();
    }

    /// The CPC joystick input a PC key moves, while the joystick is on.
    pub fn map(&self, code: &str) -> Option<&'static str> {
        if !self.on {
            return None;
        }
        self.keys.iter().position(|k| *k == Some(code)).map(|i| actions()[i].1)
    }

    pub fn assign(&mut self, i: usize, key: InputKey) {
        // One key moves one input: it leaves the one it had.
        self.free(key);
        self.keys[i] = Some(key);
        self.save();
    }

    /// `key` moves no input any more (another setting takes it).
    pub fn free(&mut self, key: InputKey) {
        for other in self.keys.iter_mut() {
            if *other == Some(key) {
                *other = None;
            }
        }
        self.save();
    }

    pub fn reset(&mut self) {
        self.keys = actions().map(|(_, _, key)| Some(key));
        self.save();
    }
}


/// A key as people call it.
pub fn key_label(code: &str) -> String {
    let named = match code {
        "ArrowUp" => n_("Up arrow"),
        "ArrowDown" => n_("Down arrow"),
        "ArrowLeft" => n_("Left arrow"),
        "ArrowRight" => n_("Right arrow"),
        "ShiftLeft" => n_("Left Shift"),
        "ShiftRight" => n_("Right Shift"),
        "ControlLeft" => n_("Left Ctrl"),
        "ControlRight" => n_("Right Ctrl"),
        "AltLeft" if mac() => n_("Left Option"),
        "AltRight" if mac() => n_("Right Option"),
        "AltLeft" => n_("Left Alt"),
        "AltRight" => n_("Right Alt"),
        "MetaLeft" if mac() => n_("Left Command"),
        "MetaRight" if mac() => n_("Right Command"),
        "MetaLeft" | "MetaRight" => n_("Windows key"),
        "Space" => n_("Space"),
        "Enter" => n_("Enter"),
        "NumpadEnter" => n_("Numpad Enter"),
        "CapsLock" => n_("Caps Lock"),
        "PageUp" => n_("Page Up"),
        "PageDown" => n_("Page Down"),
        _ => "",
    };
    if !named.is_empty() {
        return tr(named).into();
    }
    if let Some(rest) = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) {
        return rest.into();
    }
    if let Some(rest) = code.strip_prefix("Numpad") {
        return trf("Numpad {key}", &[("key", rest)]);
    }
    code.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_while_on_move_between_inputs_and_survive_a_save() {
        let file = std::env::temp_dir().join(format!("drawncpc-joystick-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut j = Joystick::load(Some(file.clone()));
        assert_eq!(j.map("ArrowUp"), Some("JoystickUp"));
        assert_eq!(j.map(fire()[0]), Some("JoystickFire1"));
        // Fire 1 moves to Space; Up gives the arrow away to Fire 2.
        j.assign(4, "Space");
        j.assign(5, "ArrowUp");
        assert_eq!(j.map("Space"), Some("JoystickFire1"));
        assert_eq!(j.map("ArrowUp"), Some("JoystickFire2"));
        assert_eq!(j.map(fire()[0]), None);
        j.set_on(false);
        assert_eq!(j.map("Space"), None);
        let again = Joystick::load(Some(file.clone()));
        assert!(!again.on);
        assert_eq!(again.keys, j.keys);
        let _ = std::fs::remove_file(&file);
    }
}
