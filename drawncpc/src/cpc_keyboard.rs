//! The CPC 6128's keyboard drawn under its screen (shown or hidden from the top bar): every key
//! is clickable or touchable, the keys the CPC holds now light up, whatever pressed them. Shift and
//! CONTROL stay down for the next key (a finger cannot hold two keys at once), a second press lets
//! them go. It fits its width; on a phone-wide window (`COMPACT_BELOW`) the main block fills the
//! width with taller keys, and the function and cursor keys line up in a row of their own below it.

use crate::i18n::{tr, trf};
use drawnui::Detached;
use drawnui::prelude::*;

use crate::App;

/// One key is this many points wide in the layout; the keyboard is 18.5 keys by 5 rows.
const UNIT: f32 = 46.0;
const GAP: f32 = 4.0;
const PAD: f32 = 10.0;
pub const WIDTH: f32 = 18.5 * UNIT + 2.0 * PAD;
pub const HEIGHT: f32 = 5.0 * UNIT + 2.0 * PAD;
/// The tallest the keyboard gets, in points (a wide window does not make huge keys).
pub const MAX_HEIGHT: f32 = HEIGHT;
/// Below this window width (points) the keyboard takes its phone layout.
pub const COMPACT_BELOW: f32 = 640.0;
/// The phone layout's rows are this much taller than a key is wide.
const COMPACT_ROW: f32 = 1.66;
/// The phone layout: the main block (15 keys) over the row of function and cursor keys.
pub const COMPACT_WIDTH: f32 = 15.0 * UNIT + 2.0 * PAD;
pub const COMPACT_HEIGHT: f32 = 6.0 * UNIT * COMPACT_ROW + 2.0 * PAD;
/// The phone layout's last row, left to right.
const PAD_ROW: [&str; 15] = [
    "Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9", "NumpadPeriod", "ArrowLeft", "ArrowUp",
    "ArrowDown", "ArrowRight",
];

/// Where a key sits (in keys from the top-left) and its size, in the wide or the phone layout.
fn place(key: &Key, compact: bool) -> (f32, f32, f32, f32) {
    if !compact {
        return (key.x, key.y, key.w, key.h);
    }
    match PAD_ROW.iter().position(|k| *k == key.key) {
        Some(i) => (i as f32, 5.0 * COMPACT_ROW, 1.0, COMPACT_ROW),
        None => (key.x, key.y * COMPACT_ROW, key.w, key.h * COMPACT_ROW),
    }
}

const PANEL: u32 = 0xFF15171E;
const KEY: u32 = 0xFF2B3042;
const FUNCTION: u32 = 0xFF22365A;
const LIT: u32 = 0xFF3D6FD0;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;

/// A key: drawncpc-core's name, its legend, where it sits (in keys from the top-left) and its size.
struct Key {
    key: &'static str,
    legend: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const fn k(key: &'static str, legend: &'static str, x: f32, y: f32, w: f32) -> Key {
    Key { key, legend, x, y, w, h: 1.0 }
}

/// The CPC 6128's keys, row by row, then the function keys and the cursor keys at the right.
const KEYS: &[Key] = &[
    k("Escape", "ESC", 0.0, 0.0, 1.0),
    k("Key1", "", 1.0, 0.0, 1.0),
    k("Key2", "", 2.0, 0.0, 1.0),
    k("Key3", "", 3.0, 0.0, 1.0),
    k("Key4", "", 4.0, 0.0, 1.0),
    k("Key5", "", 5.0, 0.0, 1.0),
    k("Key6", "", 6.0, 0.0, 1.0),
    k("Key7", "", 7.0, 0.0, 1.0),
    k("Key8", "", 8.0, 0.0, 1.0),
    k("Key9", "", 9.0, 0.0, 1.0),
    k("Key0", "", 10.0, 0.0, 1.0),
    k("Minus", "", 11.0, 0.0, 1.0),
    k("Caret", "", 12.0, 0.0, 1.0),
    k("Clear", "CLR", 13.0, 0.0, 1.0),
    k("Delete", "DEL", 14.0, 0.0, 1.0),
    k("Tab", "TAB", 0.0, 1.0, 1.5),
    k("Q", "", 1.5, 1.0, 1.0),
    k("W", "", 2.5, 1.0, 1.0),
    k("E", "", 3.5, 1.0, 1.0),
    k("R", "", 4.5, 1.0, 1.0),
    k("T", "", 5.5, 1.0, 1.0),
    k("Y", "", 6.5, 1.0, 1.0),
    k("U", "", 7.5, 1.0, 1.0),
    k("I", "", 8.5, 1.0, 1.0),
    k("O", "", 9.5, 1.0, 1.0),
    k("P", "", 10.5, 1.0, 1.0),
    k("At", "", 11.5, 1.0, 1.0),
    k("BracketLeft", "", 12.5, 1.0, 1.0),
    // RETURN is an L, as on the 6128: its upper part (in the Q row) starts right after [, its
    // lower part (in the A row) after ]; its legend is low. `return_top` draws the upper part.
    Key { key: "Enter", legend: "RETURN", x: 13.75, y: 1.0, w: 1.25, h: 2.0 },
    k("CapsLock", "CAPS LOCK", 0.0, 2.0, 1.75),
    k("A", "", 1.75, 2.0, 1.0),
    k("S", "", 2.75, 2.0, 1.0),
    k("D", "", 3.75, 2.0, 1.0),
    k("F", "", 4.75, 2.0, 1.0),
    k("G", "", 5.75, 2.0, 1.0),
    k("H", "", 6.75, 2.0, 1.0),
    k("J", "", 7.75, 2.0, 1.0),
    k("K", "", 8.75, 2.0, 1.0),
    k("L", "", 9.75, 2.0, 1.0),
    k("Colon", "", 10.75, 2.0, 1.0),
    k("Semicolon", "", 11.75, 2.0, 1.0),
    k("BracketRight", "", 12.75, 2.0, 1.0),
    k("Shift", "SHIFT", 0.0, 3.0, 2.25),
    k("Z", "", 2.25, 3.0, 1.0),
    k("X", "", 3.25, 3.0, 1.0),
    k("C", "", 4.25, 3.0, 1.0),
    k("V", "", 5.25, 3.0, 1.0),
    k("B", "", 6.25, 3.0, 1.0),
    k("N", "", 7.25, 3.0, 1.0),
    k("M", "", 8.25, 3.0, 1.0),
    k("Comma", "", 9.25, 3.0, 1.0),
    k("Period", "", 10.25, 3.0, 1.0),
    k("Slash", "", 11.25, 3.0, 1.0),
    k("Backslash", "", 12.25, 3.0, 1.0),
    k("Shift", "SHIFT", 13.25, 3.0, 1.75),
    k("Control", "CONTROL", 0.0, 4.0, 2.25),
    k("Copy", "COPY", 2.25, 4.0, 1.75),
    k("Space", "", 4.0, 4.0, 8.0),
    k("NumpadEnter", "ENTER", 12.0, 4.0, 3.0),
    k("Numpad7", "f7", 15.5, 0.0, 1.0),
    k("Numpad8", "f8", 16.5, 0.0, 1.0),
    k("Numpad9", "f9", 17.5, 0.0, 1.0),
    k("Numpad4", "f4", 15.5, 1.0, 1.0),
    k("Numpad5", "f5", 16.5, 1.0, 1.0),
    k("Numpad6", "f6", 17.5, 1.0, 1.0),
    k("Numpad1", "f1", 15.5, 2.0, 1.0),
    k("Numpad2", "f2", 16.5, 2.0, 1.0),
    k("Numpad3", "f3", 17.5, 2.0, 1.0),
    k("Numpad0", "f0", 15.5, 3.0, 1.0),
    k("ArrowUp", "", 16.5, 3.0, 1.0),
    k("NumpadPeriod", ".", 17.5, 3.0, 1.0),
    k("ArrowLeft", "", 15.5, 4.0, 1.0),
    k("ArrowDown", "", 16.5, 4.0, 1.0),
    k("ArrowRight", "", 17.5, 4.0, 1.0),
];

/// What a finger or the mouse does on the drawn keyboard.
#[derive(Default)]
pub struct DrawnKeys {
    /// The key down under the pointer now.
    down: Option<&'static str>,
    /// The key under the mouse (its place in `KEYS`).
    hovered: Option<usize>,
    /// The phone layout shows (the window is narrower than `COMPACT_BELOW`).
    pub compact: bool,
    /// Shift and CONTROL pressed on the drawn keyboard: they stay down for the next key.
    latched: Vec<&'static str>,
}

fn is_modifier(key: &str) -> bool {
    matches!(key, "Shift" | "Control")
}

/// A cursor key's arrow, pointing up (turned for the others).
const ARROW: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M12 4l7 8h-4.5v8h-5v-8H5z'/></svg>";

/// How far a cursor key's arrow turns from pointing up.
fn arrow_turn(key: &str) -> Option<f32> {
    match key {
        "ArrowUp" => Some(0.0),
        "ArrowRight" => Some(90.0),
        "ArrowDown" => Some(180.0),
        "ArrowLeft" => Some(270.0),
        _ => None,
    }
}

/// The key's legend: its name, or the characters it types (Shift's above).
fn legend(key: &Key) -> (String, String) {
    if !key.legend.is_empty() {
        return (key.legend.to_owned(), String::new());
    }
    if key.key == "Space" || arrow_turn(key.key).is_some() {
        return (String::new(), String::new());
    }
    let plain = crate::typing::char_of(key.key, false).unwrap_or(' ');
    let shifted = crate::typing::char_of(key.key, true).unwrap_or(' ');
    if plain.is_ascii_alphabetic() {
        return (plain.to_ascii_uppercase().to_string(), String::new());
    }
    (plain.to_string(), shifted.to_string())
}

/// What screen readers call a key.
fn spoken(key: &Key) -> String {
    match key.key {
        "Space" => tr("Space").into(),
        "ArrowUp" => tr("Cursor up").into(),
        "ArrowDown" => tr("Cursor down").into(),
        "ArrowLeft" => tr("Cursor left").into(),
        "ArrowRight" => tr("Cursor right").into(),
        _ => {
            let (main, shifted) = legend(key);
            if shifted.is_empty() || shifted == " " { main } else { format!("{main} {shifted}") }
        }
    }
}

fn press(app: &mut App, cx: &mut Cx, key: &'static str) {
    // The physical keyboard stays the CPC's.
    cx.focus(Some(app.screen));
    if is_modifier(key) {
        if let Some(i) = app.drawn_keys.latched.iter().position(|k| *k == key) {
            app.drawn_keys.latched.remove(i);
            let_go_modifier(app, key);
        } else {
            app.drawn_keys.latched.push(key);
            if key == "Shift" {
                app.host_shift = true;
            } else {
                app.press(key);
            }
        }
        return;
    }
    if let Some(previous) = app.drawn_keys.down.replace(key) {
        app.release(previous);
    }
    app.press(key);
}

fn let_go_modifier(app: &mut App, key: &'static str) {
    if key == "Shift" {
        app.host_shift = false;
    } else {
        app.release(key);
    }
}

/// The pointer let go: the key goes up, and Shift and CONTROL held for it with it.
fn release(app: &mut App) {
    let Some(key) = app.drawn_keys.down.take() else { return };
    app.release(key);
    for modifier in std::mem::take(&mut app.drawn_keys.latched) {
        let_go_modifier(app, modifier);
    }
}

/// `color` a little lighter, for the key under the mouse.
fn lighter(color: u32) -> u32 {
    let mix = |shift: u32| {
        let c = (color >> shift) & 0xFF;
        (c + (255 - c) * 10 / 100) << shift
    };
    (color & 0xFF00_0000) | mix(16) | mix(8) | mix(0)
}

/// The face of key `name` at `x`, `y` (in keys), `w` by `h` keys: its color follows held and
/// hover, a press presses the CPC key. RETURN's upper part is a second face of the same key.
fn key_face(index: usize, name: &'static str, base: u32, (x, y, w, h): (f32, f32, f32, f32)) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(5)
        .margin((x * UNIT + PAD, y * UNIT + PAD, 0.0, 0.0))
        .width_request(w * UNIT - GAP)
        .height_request(h * UNIT - GAP)
        .background_color(Color::new(base))
        // The look follows both: held (lit) and under the mouse (a little lighter).
        .observe(move |me, app: &App| {
            let held = app.held.iter().any(|h| h.key == name && !h.released) || (name == "Shift" && app.drawn_keys.latched.contains(&"Shift"));
            let color = if held { LIT } else { base };
            me.set_background_color(Color::new(if app.drawn_keys.hovered == Some(index) { lighter(color) } else { color }));
        })
        .on_hovered(move |_me, app: &mut App, _cx, on| {
            if on {
                app.drawn_keys.hovered = Some(index);
            } else if app.drawn_keys.hovered == Some(index) {
                app.drawn_keys.hovered = None;
            }
        })
        .consume_gestures(move |_me, app: &mut App, cx, g| match g.kind {
            GestureKind::Down => {
                press(app, cx, name);
                true
            }
            GestureKind::Up => {
                release(app);
                true
            }
            GestureKind::Tapped => true,
            _ => false,
        })
}

/// RETURN's upper part, the width of the Q row's last place; screen readers read the key once.
fn return_top(index: usize, compact: bool) -> Build<SkiaShape> {
    let row = if compact { COMPACT_ROW } else { 1.0 };
    key_face(index, "Enter", KEY, (13.5, row, 1.5, row)).accessibility_role(Aria::PRESENTATION)
}

fn key_view(index: usize, key: &'static Key, compact: bool) -> Build<SkiaShape> {
    let (main, shifted) = legend(key);
    // The function keys and the cursor keys; ENTER is a key of the main block.
    let function = (key.key.starts_with("Numpad") && key.key != "NumpadEnter") || key.key.starts_with("Arrow");
    let base = if function { FUNCTION } else { KEY };
    let name = key.key;
    let words = main.len() > 2;
    let mut labels: Vec<Detached> = Vec::new();
    // The legends follow the CPC model (an AZERTY French 6128 shows A where the English one has Q).
    let follows = key.legend.is_empty() && arrow_turn(name).is_none() && name != "Space";
    if follows {
        let seen = std::cell::Cell::new(None);
        labels.push(
            SkiaLabel::new(shifted)
                .font_size(12)
                .text_color(Color::new(MUTED))
                .horizontal_options(LayoutOptions::Center)
                .accessibility_role(Aria::PRESENTATION)
                .observe(move |me, _app: &App| {
                    let model = crate::typing::model();
                    if seen.replace(Some(model)) != Some(model) {
                        let shifted = legend(key).1;
                        me.set_text(if shifted == " " { String::new() } else { shifted });
                    }
                })
                .into(),
        );
    }
    match arrow_turn(name) {
        Some(turn) => labels.push(SkiaSvg::from_string(ARROW).width_request(18).height_request(18).rotation(turn).tint_color(Color::new(TEXT)).accessibility_role(Aria::PRESENTATION).into()),
        None => {
            let seen = std::cell::Cell::new(None);
            labels.push(
                SkiaLabel::new(main)
                    .font_size(if words { 10 } else { 15 })
                    .text_color(Color::new(TEXT))
                    .horizontal_options(LayoutOptions::Center)
                    .accessibility_role(Aria::PRESENTATION)
                    .observe(move |me, _app: &App| {
                        let model = crate::typing::model();
                        if follows && seen.replace(Some(model)) != Some(model) {
                            me.set_text(legend(key).0);
                        }
                    })
                    .into(),
            )
        }
    }
    // RETURN's legend sits in its lower part.
    let legend = SkiaStack::new().spacing(0).horizontal_options(LayoutOptions::Center).children(labels);
    let row = if compact { COMPACT_ROW } else { 1.0 };
    let legend = if name == "Enter" { legend.vertical_options(LayoutOptions::End).margin((0.0, 0.0, 0.0, (UNIT * row - GAP) / 2.0 - 7.0)) } else { legend.vertical_options(LayoutOptions::Center) };
    key_face(index, name, base, place(key, compact))
        .accessibility_role(Aria::BUTTON)
        .accessibility_label(trf("{key} key", &[("key", &spoken(key))]))
        .observe(move |me, app: &App| {
            if follows {
                me.set_accessibility_label(trf("{key} key", &[("key", &spoken(key))]));
            }
            if is_modifier(name) {
                me.set_accessibility_is_pressed(Some(app.drawn_keys.latched.contains(&name)));
            }
        })
        // Enter or Space from the keyboard, or a screen reader's activation: a short press.
        .on_tapped(move |_me, app: &mut App, cx| {
            if cx.gesture().is_none() {
                press(app, cx, name);
                release(app);
            }
        })
        .children(legend)
}

/// One layout of the keyboard (wide or phone), fitted to the room it gets.
fn layout(compact: bool) -> Build<RescalingLayout> {
    let (width, height) = if compact { (COMPACT_WIDTH, COMPACT_HEIGHT) } else { (WIDTH, HEIGHT) };
    RescalingLayout::new(width, height)
        .fill()
        .observe(move |me, app: &App| me.set_is_visible(app.drawn_keys.compact == compact))
        .children(SkiaLayer::new().width_request(width).height_request(height).horizontal_options(LayoutOptions::Center).children(
            KEYS.iter()
                .enumerate()
                .flat_map(|(i, k)| {
                    let mut faces = Vec::new();
                    if k.key == "Enter" {
                        faces.push(Detached::from(return_top(i, compact)));
                    }
                    faces.push(Detached::from(key_view(i, k, compact)));
                    faces
                })
                .collect::<Vec<_>>(),
        ))
}

/// The keyboard: the wide layout or the phone one, as the window's width asks.
pub fn view(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new()
        .fill_x()
        .height_request(MAX_HEIGHT)
        .background_color(Color::new(PANEL))
        .accessibility_role(Aria::GROUP)
        .accessibility_label(tr("CPC keyboard"))
        .observe(|me, app: &App| me.set_is_visible(app.keymap.shown && !app.fullscreen))
        // A press that ends off its key still lets the key go.
        .consume_gestures(|_me, app: &mut App, _cx, g| {
            if matches!(g.kind, GestureKind::Up) {
                release(app);
            }
            false
        })
        .assign(&mut app.keyboard_view)
        .children((layout(false), layout(true)))
}

/// Whether a window `width` points wide takes the phone layout.
pub fn compact_for(width: f32) -> bool {
    width < COMPACT_BELOW
}

/// The keyboard's height for a window `width` points wide: its layout's proportions, the wide one
/// up to `MAX_HEIGHT`.
pub fn height_for(width: f32) -> f32 {
    if compact_for(width) { width * COMPACT_HEIGHT / COMPACT_WIDTH } else { (width * HEIGHT / WIDTH).min(MAX_HEIGHT) }
}

#[cfg(test)]
impl App {
    pub(crate) fn drawn_keys_latched(&self, key: &str) -> bool {
        self.drawn_keys.latched.contains(&key)
    }

    /// The key under the mouse, by its legend's CPC name.
    pub(crate) fn drawn_key_hovered(&self) -> Option<&'static str> {
        self.drawn_keys.hovered.map(|i| KEYS[i].key)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hover_lightens_a_key_by_a_tenth_towards_white() {
        assert_eq!(super::lighter(0xFF2B3042), 0xFF404454);
        assert_eq!(super::lighter(0xFFFFFFFF), 0xFFFFFFFF);
    }
}
