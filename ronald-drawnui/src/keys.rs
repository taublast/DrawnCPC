//! PC keys to CPC keys by position (DOM `code` names to ronald-core key names), for the keys that
//! type no character (Enter, the arrows, Ctrl, Escape, the numeric pad) and when the host sends
//! no text. Keys that type a character go by that character (`typing::key_of`).

pub fn cpc_key(code: &str) -> Option<&'static str> {
    Some(match code {
        "Escape" => "Escape",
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
        "Backspace" => "Delete",
        "Delete" => "Clear",
        "Tab" => "Tab",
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
        "Enter" => "Enter",
        "CapsLock" => "CapsLock",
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
        "ControlLeft" | "ControlRight" => "Control",
        // COPY sits on End.
        "End" => "Copy",
        "ArrowUp" => "ArrowUp",
        "ArrowDown" => "ArrowDown",
        "ArrowLeft" => "ArrowLeft",
        "ArrowRight" => "ArrowRight",
        // The CPC's function keys f0-f9 are its numeric pad.
        // The CPC's function keys f0 to f9 sit on its numeric pad; the PC's F1 to F9 are them too,
        // and F10 is f0.
        "F1" => "Numpad1",
        "F2" => "Numpad2",
        "F3" => "Numpad3",
        "F4" => "Numpad4",
        "F5" => "Numpad5",
        "F6" => "Numpad6",
        "F7" => "Numpad7",
        "F8" => "Numpad8",
        "F9" => "Numpad9",
        "F10" => "Numpad0",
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
    /// Every mapped key is one ronald-core knows: a typo would be a dead key.
    #[test]
    fn every_target_is_a_cpc_key() {
        let known: Vec<&str> = ronald_core::constants::KEYS.iter().map(|(name, _)| *name).collect();
        for code in drawnui::KEY_CODES {
            if let Some(key) = super::cpc_key(code) {
                assert!(known.contains(&key), "{code} maps to unknown CPC key {key}");
            }
        }
    }
}
