//! The CPC joystick on the keyboard: each direction and fire button on a PC key the user picks
//! (arrows, Left Ctrl and Right Ctrl by default). While it is on, those keys move the joystick instead of
//! typing; switched off, the arrows are the CPC's cursor keys again. Kept in the app data folder;
//! set in Settings > Joystick.

use std::path::PathBuf;

use drawnui::KEY_CODES;
use drawnui::prelude::*;

/// The fire buttons' default keys: Left and Right Ctrl; on the Mac desktop app Left and Right
/// Command, as macOS keeps Ctrl + arrow for its own shortcuts (Mission Control, desktops) and fire
/// is held while moving.
#[cfg(not(target_os = "macos"))]
pub const FIRE: [InputKey; 2] = ["ControlLeft", "ControlRight"];
#[cfg(target_os = "macos")]
pub const FIRE: [InputKey; 2] = ["MetaLeft", "MetaRight"];

/// The joystick's inputs, as the CPC knows them, with their names and default keys.
pub const ACTIONS: [(&str, &str, InputKey); 6] = [
    ("Up", "JoystickUp", "ArrowUp"),
    ("Down", "JoystickDown", "ArrowDown"),
    ("Left", "JoystickLeft", "ArrowLeft"),
    ("Right", "JoystickRight", "ArrowRight"),
    ("Fire 1", "JoystickFire1", FIRE[0]),
    ("Fire 2", "JoystickFire2", FIRE[1]),
];

pub struct Joystick {
    pub on: bool,
    pub keys: [Option<InputKey>; ACTIONS.len()],
    file: Option<PathBuf>,
}

impl Joystick {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut joystick = Joystick { on: true, keys: ACTIONS.map(|(_, _, key)| Some(key)), file };
        let text = joystick.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            if name == "Use joystick" {
                joystick.on = value.trim() != "0";
            } else if let Some(i) = ACTIONS.iter().position(|(n, _, _)| *n == name) {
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
        for (i, (name, _, _)) in ACTIONS.iter().enumerate() {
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
        self.keys.iter().position(|k| *k == Some(code)).map(|i| ACTIONS[i].1)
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
        self.keys = ACTIONS.map(|(_, _, key)| Some(key));
        self.save();
    }
}

/// The Mac names its keys its own way (Option, Command).
const MAC: bool = cfg!(target_os = "macos");

/// A key as people call it.
pub fn key_label(code: &str) -> String {
    let named = match code {
        "ArrowUp" => "Up arrow",
        "ArrowDown" => "Down arrow",
        "ArrowLeft" => "Left arrow",
        "ArrowRight" => "Right arrow",
        "ShiftLeft" => "Left Shift",
        "ShiftRight" => "Right Shift",
        "ControlLeft" => "Left Ctrl",
        "ControlRight" => "Right Ctrl",
        "AltLeft" if MAC => "Left Option",
        "AltRight" if MAC => "Right Option",
        "AltLeft" => "Left Alt",
        "AltRight" => "Right Alt",
        "MetaLeft" if MAC => "Left Command",
        "MetaRight" if MAC => "Right Command",
        "MetaLeft" | "MetaRight" => "Windows key",
        "Space" => "Space",
        "Enter" => "Enter",
        "NumpadEnter" => "Numpad Enter",
        "CapsLock" => "Caps Lock",
        "PageUp" => "Page Up",
        "PageDown" => "Page Down",
        _ => "",
    };
    if !named.is_empty() {
        return named.into();
    }
    if let Some(rest) = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) {
        return rest.into();
    }
    if let Some(rest) = code.strip_prefix("Numpad") {
        return format!("Numpad {rest}");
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
        assert_eq!(j.map(FIRE[0]), Some("JoystickFire1"));
        // Fire 1 moves to Space; Up gives the arrow away to Fire 2.
        j.assign(4, "Space");
        j.assign(5, "ArrowUp");
        assert_eq!(j.map("Space"), Some("JoystickFire1"));
        assert_eq!(j.map("ArrowUp"), Some("JoystickFire2"));
        assert_eq!(j.map(FIRE[0]), None);
        j.set_on(false);
        assert_eq!(j.map("Space"), None);
        let again = Joystick::load(Some(file.clone()));
        assert!(!again.on);
        assert_eq!(again.keys, j.keys);
        let _ = std::fs::remove_file(&file);
    }
}
