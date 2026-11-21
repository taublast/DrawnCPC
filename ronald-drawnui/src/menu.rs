//! The top bar's menus, as the DrawnUI Hello app's menu bar: File, Commands and Recent as titles on
//! a wide window, one hamburger menu holding all three on a narrow one. Mouse, keyboard (Alt alone
//! or F10 onto the bar, Alt + a first letter, arrows, Enter, Escape) and screen readers.

use drawnui::Detached;
use drawnui::prelude::*;

use crate::App;

pub const BUTTON_HOVER: u32 = 0xFF39405A;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const ACCENT: u32 = 0xFF6EA8FE;
const PANEL: u32 = 0xFF262B3B;
const EDGE: u32 = 0xFF3B4256;
const HIGHLIGHT: u32 = 0xFF343B52;
const SELECTED: u32 = 0xFF1E3A66;

/// Below this width (points) the bar shows the hamburger instead of the titles.
pub const NARROW: f32 = 500.0;

/// What a menu line does.
#[derive(Clone)]
pub enum Action {
    #[cfg(not(target_os = "emscripten"))]
    InsertDisk,
    Reset,
    #[cfg(not(target_os = "emscripten"))]
    Exit,
    /// Types the line into the CPC, then Enter.
    Type(String),
    /// Types what starts the disk in drive A.
    StartDisk,
    ClearRecent,
    ToggleJoystick,
    AssignJoystick,
    ToggleChipSound,
    ToggleDriveSound,
    TuneDriveSound,
    ToggleFreeze,
    HexEditor,
    Software,
    Debugger,
    Crtc,
    GateArray,
    Fdc,
    StepInto,
    StepOver,
    StepOut,
    Disassemble,
    Listing,
}

#[derive(Clone)]
enum Entry {
    /// `action` `None`: shown dimmed, does nothing. `checked` `Some`: a switch, read On / Off.
    Line { text: String, shortcut: &'static str, action: Option<Action>, checked: Option<bool> },
    Separator,
    /// A section's name in the hamburger menu.
    Header(&'static str),
}

fn line(text: &str, shortcut: &'static str, action: Action) -> Entry {
    Entry::Line { text: text.to_owned(), shortcut, action: Some(action), checked: None }
}

/// The titles of the bar and the letter that opens each with Alt.
/// Settings, then the monitor last, as WinAPE's Settings before Debug.
const TITLES: [(&str, &str); 6] = [("File", "KeyF"), ("Commands", "KeyC"), ("Recent", "KeyR"), ("Joystick", "KeyJ"), ("Sound", "KeyS"), ("Tools", "KeyT")];
/// The Joystick, Sound and Tools titles.
pub const JOYSTICK_MENU: usize = 3;
pub const SOUND_MENU: usize = 4;
pub const TOOLS_MENU: usize = 5;
/// `open` for the hamburger menu.
pub(crate) const HAMBURGER: usize = usize::MAX;

/// The lines of menu `index`, as the app is now.
fn entries(app: &App, index: usize) -> Vec<Entry> {
    match index {
        0 => {
            // Find software first, then a disk of one's own.
            let mut file = vec![line("From Internet…", "", Action::Software)];
            #[cfg(not(target_os = "emscripten"))]
            file.push(line("Insert disk…", "F3", Action::InsertDisk));
            file.push(line("Reset", "F5", Action::Reset));
            #[cfg(not(target_os = "emscripten"))]
            file.extend([Entry::Separator, line("Exit", "Alt+F4", Action::Exit)]);
            file
        }
        // Start disk first (it finds the right command), then what a CPC user types most, in the
        // order of a session: see the disk, start it (a BASIC program, or CP/M from a CP/M disk),
        // read, clear.
        1 => {
            let start = app.has_disk().then_some(Action::StartDisk);
            let mut commands = vec![Entry::Line { text: "Start disk".into(), shortcut: "F2", action: start, checked: None }, Entry::Separator];
            commands.extend([("Cat", "cat"), ("Run", "run"), ("|cpm", "|cpm"), ("List", "list"), ("Cls", "cls")].iter().map(|(text, typed)| line(text, "", Action::Type((*typed).into()))));
            commands
        }
        2 => {
            let mut recent: Vec<Entry> = app.recent.items.iter().map(|item| line(item, "", Action::Type(item.clone()))).collect();
            if recent.is_empty() {
                recent.push(Entry::Line { text: "No commands typed yet".into(), shortcut: "", action: None, checked: None });
            }
            recent.push(Entry::Separator);
            let clear = (!app.recent.items.is_empty()).then_some(Action::ClearRecent);
            recent.push(Entry::Line { text: "Clear recent".into(), shortcut: "", action: clear, checked: None });
            recent
        }
        // The switch, then which keys.
        JOYSTICK_MENU => vec![
            Entry::Line { text: "Use joystick".into(), shortcut: "F9", action: Some(Action::ToggleJoystick), checked: Some(app.joystick.on) },
            Entry::Separator,
            line("Assign keys…", "", Action::AssignJoystick),
        ],
        // Stop and step the CPC first; then the debugger, the memory, the code in it and the
        // program; the chips last (emulator and demo work).
        TOOLS_MENU => vec![
            Entry::Line { text: "Freeze".into(), shortcut: "F8", action: Some(Action::ToggleFreeze), checked: Some(app.tools.frozen) },
            Entry::Separator,
            line("Step into", "F7", Action::StepInto),
            line("Step over", "F6", Action::StepOver),
            line("Step out", "Shift+F7", Action::StepOut),
            Entry::Separator,
            line("Debugger…", "", Action::Debugger),
            line("Hex editor…", "", Action::HexEditor),
            line("Disassemble…", "", Action::Disassemble),
            line("Listing…", "", Action::Listing),
            Entry::Separator,
            line("CRTC…", "", Action::Crtc),
            line("Gate Array…", "", Action::GateArray),
            line("Disk controller…", "", Action::Fdc),
        ],
        // The two sounds, then fine-tuning the drive.
        _ => vec![
            Entry::Line { text: "CPC sound".into(), shortcut: "", action: Some(Action::ToggleChipSound), checked: Some(app.sound.chip_on) },
            Entry::Line { text: "Drive sound".into(), shortcut: "", action: Some(Action::ToggleDriveSound), checked: Some(app.sound.drive_on) },
            Entry::Separator,
            line("Tune drive sound…", "", Action::TuneDriveSound),
        ],
    }
}

/// The hamburger menu: the three menus one after the other, each under its name.
fn all_entries(app: &App) -> Vec<Entry> {
    let mut all = Vec::new();
    for (index, (title, _)) in TITLES.iter().enumerate() {
        if index > 0 {
            all.push(Entry::Separator);
        }
        all.push(Entry::Header(title));
        all.extend(entries(app, index));
    }
    all
}

#[derive(Default)]
pub struct MenuState {
    /// The menu of selected page text (Copy), while it is open.
    pub text_popup: Option<PopupId>,
    pub text_copy: Handle<SkiaShape>,
    pub titles: [Handle<SkiaShape>; 6],
    pub hamburger: Handle<SkiaShape>,
    /// The row of titles, the hamburger and the disk status: one set shows, by the window's width.
    pub bar: Handle<SkiaLayout>,
    pub status: Handle<SkiaLabel>,
    pub narrow: Option<bool>,
    /// The title under the mouse.
    hovered: Option<usize>,
    /// The open menu (`HAMBURGER` for the hamburger one), its popup and lines.
    pub(crate) open: Option<usize>,
    popup: Option<PopupId>,
    entries: Vec<Entry>,
    /// The lit line, as an index among the lines that act.
    pub(crate) highlighted: Option<usize>,
    /// The lines that act, for the screen readers' focus.
    pub(crate) items: Vec<Handle<SkiaShape>>,
    /// Enter or Space on a title: its menu opens with the first line lit.
    keyboard_open: bool,
    /// The title the keyboard is on with no menu open.
    pub(crate) bar_title: Option<usize>,
    /// The keyboard drives the menus: its place reads selected, a resting mouse moves nothing.
    keys: bool,
    pointer_at: Option<(f32, f32)>,
    pointer_moves: u32,
    keys_moves: u32,
    /// Where the keyboard was before the bar took it (the CPC screen).
    bar_return: Option<Option<ControlId>>,
    alt_alone: bool,
}

impl MenuState {
    fn mouse_takes_over(&self) -> bool {
        !self.keys || self.pointer_moves != self.keys_moves
    }

    fn keys_on(&mut self) {
        (self.keys, self.keys_moves) = (true, self.pointer_moves);
    }

    /// The lines that act: (entry index, action).
    fn usable(&self) -> Vec<(usize, Action)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e {
                Entry::Line { action: Some(action), .. } => Some((i, action.clone())),
                _ => None,
            })
            .collect()
    }
}

/// Every mouse button taps; menus act on the primary one. Keyboard and touch are primary.
fn primary(cx: &Cx) -> bool {
    cx.gesture().is_none_or(|gesture| gesture.button == MouseButton::Left)
}

/// Menus drawn on the CPU: on Windows their window has per-pixel alpha (round corners).
fn menu_window() -> PopupWindowOptions {
    PopupWindowOptions { cpu: true, ..Default::default() }
}

/// Counts real mouse moves: a real move takes the menus back from the keyboard.
pub fn note_pointer(app: &mut App, g: &Gesture) -> bool {
    let state = &mut app.menu;
    if g.kind == GestureKind::Pointer && state.pointer_at != Some((g.location.x, g.location.y)) {
        state.pointer_at = Some((g.location.x, g.location.y));
        state.pointer_moves = state.pointer_moves.wrapping_add(1);
    }
    false
}

/// The titles of a wide bar.
pub fn titles(app: &mut App) -> Build<SkiaLayout> {
    SkiaRow::new()
        .spacing(2)
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::MENU_BAR)
        .accessibility_label("Menu bar")
        .assign(&mut app.menu.bar)
        .children((0..TITLES.len()).map(|i| title(i, &mut app.menu.titles[i])).collect::<Vec<_>>())
}

const HAMBURGER_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M3 6h18v2H3zm0 5h18v2H3zm0 5h18v2H3z'/></svg>";

/// The hamburger button of a narrow bar.
pub fn hamburger(app: &mut App) -> Build<SkiaShape> {
    SkiaShape::new()
        .width_request(36)
        .height_request(36)
        .corner_radius(6)
        .stroke_width(1)
        .vertical_options(LayoutOptions::Center)
        .is_visible(false)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label("Menu")
        .tooltip("Menu")
        .observe(|me, app: &App| {
            let open = app.menu.open == Some(HAMBURGER);
            me.set_background_color(match () {
                _ if open => Color::new(SELECTED),
                _ if app.menu.hovered == Some(HAMBURGER) => Color::new(BUTTON_HOVER),
                _ => Color::TRANSPARENT,
            });
            me.set_stroke_color(if open { Color::new(ACCENT) } else { Color::TRANSPARENT });
            me.set_accessibility_is_expanded(Some(open));
        })
        .on_hovered(|_me, app: &mut App, _cx, on| {
            app.menu.hovered = if on { Some(HAMBURGER) } else { None };
        })
        .on_tapped(|_me, app: &mut App, cx| {
            if !primary(cx) {
                return;
            }
            let keyboard = std::mem::take(&mut app.menu.keyboard_open) || cx.gesture().is_none();
            app.menu.keys = keyboard;
            if app.menu.open == Some(HAMBURGER) {
                leave_bar(app, cx);
            } else {
                open_menu(app, cx, HAMBURGER, keyboard);
            }
        })
        .on_key_down(|_me, app: &mut App, _cx, event| {
            app.menu.keyboard_open = matches!(event.key, "Enter" | "NumpadEnter" | "Space");
            false
        })
        .assign(&mut app.menu.hamburger)
        .children(
            SkiaSvg::from_string(HAMBURGER_ICON)
                .width_request(20)
                .height_request(20)
                .tint_color(Color::new(TEXT))
                .horizontal_options(LayoutOptions::Center)
                .vertical_options(LayoutOptions::Center),
        )
}

/// Where a menu's panel opens: under its title, or the hamburger on a narrow window.
pub fn panel_anchor(app: &App, menu: usize) -> ControlId {
    if app.menu.narrow == Some(true) { app.menu.hamburger.into() } else { app.menu.titles[menu].into() }
}

/// The window crossed `NARROW`: the titles or the hamburger show; an open menu closes.
pub fn set_narrow(app: &mut App, cx: &mut Cx, narrow: bool) {
    if app.menu.narrow == Some(narrow) {
        return;
    }
    let first = app.menu.narrow.is_none();
    app.menu.narrow = Some(narrow);
    if !first {
        leave_bar(app, cx);
    }
    if let Some(mut bar) = cx.get_mut(app.menu.bar) {
        bar.set_is_visible(!narrow);
    }
    if let Some(mut status) = cx.get_mut(app.menu.status) {
        status.set_is_visible(!narrow);
    }
    if let Some(mut button) = cx.get_mut(app.menu.hamburger) {
        button.set_is_visible(narrow);
    }
}

/// A title of the bar: a click opens its menu; while one is open, the mouse over another title
/// opens that one. Its first letter is underlined (Alt + it opens the menu).
fn title(index: usize, handle: &mut Handle<SkiaShape>) -> Build<SkiaShape> {
    let text = TITLES[index].0;
    SkiaShape::new()
        .corner_radius(6)
        .padding((12, 6))
        .stroke_width(1)
        .accessibility_role(Aria::MENU_ITEM)
        .accessibility_can_interact(Some(true))
        .accessibility_label(text)
        .observe(move |me, app: &App| {
            let state = &app.menu;
            let open = state.open == Some(index);
            let selected = open || state.bar_title == Some(index);
            let hover = !selected && !state.keys && state.hovered == Some(index);
            me.set_background_color(match () {
                _ if selected => Color::new(SELECTED),
                _ if hover => Color::new(BUTTON_HOVER),
                _ => Color::TRANSPARENT,
            });
            me.set_stroke_color(if selected { Color::new(ACCENT) } else { Color::TRANSPARENT });
            me.set_accessibility_is_expanded(Some(open));
        })
        .on_hovered(move |_me, app: &mut App, cx, on| {
            if on {
                app.menu.hovered = Some(index);
                if app.menu.mouse_takes_over() && app.menu.open.is_some_and(|open| open != index && open != HAMBURGER) {
                    app.menu.keys = false;
                    open_menu(app, cx, index, false);
                }
            } else if app.menu.hovered == Some(index) {
                app.menu.hovered = None;
            }
        })
        .on_tapped(move |_me, app: &mut App, cx| {
            if !primary(cx) {
                return;
            }
            let keyboard = std::mem::take(&mut app.menu.keyboard_open) || cx.gesture().is_none();
            app.menu.keys = keyboard;
            if app.menu.open == Some(index) {
                leave_bar(app, cx);
            } else {
                open_menu(app, cx, index, keyboard);
            }
        })
        .on_key_down(|_me, app: &mut App, _cx, event| {
            app.menu.keyboard_open = matches!(event.key, "Enter" | "NumpadEnter" | "Space");
            false
        })
        .assign(handle)
        .children(
            SkiaLabel::new("")
                .font_size(14)
                .text_color(Color::new(TEXT))
                .accessibility_role(Aria::PRESENTATION)
                .spans((TextSpan::new(&text[..1]).underline(true), TextSpan::new(&text[1..]))),
        )
}

/// Opens menu `index` (or the hamburger one) under its button; `keyboard`: its first line is lit.
fn open_menu(app: &mut App, cx: &mut Cx, index: usize, keyboard: bool) {
    if let Some(popup) = app.menu.popup.take() {
        cx.close_popup_window(popup);
    }
    let (entries, label, anchor) = match index {
        HAMBURGER => (all_entries(app), "Menu", app.menu.hamburger),
        _ => (entries(app, index), TITLES[index].0, app.menu.titles[index]),
    };
    let mut items: Vec<Handle<SkiaShape>> = Vec::new();
    let mut lines: Vec<Detached> = Vec::new();
    for entry in &entries {
        lines.push(match entry {
            Entry::Separator => Detached::from(SkiaShape::new().height_request(1).fill_x().background_color(Color::new(EDGE)).margin((8, 4))),
            Entry::Header(text) => Detached::from(
                SkiaLabel::new(*text)
                    .font_size(11)
                    .font_attributes(FontAttributes::Bold)
                    .text_transform(TextTransform::Uppercase)
                    .text_color(Color::new(ACCENT))
                    .margin((12, 6, 12, 2))
                    .accessibility_role(Aria::HEADING),
            ),
            Entry::Line { text, shortcut, action: Some(_), checked } => {
                let mut handle = Handle::default();
                let line = menu_line(text, shortcut, *checked, items.len()).assign(&mut handle);
                items.push(handle);
                Detached::from(line)
            }
            Entry::Line { text, action: None, .. } => Detached::from(dimmed_line(text)),
        });
    }
    let content = SkiaShape::new()
        .corner_radius(8)
        .background_color(Color::new(PANEL))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1.5)
        .width_request(260)
        .padding(4)
        .accessibility_role(Aria::MENU)
        .accessibility_label(label)
        .keyboard_wrap(true)
        .consume_gestures(|_me, app: &mut App, _cx, g| note_pointer(app, g))
        .children(SkiaStack::new().spacing(0).children(lines));
    app.menu.popup = Some(cx.open_popup_window(content, anchor, menu_window()));
    // The keys leave the CPC while a menu is open, also one opened with the mouse: Escape closes
    // it instead of reaching the CPC. Closing gives them back (`leave_bar`).
    if cx.focused() == Some(app.screen.into()) {
        cx.focus(None::<ControlId>);
    }
    (app.menu.open, app.menu.bar_title, app.menu.entries, app.menu.items) = (Some(index), None, entries, items);
    (app.menu.highlighted, app.menu.keyboard_open) = (None, false);
    if keyboard {
        light(app, cx, Some(0));
    }
}

/// The keyboard lights line `line` of the open menu; screen readers follow it.
fn light(app: &mut App, cx: &mut Cx, line: Option<usize>) {
    app.menu.highlighted = line;
    if let Some(item) = line.and_then(|l| app.menu.items.get(l).copied()) {
        cx.set_accessibility_focus(item);
    }
}

/// The line the arrow `key` moves to from `from`, round past either end; Home and End the ends.
fn step(count: usize, from: Option<usize>, key: &str) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (key, from) {
        ("Home", _) | ("ArrowDown", None) => 0,
        ("End", _) | ("ArrowUp", None) => last,
        ("ArrowDown", Some(f)) => if f >= last { 0 } else { f + 1 },
        (_, Some(f)) => if f == 0 { last } else { f - 1 },
        _ => 0,
    })
}

/// A line that acts: its text, its shortcut at the right. Lit by the keyboard: the selected look;
/// under the mouse: the hover look.
fn menu_line(text: &str, shortcut: &'static str, checked: Option<bool>, line: usize) -> Build<SkiaShape> {
    let right = match (checked, shortcut) {
        (Some(on), "") => (if on { "On" } else { "Off" }).to_owned(),
        (Some(on), key) => format!("{}  ·  {key}", if on { "On" } else { "Off" }),
        (None, key) => key.to_owned(),
    };
    SkiaShape::new()
        .corner_radius(6)
        .fill_x()
        .padding((12, 7))
        .stroke_width(1)
        .accessibility_role(if checked.is_some() { Aria::MENU_ITEM_CHECKBOX } else { Aria::MENU_ITEM })
        .accessibility_is_pressed(checked)
        .accessibility_can_interact(Some(true))
        .accessibility_label(text)
        .observe(move |me, app: &App| {
            let lit = app.menu.highlighted == Some(line);
            let selected = lit && app.menu.keys;
            me.set_background_color(match () {
                _ if selected => Color::new(SELECTED),
                _ if lit => Color::new(HIGHLIGHT),
                _ => Color::TRANSPARENT,
            });
            me.set_stroke_color(if selected { Color::new(ACCENT) } else { Color::TRANSPARENT });
        })
        .on_hovered(move |_me, app: &mut App, _cx, on| {
            if on && app.menu.mouse_takes_over() {
                app.menu.keys = false;
                app.menu.highlighted = Some(line);
            }
        })
        .on_tapped(move |_me, app: &mut App, cx| {
            if primary(cx) {
                run_line(app, cx, line);
            }
        })
        .children((
            SkiaLabel::new(text).font_size(14).text_color(Color::new(TEXT)).max_lines(1).margin((0, 0, 56, 0)).accessibility_role(Aria::PRESENTATION),
            SkiaLabel::new(right).font_size(13).text_color(Color::new(MUTED)).horizontal_options(LayoutOptions::End).accessibility_role(Aria::PRESENTATION),
        ))
}

/// A line that does nothing now, read as unavailable.
fn dimmed_line(text: &str) -> Build<SkiaShape> {
    SkiaShape::new()
        .fill_x()
        .padding((12, 7))
        .accessibility_role(Aria::MENU_ITEM)
        .accessibility_can_interact(Some(false))
        .accessibility_label(text)
        .children(SkiaLabel::new(text).font_size(14).text_color(Color::new(MUTED)).opacity(0.6).accessibility_role(Aria::PRESENTATION))
}

fn close_menu(app: &mut App, cx: &mut Cx) {
    if let Some(popup) = app.menu.popup.take() {
        cx.close_popup_window(popup);
    }
    (app.menu.open, app.menu.highlighted) = (None, None);
    app.menu.items.clear();
}

/// The keyboard comes to the bar (the first title, or the hamburger), remembering where it was.
fn enter_bar(app: &mut App, cx: &mut Cx) {
    if app.menu.bar_return.is_none() {
        app.menu.bar_return = Some(cx.focused());
        let first = if app.menu.narrow == Some(true) { app.menu.hamburger } else { app.menu.titles[0] };
        cx.focus(Some(first));
    }
    app.menu.keys_on();
}

/// The bar lets go: the menu closed, the keyboard back on the CPC screen.
pub fn leave_bar(app: &mut App, cx: &mut Cx) {
    close_menu(app, cx);
    (app.menu.bar_title, app.menu.keys, app.menu.keyboard_open) = (None, false, false);
    app.menu.bar_return = None;
    cx.focus(Some(app.screen));
}

fn light_title(app: &mut App, cx: &mut Cx, index: usize) {
    app.menu.bar_title = Some(index);
    cx.set_accessibility_focus(app.menu.titles[index]);
}

/// Runs usable line `line` of the open menu.
fn run_line(app: &mut App, cx: &mut Cx, line: usize) {
    if let Some((_, action)) = app.menu.usable().get(line).cloned() {
        leave_bar(app, cx);
        crate::run_action(app, cx, action);
    }
}

/// A popup closed for any reason (a click outside, Escape, the window losing the keyboard).
pub fn popup_closed(app: &mut App, id: PopupId, cx: &mut Cx) {
    if app.menu.popup == Some(id) {
        app.menu.popup = None;
        leave_bar(app, cx);
    }
    if app.menu.text_popup == Some(id) {
        app.menu.text_popup = None;
    }
}

/// The menu of selected text on a page, where the right click was (or at the text, from the Menu
/// key): Copy puts the selection on the clipboard, as Ctrl+C does.
pub fn open_copy_menu(app: &mut App, cx: &mut Cx, menu: &ContextMenu, label: ControlId) {
    if let Some(open) = app.menu.text_popup.take() {
        cx.close_popup_window(open);
    }
    let mut copy = Handle::<SkiaShape>::default();
    let line = SkiaShape::new()
        .corner_radius(6)
        .fill_x()
        .padding((12, 7))
        .stroke_width(1)
        .accessibility_role(Aria::MENU_ITEM)
        .accessibility_can_interact(Some(true))
        .accessibility_label("Copy")
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(HIGHLIGHT) } else { Color::TRANSPARENT }))
        .on_tapped(move |_me, app: &mut App, cx| {
            let page = cx.selected_text();
            let text = if page.is_empty() { cx.find::<SkiaLabel>(label).map(|l| l.selected_text()).unwrap_or_default() } else { page };
            cx.set_clipboard(text);
            if let Some(open) = app.menu.text_popup.take() {
                cx.close_popup_window(open);
            }
        })
        .children((
            SkiaLabel::new("Copy").font_size(14).text_color(Color::new(TEXT)).max_lines(1).accessibility_role(Aria::PRESENTATION),
            SkiaLabel::new("Ctrl+C").font_size(13).text_color(Color::new(MUTED)).horizontal_options(LayoutOptions::End).accessibility_role(Aria::PRESENTATION),
        ))
        .assign(&mut copy);
    let panel = SkiaShape::new()
        .corner_radius(8)
        .background_color(Color::new(PANEL))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1.5)
        .width_request(180)
        .padding(4)
        .accessibility_role(Aria::MENU)
        .accessibility_label("Text")
        .children(SkiaStack::new().spacing(0).children((line,)));
    app.menu.text_popup = Some(cx.open_popup_window(panel, menu.location, menu_window()));
    app.menu.text_copy = copy;
    // From the keyboard, the keyboard goes to Copy (once the window has its layout).
    if menu.source == ContextMenuSource::Keyboard {
        cx.postpone_before_draw(move |_app: &mut App, cx| cx.focus(Some(copy)));
    }
}

/// The menus' keys, before the app's others. Alt alone or F10 put the keyboard on the bar (or give
/// it back); Alt + a first letter opens that menu. On the bar: Left and Right go round the titles,
/// Down, Enter or Space open one. In a menu: Up, Down, Home and End move round its lines, Left and
/// Right open the menu before or after, Enter or Space run the line, Escape closes the menu and
/// leaves the keyboard on its title. F2, F3, F5, F8 and F9 work with the menus closed. True = used.
pub fn key(app: &mut App, event: &KeyEvent, cx: &mut Cx) -> bool {
    let modifiers = event.modifiers();
    let alt = matches!(event.key, "AltLeft" | "AltRight");
    let narrow = app.menu.narrow == Some(true);
    if event.kind == KeyKind::Up {
        if !alt || !std::mem::take(&mut app.menu.alt_alone) {
            return false;
        }
        toggle_bar(app, cx, narrow);
        return true;
    }
    if event.kind != KeyKind::Down {
        return false;
    }
    if event.handled && matches!(event.key, "Enter" | "NumpadEnter" | "Space") {
        return false;
    }
    if event.key == "Escape"
        && event.handled
        && let Some(open) = app.menu.open
    {
        if open == HAMBURGER {
            leave_bar(app, cx);
        } else {
            enter_bar(app, cx);
            close_menu(app, cx);
            light_title(app, cx, open);
        }
        return true;
    }
    app.menu.alt_alone = alt && !modifiers.ctrl && !modifiers.shift && !modifiers.meta;
    if event.key == "F10" && !modifiers.shift {
        toggle_bar(app, cx, narrow);
        return true;
    }
    if modifiers.alt && !modifiers.ctrl {
        let Some(index) = TITLES.iter().position(|(_, k)| *k == event.key) else { return false };
        enter_bar(app, cx);
        open_menu(app, cx, if narrow { HAMBURGER } else { index }, true);
        return true;
    }
    let n = TITLES.len();
    let open = app.menu.open.filter(|_| app.menu.popup.is_some_and(|p| cx.is_popup_window_open(p)));
    let Some(open) = open else {
        let Some(t) = app.menu.bar_title else { return shortcut(app, cx, event.key) };
        match event.key {
            "ArrowLeft" => light_title(app, cx, (t + n - 1) % n),
            "ArrowRight" => light_title(app, cx, (t + 1) % n),
            "ArrowDown" | "Enter" | "NumpadEnter" | "Space" => open_menu(app, cx, t, true),
            "Escape" => leave_bar(app, cx),
            _ => return false,
        }
        return true;
    };
    if !matches!(event.key, "ArrowDown" | "ArrowUp" | "Home" | "End" | "ArrowLeft" | "ArrowRight" | "Enter" | "NumpadEnter" | "Space" | "Escape") {
        return shortcut(app, cx, event.key);
    }
    enter_bar(app, cx);
    match event.key {
        "ArrowRight" if open != HAMBURGER => open_menu(app, cx, (open + 1) % n, true),
        "ArrowLeft" if open != HAMBURGER => open_menu(app, cx, (open + n - 1) % n, true),
        "ArrowRight" | "ArrowLeft" => {}
        "Enter" | "NumpadEnter" | "Space" => {
            if let Some(line) = app.menu.highlighted {
                run_line(app, cx, line);
            }
        }
        "Escape" if open == HAMBURGER => leave_bar(app, cx),
        "Escape" => {
            close_menu(app, cx);
            light_title(app, cx, open);
        }
        key => {
            let to = step(app.menu.items.len(), app.menu.highlighted, key);
            light(app, cx, to);
        }
    }
    true
}

/// Alt alone or F10: onto the bar (the first title lit, or the hamburger menu open), or back off it.
fn toggle_bar(app: &mut App, cx: &mut Cx, narrow: bool) {
    if app.menu.open.is_some() || app.menu.bar_title.is_some() {
        leave_bar(app, cx);
    } else if narrow {
        enter_bar(app, cx);
        open_menu(app, cx, HAMBURGER, true);
    } else {
        enter_bar(app, cx);
        light_title(app, cx, 0);
    }
}

/// F2, F3, F5, F8 and F9, menus open or closed.
fn shortcut(app: &mut App, cx: &mut Cx, key: &str) -> bool {
    let action = match key {
        #[cfg(not(target_os = "emscripten"))]
        "F3" => Action::InsertDisk,
        "F2" => Action::StartDisk,
        "F5" => Action::Reset,
        "F8" => Action::ToggleFreeze,
        "F9" => Action::ToggleJoystick,
        _ => return false,
    };
    leave_bar(app, cx);
    crate::run_action(app, cx, action);
    true
}
