//! The CPC joystick on the keyboard: each direction and fire button on a PC key the user picks
//! (arrows, Left Ctrl and Right Ctrl by default). While it is on, those keys move the joystick instead of
//! typing; switched off, the arrows are the CPC's cursor keys again. Kept in the app data folder.

use std::path::PathBuf;

use drawnui::KEY_CODES;
use drawnui::prelude::*;

use crate::App;
use crate::menu::BUTTON_HOVER;

const PANEL: u32 = 0xFF262B3B;
const EDGE: u32 = 0xFF3B4256;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const ACCENT: u32 = 0xFF6EA8FE;
const BUTTON: u32 = 0xFF2B3042;
const SELECTED: u32 = 0xFF1E3A66;

/// The joystick's inputs, as the CPC knows them, with their names and default keys.
const ACTIONS: [(&str, &str, InputKey); 6] = [
    ("Up", "JoystickUp", "ArrowUp"),
    ("Down", "JoystickDown", "ArrowDown"),
    ("Left", "JoystickLeft", "ArrowLeft"),
    ("Right", "JoystickRight", "ArrowRight"),
    ("Fire 1", "JoystickFire1", "ControlLeft"),
    ("Fire 2", "JoystickFire2", "ControlRight"),
];

pub struct Joystick {
    pub on: bool,
    keys: [Option<InputKey>; ACTIONS.len()],
    file: Option<PathBuf>,
    /// The assign panel, its key buttons, and the row waiting for a key.
    pub popup: Option<PopupId>,
    buttons: Vec<Handle<SkiaButton>>,
    capturing: Option<usize>,
}

impl Joystick {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut joystick = Joystick { on: true, keys: ACTIONS.map(|(_, _, key)| Some(key)), file, popup: None, buttons: Vec::new(), capturing: None };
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

    fn assign(&mut self, i: usize, key: InputKey) {
        // One key moves one input: it leaves the one it had.
        for other in self.keys.iter_mut() {
            if *other == Some(key) {
                *other = None;
            }
        }
        self.keys[i] = Some(key);
        self.save();
    }
}

#[cfg(test)]
impl App {
    pub(crate) fn joystick_button(&self, i: usize) -> Handle<SkiaButton> {
        self.joystick.buttons[i]
    }
}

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
        "AltLeft" => "Left Alt",
        "AltRight" => "Right Alt",
        "MetaLeft" | "MetaRight" => "Windows key",
        "Space" => "Space",
        "Enter" => "Enter",
        "NumpadEnter" => "Numpad Enter",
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

fn button_text(app: &App, i: usize) -> String {
    match (app.joystick.capturing, app.joystick.keys[i]) {
        (Some(c), _) if c == i => "Press a key…".into(),
        (_, Some(key)) => key_label(key),
        (_, None) => "Not set".into(),
    }
}

fn refresh(app: &App, cx: &mut Cx) {
    for i in 0..ACTIONS.len() {
        let text = button_text(app, i);
        let capturing = app.joystick.capturing == Some(i);
        if let Some(mut button) = app.joystick.buttons.get(i).and_then(|b| cx.get_mut(*b)) {
            button.set_text(text);
            button.set_background_color(Color::new(if capturing { SELECTED } else { BUTTON }));
            button.set_stroke_color(if capturing { Color::new(ACCENT) } else { Color::TRANSPARENT });
        }
    }
}

/// The assign panel, under `anchor`: a row per input with its key; click a key, press the new one.
pub fn open(app: &mut App, cx: &mut Cx, anchor: ControlId) {
    if let Some(popup) = app.joystick.popup.take() {
        cx.close_popup_window(popup);
    }
    app.joystick.capturing = None;
    let mut buttons = Vec::new();
    let rows: Vec<Build<SkiaLayout>> = ACTIONS
        .iter()
        .enumerate()
        .map(|(i, (name, _, _))| {
            let mut handle = Handle::default();
            let row = SkiaLayer::new().fill_x().children((
                SkiaLabel::new(*name).font_size(14).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
                SkiaButton::new(button_text(app, i))
                    .font_size(13)
                    .text_color(Color::new(TEXT))
                    .background_color(Color::new(BUTTON))
                    .stroke_width(1)
                    .corner_radius(6)
                    .width_request(150)
                    .height_request(30)
                    .padding((12, 0))
                    .horizontal_options(LayoutOptions::End)
                    .accessibility_label(format!("Joystick {name}"))
                    .accessibility_hint("Press it, then press the key that should do this")
                    .on_hovered(move |me, app: &mut App, _cx, on| {
                        if app.joystick.capturing != Some(i) {
                            me.set_background_color(Color::new(if on { BUTTON_HOVER } else { BUTTON }));
                        }
                    })
                    .on_tapped(move |me, app: &mut App, cx| {
                        app.joystick.capturing = Some(i);
                        refresh(app, cx);
                        // Out of the tree while its handler runs: refresh cannot reach this one.
                        me.set_background_color(Color::new(SELECTED));
                        me.set_stroke_color(Color::new(ACCENT));
                        // The next key comes to this button, before the canvas's navigation, so
                        // Tab, Escape or an arrow can be picked too.
                        cx.focus(Some(me.id()));
                    })
                    .on_key_down(move |me, app: &mut App, cx, event| {
                        let used = capture(app, cx, i, event);
                        // Out of the tree while its handler runs: refresh cannot reach this one.
                        if used {
                            me.set_text(button_text(app, i));
                            me.set_background_color(Color::new(BUTTON));
                            me.set_stroke_color(Color::TRANSPARENT);
                        }
                        used
                    })
                    .assign(&mut handle),
            ));
            buttons.push(handle);
            row
        })
        .collect();
    let panel = SkiaShape::new()
        .corner_radius(10)
        .background_color(Color::new(PANEL))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1.5)
        .width_request(340)
        .padding((18, 14))
        .accessibility_role(Aria::DIALOG)
        .accessibility_label("Joystick keys")
        .accessibility_modal(true)
        .children(SkiaStack::new().spacing(10).fill_x().children((
            SkiaLabel::new("Joystick keys").font_size(15).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING),
            SkiaLabel::new("Click a key, then press the one you want. Escape keeps the old one.").font_size(12).text_color(Color::new(MUTED)).fill_x(),
            SkiaStack::new().spacing(6).fill_x().children(rows),
            SkiaRow::new().spacing(8).horizontal_options(LayoutOptions::End).margin((0, 6, 0, 0)).children((
                panel_button("Defaults", "Puts the arrows, Left Ctrl and Right Ctrl back", |app: &mut App, cx| {
                    for (i, (_, _, key)) in ACTIONS.iter().enumerate() {
                        app.joystick.keys[i] = Some(key);
                    }
                    app.joystick.capturing = None;
                    app.joystick.save();
                    refresh(app, cx);
                }),
                panel_button("Done", "Closes the panel", |app: &mut App, cx| {
                    if let Some(popup) = app.joystick.popup {
                        cx.close_popup_window(popup);
                    }
                }),
            )),
        )));
    app.joystick.buttons = buttons;
    app.joystick.popup = Some(cx.open_popup_window(panel, anchor, PopupWindowOptions { cpu: true, ..Default::default() }));
    cx.focus(None::<ControlId>);
}

/// The key pressed while row `i` waits for one becomes its key; Escape keeps the old one.
fn capture(app: &mut App, cx: &mut Cx, i: usize, event: &KeyEvent) -> bool {
    if app.joystick.capturing != Some(i) {
        return false;
    }
    if event.key != "Escape" {
        app.joystick.assign(i, event.key);
    }
    app.joystick.capturing = None;
    refresh(app, cx);
    cx.focus(None::<ControlId>);
    true
}

fn panel_button(text: &str, hint: &str, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
    SkiaButton::new(text)
        .font_size(13)
        .text_color(Color::new(TEXT))
        .background_color(Color::new(BUTTON))
        .corner_radius(6)
        .height_request(30)
        .padding((12, 0))
        .accessibility_hint(hint)
        .tooltip(hint)
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(Color::new(if on { BUTTON_HOVER } else { BUTTON })))
        .on_tapped(move |_me, app: &mut App, cx| run(app, cx))
}

/// The panel closed: the keys go back to the CPC.
pub fn popup_closed(app: &mut App, id: PopupId, cx: &mut Cx) {
    if app.joystick.popup == Some(id) {
        app.joystick.popup = None;
        app.joystick.capturing = None;
        cx.focus(Some(app.screen));
    }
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
        assert_eq!(j.map("ControlLeft"), Some("JoystickFire1"));
        // Fire 1 moves to Space; Up gives the arrow away to Fire 2.
        j.assign(4, "Space");
        j.assign(5, "ArrowUp");
        assert_eq!(j.map("Space"), Some("JoystickFire1"));
        assert_eq!(j.map("ArrowUp"), Some("JoystickFire2"));
        assert_eq!(j.map("ControlLeft"), None);
        j.set_on(false);
        assert_eq!(j.map("Space"), None);
        let again = Joystick::load(Some(file.clone()));
        assert!(!again.on);
        assert_eq!(again.keys, j.keys);
        let _ = std::fs::remove_file(&file);
    }
}
