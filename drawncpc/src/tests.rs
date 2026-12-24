//! The top bar's menus, headless: mouse and keyboard, wide and narrow, the recent lines, and the
//! keyboard going back to the CPC after every menu.

use drawnui::App as _;
use drawnui::prelude::*;
use drawnui::testing::Headless;

use crate::App;
use crate::menu::HAMBURGER;

pub(crate) fn host(width: i32, height: i32) -> Headless<App> {
    let mut h = Headless::new(crate::ui(None, None, None), width, height, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 2000.0);
    h
}

pub(crate) fn run_ms(h: &mut Headless<App>, ms: f64) {
    for _ in 0..(ms / 20.0) as usize {
        h.frame_after(20.0);
    }
}

pub(crate) fn click(h: &mut Headless<App>, id: impl Into<ControlId>) {
    let r = h.rect(id.into());
    assert!(!r.is_empty(), "nothing to click: not laid out");
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Down, r.center_x(), r.center_y(), t);
    h.ui.pointer(drawnui::PointerKind::Up, r.center_x(), r.center_y(), t + 50.0);
    run_ms(h, 40.0);
}

/// DRAWNCPC_SHOTS=<folder>: saves `name`.png there, to look at the menus.
pub(crate) fn shot(h: &mut Headless<App>, name: &str) {
    if let Ok(folder) = std::env::var("DRAWNCPC_SHOTS") {
        h.save_png(&format!("{folder}/{name}.png"));
    }
}

pub(crate) fn shown(h: &Headless<App>, id: impl Into<ControlId>) -> bool {
    h.ui.tree.base(id).is_some_and(|b| b.p.is_visible)
}

/// Opens menu `title` with the mouse and clicks its line `text`.
pub(crate) fn menu_line(h: &mut Headless<App>, title: usize, text: &str) {
    // A narrow window has the hamburger, holding every menu.
    let opener: ControlId = if h.ui.state.menu.narrow == Some(true) { h.ui.state.menu.hamburger.into() } else { h.ui.state.menu.titles[title].into() };
    click(h, opener);
    let line = h.ui.state.menu.action_lines().iter().position(|t| t == text).unwrap_or_else(|| panic!("no line {text}"));
    click(h, h.ui.state.menu.items[line]);
    run_ms(h, 100.0);
}

pub(crate) fn key(h: &mut Headless<App>, code: &str) -> bool {
    let used = h.key_down(code, Modifiers::default());
    h.key_up(code, Modifiers::default());
    run_ms(h, 100.0);
    used
}

/// Yellow (the CPC's text) pixels on the CPC screen, on a 4 px grid.
fn yellow(h: &mut Headless<App>) -> usize {
    let r = h.rect(h.ui.state.screen);
    let mut count = 0;
    for y in (r.top as i32..r.bottom as i32).step_by(4) {
        for x in (r.left as i32..r.right as i32).step_by(4) {
            let c = h.pixel(x, y);
            if c.r() > 200 && c.g() > 200 && c.b() < 100 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn a_menu_opened_with_the_mouse_closes_when_the_mouse_leaves_it() {
    let mut h = host(1280, 800);
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::COMMANDS_MENU));
    // Over one of its lines: it stays.
    let line = h.rect(h.ui.state.menu.items[0]);
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Hover, line.center_x(), line.center_y(), t);
    run_ms(&mut h, 800.0);
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::COMMANDS_MENU), "closed with the mouse on it");
    // Over the CPC screen: it closes.
    let screen = h.rect(h.ui.state.screen);
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Hover, screen.center_x(), screen.bottom - 20.0, t);
    run_ms(&mut h, 800.0);
    assert_eq!(h.ui.state.menu.open, None, "stayed open with the mouse away");
}

#[test]
fn commands_cls_by_mouse_clears_the_screen_and_the_keyboard_comes_back() {
    let mut h = host(1280, 800);
    let before = yellow(&mut h);
    assert!(before > 200, "no boot text to clear: {before}");
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::COMMANDS_MENU));
    shot(&mut h, "commands");
    // Reset, Screenshot, Joystick, Fullscreen, Pixel smoothing, Curved screen, then Cat, Run, |cpm, List, Cls.
    let cls = h.ui.state.menu.items[10];
    click(&mut h, cls);
    assert_eq!(h.ui.state.menu.open, None);
    run_ms(&mut h, 1500.0);
    let after = yellow(&mut h);
    assert!(after < before / 5, "CLS did not clear the screen: {before} -> {after}");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn a_typed_line_shows_in_recent_and_runs_again_from_there() {
    let mut h = host(1280, 800);
    for code in ["KeyC", "KeyL", "KeyS", "Enter"] {
        assert!(key(&mut h, code));
    }
    assert_eq!(h.ui.state.recent.items, ["cls"]);
    let recent = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, recent);
    shot(&mut h, "recent");
    // Reset, Screenshot, Joystick, Fullscreen, Pixel smoothing, Curved screen, the five macros, the
    // typed line, then Clear typed lines.
    assert_eq!(h.ui.state.menu.items.len(), 13);
    let line = h.ui.state.menu.items[10];
    click(&mut h, line);
    run_ms(&mut h, 600.0);
    assert!(h.ui.state.typer.is_idle(), "the recent line was not typed");
    assert_eq!(h.ui.state.recent.items, ["cls"]);
}

#[test]
fn every_key_is_the_cpcs_and_a_menu_opened_with_the_mouse_takes_the_arrows() {
    let mut h = host(1280, 800);
    // The CPC's text before any menu covers part of it.
    let before = yellow(&mut h);
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    key(&mut h, "ArrowDown");
    shot(&mut h, "keyboard");
    // Tools' lines: Reset, Screenshot, Joystick, Fullscreen, Pixel smoothing, Curved screen, Cat, Run,
    // |cpm, List, Cls.
    for _ in 0..10 {
        key(&mut h, "ArrowDown");
    }
    assert_eq!(h.ui.state.menu.highlighted, Some(10));
    key(&mut h, "Enter");
    assert_eq!(h.ui.state.menu.open, None);
    run_ms(&mut h, 1500.0);
    assert!(yellow(&mut h) < before / 5, "Cls from the keyboard did not clear the screen");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
    // The app's keys are the menu bar's (F10) and the screenshot's (Alt+S): F1 to F9 are the CPC's f1 to f9, Alt is COPY.
    key(&mut h, "AltLeft");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None), "Alt opened the menus");
    for code in ["F1", "F2", "F5", "F8", "F9"] {
        assert!(key(&mut h, code), "{code} did not reach the CPC");
        assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None), "{code} opened the menus");
    }
    assert!(h.ui.state.joystick.on, "F9 switched the joystick");
}

#[test]
fn escape_leaves_the_menus_and_the_cpc_gets_its_keys_again() {
    let mut h = host(1280, 800);
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    assert!(h.ui.state.menu.open.is_some());
    key(&mut h, "Escape");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None));
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn a_narrow_window_shows_the_hamburger_with_every_menu() {
    let mut h = host(480, 700);
    assert!(!shown(&h, h.ui.state.menu.bar), "the titles show on a narrow window");
    assert!(shown(&h, h.ui.state.menu.hamburger));
    let hamburger = h.ui.state.menu.hamburger;
    click(&mut h, hamburger);
    assert_eq!(h.ui.state.menu.open, Some(HAMBURGER));
    shot(&mut h, "hamburger");
    // File's lines, the four commands, Clear recent (dimmed while empty: not counted).
    assert!(h.ui.state.menu.items.len() >= 5, "{} lines", h.ui.state.menu.items.len());
    // Wider again: the titles are back, the menu closed.
    h.resize(1280, 800);
    run_ms(&mut h, 100.0);
    assert_eq!(h.ui.state.menu.open, None);
    assert!(shown(&h, h.ui.state.menu.bar));
    assert!(!shown(&h, h.ui.state.menu.hamburger));
}

#[test]
fn the_drive_led_lights_while_cat_reads_the_disk_and_goes_dim_after() {
    let mut h = host(1280, 800);
    assert!(!h.ui.state.led_lit);
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    let cat = h.ui.state.menu.items[0];
    click(&mut h, cat);
    let mut lit_frames = 0;
    for _ in 0..200 {
        h.frame_after(20.0);
        if h.ui.state.led_lit {
            lit_frames += 1;
            if lit_frames == 1 {
                shot(&mut h, "led");
            }
        }
    }
    assert!(lit_frames > 0, "the LED never lit while CAT ran");
    // The empty drive gives up: the LED goes back to its dim glow.
    for _ in 0..500 {
        h.frame_after(20.0);
    }
    assert!(!h.ui.state.led_lit, "the LED stayed lit");
}

fn sound_host() -> Headless<App> {
    let audio = drawnui_audio::Audio::null(48_000, 1);
    let mut h = Headless::new(crate::ui(None, None, Some(audio)), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 2000.0);
    h
}

/// Mean square of what the speakers would play for the next `ms`, emulating meanwhile.
fn heard(h: &mut Headless<App>, ms: f64) -> f32 {
    let mut sum = 0.0;
    let mut n = 0;
    for _ in 0..(ms / 20.0) as usize {
        h.frame_after(20.0);
        for s in h.ui.state.sound.audio().unwrap().render(960) {
            sum += s * s;
            n += 1;
        }
    }
    sum / n as f32
}

#[test]
fn a_basic_sound_command_reaches_the_speakers() {
    let mut h = sound_host();
    let quiet = heard(&mut h, 200.0);
    h.ui.state.typer.type_line("sound 1,284,100,15");
    let tone = heard(&mut h, 2500.0);
    assert!(tone > quiet + 1e-4, "no CPC tone: {quiet} -> {tone}");
}

#[test]
fn play_test_makes_the_drive_audible_and_it_stops_after() {
    let mut h = sound_host();
    let quiet = heard(&mut h, 200.0);
    h.ui.state.drive_test = Some(0.0);
    let drive = heard(&mut h, 2000.0);
    assert!(drive > quiet + 1e-4, "the drive made no sound: {quiet} -> {drive}");
    heard(&mut h, 3000.0);
    assert!(heard(&mut h, 500.0) < drive / 50.0, "the drive kept sounding");
}


/// Opens Settings from File and shows `section`.
fn open_settings(h: &mut Headless<App>, section: crate::settings::Section) {
    menu_line(h, crate::menu::FILE_MENU, "Settings");
    run_ms(h, 400.0);
    assert_eq!(h.ui.state.tools.route, "settings", "File > Settings did not open Settings");
    h.ui.state.settings.section = section;
    run_ms(h, 100.0);
}

fn key_button(h: &Headless<App>, setting: crate::settings::KeySetting) -> Handle<SkiaButton> {
    h.ui.state.settings.key_buttons.iter().find(|(s, _)| *s == setting).map(|(_, b)| *b).expect("no button for that setting")
}

fn switch(h: &Headless<App>, name: &str) -> Handle<SkiaSwitch> {
    h.ui.state.settings.switches.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).expect("no such switch")
}

/// Clicks the key button of `setting`, then presses `code`.
fn assign_key(h: &mut Headless<App>, setting: crate::settings::KeySetting, code: &'static str) {
    let button = key_button(h, setting);
    click(h, button);
    h.ui.key(KeyKind::Down, code, "", Modifiers::default(), false);
    h.ui.key(KeyKind::Up, code, "", Modifiers::default(), false);
    run_ms(h, 60.0);
}

fn held(h: &Headless<App>, key: &str) -> bool {
    h.ui.state.held.iter().any(|held| held.key == key)
}

#[test]
fn settings_sound_switches_and_the_tuning_panel() {
    let mut h = sound_host();
    open_settings(&mut h, crate::settings::Section::Sound);
    shot(&mut h, "settings_sound");
    let drive = switch(&h, "Drive sound");
    click(&mut h, drive);
    assert!(!h.ui.state.sound.drive_on, "the Drive sound switch did nothing");
    let tune = h.ui.state.settings.tune_button;
    click(&mut h, tune);
    assert!(h.ui.state.tune.popup.is_some(), "the tuning panel did not open");
    run_ms(&mut h, 100.0);
    shot(&mut h, "tune");
    key(&mut h, "Escape");
    assert!(h.ui.state.tune.popup.is_none(), "Escape did not close the panel");
}

#[test]
fn escape_closes_a_menu_opened_with_the_mouse() {
    let mut h = host(1280, 800);
    let file = h.ui.state.menu.titles[0];
    click(&mut h, file);
    assert_eq!(h.ui.state.menu.open, Some(0));
    // Escape closes the menus; the next key is the CPC's.
    key(&mut h, "Escape");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None), "Escape went to the CPC, the menu stayed open");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn the_joystick_moves_with_the_arrows_and_keys_can_be_reassigned() {
    use crate::settings::KeySetting;
    let mut h = host(1280, 800);
    assert!(h.ui.state.joystick.on);
    assert_eq!(h.ui.state.joystick.map("ArrowLeft"), Some("JoystickLeft"));
    open_settings(&mut h, crate::settings::Section::Joystick);
    shot(&mut h, "settings_joystick");
    // Use joystick switches it off: the arrows are cursor keys again.
    let on = switch(&h, "Use joystick");
    click(&mut h, on);
    assert!(!h.ui.state.joystick.on);
    click(&mut h, on);
    assert!(h.ui.state.joystick.on);
    // Fire 1 on Space.
    assign_key(&mut h, KeySetting::Joystick(4), "Space");
    assert_eq!(h.ui.state.joystick.map("Space"), Some("JoystickFire1"));
    assert_eq!(h.ui.state.joystick.map("ControlLeft"), None);
    let fire = key_button(&h, KeySetting::Joystick(4));
    assert_eq!(h.ui.tree.find::<SkiaButton>(fire).unwrap().p.text, crate::joystick::key_label("Space"));
    // Escape while a key waits keeps the old one.
    assign_key(&mut h, KeySetting::Joystick(4), "Escape");
    assert_eq!(h.ui.state.joystick.map("Space"), Some("JoystickFire1"));
    assert!(h.ui.state.settings.capturing.is_none());
}

#[test]
fn f10_takes_the_keyboard_to_the_menus_and_copy_sits_on_alt() {
    use crate::settings::KeySetting;
    // Tall enough that the Keyboard page shows the COPY key's row without scrolling.
    let mut h = host(1280, 1000);
    // COPY on Left Alt by default.
    h.ui.key(KeyKind::Down, "AltLeft", "", Modifiers { alt: true, ..Default::default() }, false);
    run_ms(&mut h, 40.0);
    assert!(held(&h, "Copy"), "Left Alt did not press COPY");
    h.ui.key(KeyKind::Up, "AltLeft", "", Modifiers::default(), false);
    run_ms(&mut h, 100.0);
    assert!(!held(&h, "Copy"));
    // F10: the bar, on File; Down opens it; Escape gives the keyboard back to the CPC.
    key(&mut h, "F10");
    assert_eq!(h.ui.state.menu.bar_title, Some(crate::menu::FILE_MENU), "F10 did not reach the menu bar");
    key(&mut h, "ArrowDown");
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::FILE_MENU));
    key(&mut h, "Escape");
    key(&mut h, "Escape");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None));
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
    // F10 again from the bar goes back to the CPC.
    key(&mut h, "F10");
    key(&mut h, "F10");
    assert_eq!(h.ui.state.menu.bar_title, None, "F10 on the bar did not give the keyboard back");
    // Settings: the menu bar on F12, COPY on End.
    open_settings(&mut h, crate::settings::Section::Keyboard);
    shot(&mut h, "settings_keyboard");
    assign_key(&mut h, KeySetting::Menu, "F12");
    assign_key(&mut h, KeySetting::Cpc(0), "End");
    assert_eq!((h.ui.state.keymap.menu, h.ui.state.keymap.chosen("End"), h.ui.state.keymap.chosen("AltLeft")), (Some("F12"), Some("Copy"), None));
    let screen = h.ui.state.screen;
    let label = h.ui.tree.base(screen).map(|b| b.p.accessibility_label.clone()).unwrap_or_default();
    assert!(label.contains("F12 opens the menu"), "the screen still says {label}");
    // The keyboard on screen from Settings, and the switch follows the top bar's button.
    let shown = switch(&h, "CPC keyboard on screen");
    click(&mut h, shown);
    assert!(h.ui.state.keymap.shown, "the switch did not show the keyboard");
    let button = h.ui.state.keyboard_button;
    click(&mut h, button);
    run_ms(&mut h, 60.0);
    assert!(!h.ui.state.keymap.shown);
    let state = h.ui.tree.find::<SkiaSwitch>(shown).map(|s| drawnui::Has::<drawnui::controls::toggle::ToggleProps>::part(s).is_toggled);
    assert_eq!(state, Some(false), "the switch did not follow the button");
}

#[test]
fn the_drawn_keyboard_types_and_holds_shift_for_the_next_key() {
    let mut h = host(1280, 800);
    assert!(!h.ui.state.keymap.shown);
    let button = h.ui.state.keyboard_button;
    click(&mut h, button);
    run_ms(&mut h, 100.0);
    assert!(h.ui.state.keymap.shown, "the keyboard button did not show it");
    let view = h.ui.state.keyboard_view;
    let r = h.rect(view);
    assert!(r.height() > 100.0 && r.bottom > 700.0, "the keyboard is not under the screen: {r:?}");
    let screen = h.rect(h.ui.state.screen);
    assert!(screen.bottom <= r.top + 1.0, "the screen did not move up: {screen:?} over {r:?}");
    shot(&mut h, "drawn_keyboard");
    // The layout is 18.5 keys wide: a key's place in points from the keyboard's corner.
    let scale = r.width().min(r.height() * crate::cpc_keyboard::WIDTH / crate::cpc_keyboard::HEIGHT) / crate::cpc_keyboard::WIDTH;
    let left = r.left + (r.width() - crate::cpc_keyboard::WIDTH * scale) / 2.0;
    let at = |x: f32, y: f32| (left + (10.0 + (x + 0.5) * 46.0) * scale, r.top + (10.0 + (y + 0.5) * 46.0) * scale);
    let press = |h: &mut Headless<App>, (x, y): (f32, f32)| {
        let t = h.time_ms();
        h.ui.pointer(drawnui::PointerKind::Down, x, y, t);
        run_ms(h, 30.0);
    };
    let lift = |h: &mut Headless<App>, (x, y): (f32, f32)| {
        let t = h.time_ms();
        h.ui.pointer(drawnui::PointerKind::Up, x, y, t);
        run_ms(h, 100.0);
    };
    // Q (row 1, after TAB's 1.5): lighter under the mouse, held while pressed.
    let q = at(1.5, 1.0);
    h.hover(q.0, q.1);
    run_ms(&mut h, 60.0);
    assert_eq!(h.ui.state.drawn_key_hovered(), Some("Q"), "Q does not know the mouse is over it");
    press(&mut h, q);
    assert!(held(&h, "Q"), "the drawn Q did not press Q");
    lift(&mut h, q);
    assert!(!held(&h, "Q"));
    // SHIFT stays on for the next key, then goes.
    let shift = at(0.6, 3.0);
    press(&mut h, shift);
    lift(&mut h, shift);
    assert!(h.ui.state.drawn_keys_latched("Shift"), "SHIFT did not stay on");
    press(&mut h, q);
    assert!(held(&h, "Shift") && held(&h, "Q"), "Q was not pressed with SHIFT");
    lift(&mut h, q);
    run_ms(&mut h, 100.0);
    assert!(!held(&h, "Shift") && !h.ui.state.drawn_keys_latched("Shift"), "SHIFT stayed on after the key");
    // The physical keyboard still goes to the CPC.
    assert!(key(&mut h, "KeyA"), "the keyboard left the CPC");
}

#[test]
fn the_last_disk_comes_back_at_the_next_start() {
    let data = std::env::temp_dir().join(format!("drawncpc-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let image = data.join("mine.dsk");
    std::fs::write(&image, b"not a real disk").unwrap();
    // Put in once (as the command line or Insert disk does)...
    let first = App::new(Some(crate::Disk { image: std::fs::read(&image).unwrap(), path: image.clone() }), Some(data.clone()), None);
    drop(first);
    // ...and the next start, given no disk, has it in drive A.
    let next = App::new(None, Some(data.clone()), None);
    assert_eq!(next.disk.as_ref().map(|d| d.path.clone()), Some(image.clone()));
    // A disk that is gone leaves the drive empty.
    std::fs::remove_file(&image).unwrap();
    assert!(App::new(None, Some(data.clone()), None).disk.is_none());
    let _ = std::fs::remove_dir_all(&data);
}

/// Types `text` as a PC with a US layout does: each character's key down (Shift around it when the
/// layout needs it), the character, the key up.
fn type_pc(h: &mut Headless<App>, keys: &[(&'static str, bool, &str)]) {
    for &(code, shift, text) in keys {
        let mods = Modifiers { shift, ..Default::default() };
        if shift {
            // A person presses Shift a moment before the key: the CPC's Shift is already down.
            h.ui.key(KeyKind::Down, "ShiftLeft", "", mods, false);
            run_ms(h, 40.0);
        }
        h.ui.key(KeyKind::Down, code, "", mods, false);
        if !text.is_empty() {
            h.ui.key(KeyKind::Char, "", text, mods, false);
        }
        run_ms(h, 60.0);
        h.ui.key(KeyKind::Up, code, "", mods, false);
        if shift {
            h.ui.key(KeyKind::Up, "ShiftLeft", "", Modifiers::default(), false);
        }
        run_ms(h, 60.0);
    }
}

#[test]
fn keys_type_the_character_the_pc_keyboard_shows() {
    let mut h = host(1280, 800);
    // `print "a:b"` on a US layout: " is Shift+Quote (Shift+2 on the CPC), : is Shift+Semicolon
    // (a key of its own on the CPC, no Shift).
    type_pc(&mut h, &[
        ("KeyP", false, "p"), ("KeyR", false, "r"), ("KeyI", false, "i"), ("KeyN", false, "n"), ("KeyT", false, "t"),
        ("Space", false, " "), ("Quote", true, "\""), ("KeyA", false, "a"), ("Semicolon", true, ":"), ("KeyB", false, "b"),
        ("Quote", true, "\""), ("Enter", false, ""),
    ]);
    assert_eq!(h.ui.state.recent.items, ["print \"a:b\""]);
    run_ms(&mut h, 300.0);
    shot(&mut h, "typed");
    // What the CPC really got: BORDER ASC(":")-50 is border 8 only if the CPC saw a colon (58); a
    // star (42, Shift held too long) is an error and the border stays.
    // A point in the CPC's border: just inside the top of its picture (drawn to fit, centered).
    let r = h.rect(h.ui.state.screen);
    let (w, ht) = (drawncpc_core::constants::SCREEN_BUFFER_WIDTH as f32, drawncpc_core::constants::SCREEN_BUFFER_HEIGHT as f32);
    let k = (r.width() / w).min(r.height() / ht);
    let (x, y) = (r.center_x() as i32, (r.top + (r.height() - ht * k) / 2.0 + 8.0 * k) as i32);
    let before = h.pixel(x, y);
    type_pc(&mut h, &[
        ("KeyB", false, "b"), ("KeyO", false, "o"), ("KeyR", false, "r"), ("KeyD", false, "d"), ("KeyE", false, "e"),
        ("KeyR", false, "r"), ("Space", false, " "), ("KeyA", false, "a"), ("KeyS", false, "s"), ("KeyC", false, "c"),
        ("Digit9", true, "("), ("Quote", true, "\""), ("Semicolon", true, ":"), ("Quote", true, "\""), ("Digit0", true, ")"),
        ("Minus", false, "-"), ("Digit5", false, "5"), ("Digit0", false, "0"), ("Enter", false, ""),
    ]);
    run_ms(&mut h, 300.0);
    shot(&mut h, "border");
    assert_ne!(h.pixel(x, y), before, "the border did not change: the CPC did not get a colon");
}

/// DRAWNCPC_START_DISK=<dsk>: Start disk (F2) on a real image; DRAWNCPC_SHOTS shows what it started.
#[test]
fn start_disk_on_a_real_image() {
    let Ok(path) = std::env::var("DRAWNCPC_START_DISK") else { return };
    let disk = crate::Disk { image: std::fs::read(&path).unwrap(), path: path.into() };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 2000.0);
    menu_line(&mut h, crate::menu::FILE_MENU, "Autostart");
    run_ms(&mut h, 3000.0);
    shot(&mut h, "start_typed");
    run_ms(&mut h, 15000.0);
    shot(&mut h, "start_running");
    // DRAWNCPC_THEN_KEY=<code>: a key pressed then (a menu choice), and what follows.
    if let Ok(codes) = std::env::var("DRAWNCPC_THEN_KEY") {
        for code in codes.split(',') {
            let code: &'static str = drawnui::KEY_CODES.iter().copied().find(|k| *k == code).unwrap();
            key(&mut h, code);
            run_ms(&mut h, 6000.0);
        }
        // Games load between their menus: time to arrive.
        run_ms(&mut h, 20000.0);
        shot(&mut h, "start_then");
    }
}

#[test]
fn file_recent_keeps_the_last_five_disks_and_tapes_newest_first() {
    let folder = std::env::temp_dir().join(format!("drawncpc-recent-{}", std::process::id()));
    let file = folder.join("recent-media.txt");
    let mut recent = crate::RecentMedia::load(Some(file.clone()), None);
    for i in 0..7 {
        recent.add(std::path::Path::new(&format!("d{i}.dsk")), &format!("Disk {i}"));
    }
    // Put in again: back on top, once.
    // One from From Internet keeps the link that starts it.
    recent.set_link(std::path::Path::new("d3.dsk"), Some("https://cpc.drawnui.net/#/x".into()));
    recent.add(std::path::Path::new("d3.dsk"), "Disk 3");
    let names: Vec<&str> = recent.items.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["Disk 3", "Disk 6", "Disk 5", "Disk 4", "Disk 2"]);
    // Kept across runs.
    let again = crate::RecentMedia::load(Some(file), None);
    assert_eq!(again.items, recent.items);
    assert_eq!(again.link(std::path::Path::new("d3.dsk")).as_deref(), Some("https://cpc.drawnui.net/#/x"));
    assert_eq!(again.link(std::path::Path::new("d6.dsk")), None, "a local disk has no link");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn file_recent_in_the_browser_keeps_its_images_across_runs() {
    let folder = std::env::temp_dir().join(format!("drawncpc-recent-store-{}", std::process::id()));
    let (file, store) = (folder.join("recent-media.txt"), folder.join("recent"));
    let mut recent = crate::RecentMedia::load(Some(file.clone()), Some(store.clone()));
    let first = std::path::Path::new("pouet-1.dsk");
    recent.add(first, "Demo");
    recent.keep(first, b"MV - CPC image");
    // A new run reads the image back from the store.
    let again = crate::RecentMedia::load(Some(file.clone()), Some(store.clone()));
    assert_eq!(again.kept(first).as_deref(), Some(&b"MV - CPC image"[..]));
    // Pushed off the list: its image goes too.
    for i in 0..5 {
        let path = std::path::PathBuf::from(format!("d{i}.dsk"));
        recent.add(&path, "Disk");
        recent.keep(&path, b"x");
    }
    assert!(recent.kept(first).is_none());
    assert_eq!(std::fs::read_dir(&store).unwrap().count(), 5);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn file_recent_is_a_submenu_by_mouse_and_by_keyboard() {
    let mut h = host(1280, 800);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into()), ("b.cdt".into(), "Tape B".into())];
    let file = h.ui.state.menu.titles[crate::menu::FILE_MENU];
    click(&mut h, file);
    let lines = h.ui.state.menu.action_lines();
    let recent = lines.iter().position(|l| l == "Recent").expect("File has no Recent");
    // The mouse on Recent opens its submenu, its lines the disks and tapes.
    let line = h.ui.state.menu.items[recent];
    let r = h.rect(line);
    h.hover(r.center_x(), r.center_y());
    run_ms(&mut h, 100.0);
    assert_eq!(h.ui.state.menu.sub_items.len(), 2, "the submenu did not open under the mouse");
    shot(&mut h, "file_recent");
    // The submenu opens to the right of its line, level with it.
    let sub = h.rect(h.ui.state.menu.sub_items[0]);
    assert!(sub.left >= r.right - 12.0 && (sub.top - r.top).abs() < 12.0, "submenu at {sub:?}, its line at {r:?}");
    // The keyboard: Right goes in, Down lights the tape, Left comes back, Escape closes all.
    key(&mut h, "Escape");
    h.leave();
    click(&mut h, file);
    for _ in 0..=recent {
        key(&mut h, "ArrowDown");
    }
    assert_eq!(h.ui.state.menu.highlighted, Some(recent));
    key(&mut h, "ArrowRight");
    assert_eq!(h.ui.state.menu.sub_highlighted, Some(0), "Right did not go into the submenu");
    key(&mut h, "ArrowDown");
    assert_eq!(h.ui.state.menu.sub_highlighted, Some(1));
    key(&mut h, "ArrowLeft");
    assert!(h.ui.state.menu.sub_items.is_empty(), "Left did not close the submenu");
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::FILE_MENU), "Left closed the menu too");
    key(&mut h, "Escape");
    assert_eq!(h.ui.state.menu.open, None);
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn the_file_menus_recent_submenu_opens_level_with_its_line() {
    let mut h = host(1280, 800);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into())];
    let file = h.ui.state.menu.titles[crate::menu::FILE_MENU];
    click(&mut h, file);
    let lines = h.ui.state.menu.action_lines();
    let recent = lines.iter().position(|l| l == "Recent").expect("no Recent");
    let line = h.ui.state.menu.items[recent];
    let r = h.rect(line);
    h.hover(r.center_x(), r.center_y());
    run_ms(&mut h, 100.0);
    shot(&mut h, "hamburger_recent");
    let sub = h.rect(h.ui.state.menu.sub_items[0]);
    assert!((sub.top - r.top).abs() < 3.0, "submenu line at {sub:?}, its line at {r:?}");
}

#[test]
fn a_submenu_follows_its_line_in_menus_drawn_in_windows_of_their_own() {
    let mut h = host(1280, 800);
    h.popup_windows(true);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into())];
    let file = h.ui.state.menu.titles[crate::menu::FILE_MENU];
    click(&mut h, file);
    h.frame();
    let menu = h.popup_window_requests()[0].clone();
    // The desktop host put the tall menu higher than under its button, as a short screen makes it.
    let offset = drawnui::skia::Point::new(menu.anchor.left, menu.anchor.bottom - 60.0);
    h.ui.popup_window_placed(menu.id, menu.size.width, menu.size.height, 1.0, offset);
    h.frame();
    let lines = h.ui.state.menu.action_lines();
    let recent = lines.iter().position(|l| l == "Recent").expect("no Recent");
    let line = h.rect(h.ui.state.menu.items[recent]);
    h.popup_hover(menu.id, Some((line.center_x(), line.center_y())));
    h.frame();
    h.frame();
    let sub = h.popup_window_requests().into_iter().find(|r| r.id != menu.id).expect("the submenu did not open");
    // It opens from the line's top right corner, in the app's canvas: where the host put the menu.
    assert!((sub.anchor.bottom - (offset.y + line.top - 4.0)).abs() < 3.0, "submenu anchor {:?}, menu at {offset:?}, its line {line:?}", sub.anchor);
    assert!((sub.anchor.left - (offset.x + line.right)).abs() < 3.0, "submenu anchor {:?}, line {line:?}", sub.anchor);
}

#[test]
fn file_recent_keeps_this_sessions_images_for_files_it_cannot_read() {
    let mut recent = crate::RecentMedia::load(None, None);
    recent.add(std::path::Path::new("web.dsk"), "Web disk");
    recent.keep(std::path::Path::new("web.dsk"), b"DSK");
    assert_eq!(recent.kept(std::path::Path::new("web.dsk")).as_deref(), Some(&b"DSK"[..]));
    // Off the list: its image goes too.
    for i in 0..5 {
        recent.add(std::path::Path::new(&format!("d{i}.dsk")), "d");
    }
    recent.keep(std::path::Path::new("d4.dsk"), b"D4");
    assert_eq!(recent.kept(std::path::Path::new("web.dsk")), None);
}

#[test]
fn a_menu_opened_with_the_mouse_shows_no_keyboard_look_and_arrows_close_a_hovered_submenu() {
    let mut h = host(1280, 800);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into())];
    let file = h.ui.state.menu.titles[crate::menu::FILE_MENU];
    click(&mut h, file);
    assert!(!h.ui.state.menu.keys, "a click opened the menu in the keyboard's look");
    assert_eq!(h.ui.state.menu.highlighted, None, "a click lit the first line");
    // The mouse opens Recent's submenu; the arrows then move in the menu and close it.
    let recent = h.ui.state.menu.action_lines().iter().position(|l| l == "Recent").unwrap();
    let r = h.rect(h.ui.state.menu.items[recent]);
    h.hover(r.center_x(), r.center_y());
    run_ms(&mut h, 100.0);
    assert_eq!(h.ui.state.menu.sub_items.len(), 1, "the submenu did not open under the mouse");
    key(&mut h, "ArrowUp");
    assert!(h.ui.state.menu.sub_items.is_empty(), "the hovered submenu stayed open after an arrow in its menu");
    assert_eq!(h.ui.state.menu.highlighted, Some(recent - 1));
}

#[test]
fn settings_and_the_drawn_keyboard_fit_a_phone() {
    let mut h = host(390, 800);
    run_ms(&mut h, 200.0);
    let button = h.ui.state.keyboard_button;
    click(&mut h, button);
    run_ms(&mut h, 200.0);
    let keyboard = h.rect(h.ui.state.keyboard_view);
    assert!(keyboard.width() <= 390.5 && keyboard.height() > 60.0, "the keyboard does not fit the width: {keyboard:?}");
    shot(&mut h, "phone_keyboard");
    open_settings(&mut h, crate::settings::Section::Keyboard);
    shot(&mut h, "phone_settings");
    let menu_key = key_button(&h, crate::settings::KeySetting::Menu);
    let r = h.rect(menu_key);
    assert!(r.right <= 390.5 && r.left >= 0.0, "the key button is off the screen: {r:?}");
}

#[test]
fn help_shows_how_to_use_and_about_and_a_letter_opens_a_menu() {
    let mut h = host(1280, 800);
    menu_line(&mut h, crate::menu::HELP_MENU, "How to use");
    run_ms(&mut h, 400.0);
    assert_eq!(h.ui.state.tools.route, "help");
    shot(&mut h, "help");
    menu_line(&mut h, crate::menu::HELP_MENU, "About");
    run_ms(&mut h, 400.0);
    assert_eq!(h.ui.state.tools.route, "about");
    shot(&mut h, "about");
    // About went over How to use: Escape goes back to it, then to the CPC.
    key(&mut h, "Escape");
    run_ms(&mut h, 400.0);
    assert_eq!(h.ui.state.tools.route, "help");
    key(&mut h, "Escape");
    run_ms(&mut h, 400.0);
    // F10 then T: the Tools menu.
    let screen = h.ui.state.screen;
    click(&mut h, screen);
    key(&mut h, "F10");
    key(&mut h, "KeyT");
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::COMMANDS_MENU), "T on the bar did not open Tools");
}

#[test]
fn the_french_6128_is_azerty_and_keys_can_go_by_place() {
    use crate::typing::Model;
    let mut h = host(1280, 800);
    h.ui.state.set_model(Model::French);
    run_ms(&mut h, 2000.0);
    assert!(yellow(&mut h) > 200, "the French 6128 did not start");
    let button = h.ui.state.keyboard_button;
    click(&mut h, button);
    run_ms(&mut h, 100.0);
    shot(&mut h, "french_keyboard");
    click(&mut h, button);
    // By character: the PC's A types a, on the French CPC the key in the English Q's place.
    h.ui.key(KeyKind::Down, "KeyA", "", Modifiers::default(), false);
    h.ui.key(KeyKind::Char, "", "a", Modifiers::default(), false);
    run_ms(&mut h, 40.0);
    assert!(held(&h, "Q") && !held(&h, "A"), "a did not go to the French A (the English Q's place)");
    h.key_up("KeyA", Modifiers::default());
    run_ms(&mut h, 200.0);
    // é (an AZERTY PC's 2 key): the French CPC's é, on its 2 key without Shift.
    h.ui.key(KeyKind::Down, "Digit2", "", Modifiers::default(), false);
    h.ui.key(KeyKind::Char, "", "é", Modifiers::default(), false);
    run_ms(&mut h, 40.0);
    assert!(held(&h, "Key2") && !held(&h, "Shift"), "é did not go to the French 2 key");
    h.ui.key(KeyKind::Up, "Digit2", "", Modifiers::default(), false);
    run_ms(&mut h, 200.0);
    // By place: the PC key in A's place presses the CPC key in that place.
    h.ui.state.keymap.set_by_place(true);
    h.ui.key(KeyKind::Down, "KeyA", "", Modifiers::default(), false);
    h.ui.key(KeyKind::Char, "", "a", Modifiers::default(), false);
    run_ms(&mut h, 40.0);
    assert!(held(&h, "A") && !held(&h, "Q"), "by place, the PC's A key did not press the CPC key in its place");
    h.key_up("KeyA", Modifiers::default());
    run_ms(&mut h, 200.0);
    h.ui.state.keymap.set_by_place(false);
    h.ui.state.set_model(Model::English);
    assert_eq!(crate::typing::model(), Model::English);
}

/// A blank DATA disk (40 tracks of 9 sectors, &C1 to &C9, 512 bytes of &E5), as an extended DSK.
fn blank_data_disk() -> Vec<u8> {
    let mut image = b"EXTENDED CPC DSK File\r\nDisk-Info\r\n".to_vec();
    image.resize(0x100, 0);
    image[0x30] = 40;
    image[0x31] = 1;
    for t in 0..40usize {
        image[0x34 + t] = 0x13; // 0x100 header + 9 * 0x200
    }
    for t in 0..40u8 {
        let mut track = b"Track-Info\r\n".to_vec();
        track.resize(0x100, 0);
        (track[0x10], track[0x14], track[0x15], track[0x16], track[0x17]) = (t, 2, 9, 0x4e, 0xe5);
        for s in 0..9usize {
            let at = 0x18 + 8 * s;
            track[at..at + 8].copy_from_slice(&[t, 0, 0xc1 + s as u8, 2, 0, 0, 0, 2]);
        }
        track.extend(std::iter::repeat_n(0xe5, 9 * 0x200));
        image.extend(track);
    }
    image
}

#[test]
fn autostart_goes_back_to_home() {
    let disk = crate::Disk { image: blank_data_disk(), path: std::env::temp_dir().join("drawncpc-home.dsk") };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 500.0);
    open_settings(&mut h, crate::settings::Section::default());
    menu_line(&mut h, crate::menu::FILE_MENU, "Autostart");
    run_ms(&mut h, 600.0);
    assert_eq!(h.ui.state.tools.route, "", "Autostart left Settings open");
}

#[test]
fn basic_saves_to_the_disk_and_the_file_keeps_it() {
    let folder = std::env::temp_dir().join(format!("drawncpc-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("data.dsk");
    std::fs::write(&file, blank_data_disk()).unwrap();
    let disk = crate::Disk { image: std::fs::read(&file).unwrap(), path: file.clone() };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 3000.0);
    h.ui.state.typer.type_line("10 print \"saved\"");
    run_ms(&mut h, 3000.0);
    h.ui.state.typer.type_line("save \"hello\"");
    // AMSDOS writes the file, then its directory; the app keeps the disk once a second.
    run_ms(&mut h, 8000.0);
    let saved = std::fs::read(&file).unwrap();
    let directory = String::from_utf8_lossy(&saved);
    assert!(directory.contains("HELLO   BAS"), "the disk file has no HELLO.BAS entry");
    let backup = folder.join("data.dsk.bak");
    assert_eq!(std::fs::read(&backup).unwrap(), blank_data_disk(), "no copy of the disk as it was");
    // The saved disk reads back: a fresh CPC with it loads and runs the program.
    let disk = crate::Disk { image: saved, path: file.clone() };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 3000.0);
    h.ui.state.typer.type_line("load \"hello\"");
    run_ms(&mut h, 6000.0);
    shot(&mut h, "saved_and_loaded");
    let listing = crate::tools::listing_text(&mut h.ui.state);
    assert!(listing.contains("10 PRINT \"saved\""), "the program did not come back from the disk: {listing}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// NINJA_TAPE=<file.cdt>: loads it and reports where its blocks land (a debugging aid for tapes
/// that stop loading). `cargo test --release --lib ninja_tape -- --ignored --nocapture`.
#[test]
#[ignore = "needs NINJA_TAPE and minutes of emulated time"]
fn ninja_tape() {
    let Ok(file) = std::env::var("NINJA_TAPE") else { return };
    let image = std::fs::read(&file).unwrap();
    let mut h = host(1280, 800);
    h.ui.state.tape = Some(crate::Disk { image: image.clone(), path: file.clone().into() });
    h.ui.state.tape_active = true;
    h.ui.state.reset();
    run_ms(&mut h, 3000.0);
    crate::start_tape(&mut h.ui.state);
    let mut last = -1.0f32;
    let seconds: u32 = std::env::var("NINJA_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(400);
    for second in 0..seconds {
        run_ms(&mut h, 1000.0);
        let progress = h.ui.state.driver.tape_progress().unwrap_or(0.0);
        let motor = h.ui.state.driver.tape_motor_on();
        if (progress - last).abs() > 0.004 || second % 20 == 0 {
            let pc = crate::tools::program_counter(&mut h.ui.state);
            println!("t={second:3}s progress={:5.1}% motor={motor} pc={pc:04X}", progress * 100.0);
            last = progress;
        }
        if progress >= 0.999 {
            run_ms(&mut h, 15000.0);
            break;
        }
        // The motor stopped past a third of the tape: the RAM as the loader left it.
        if let Ok(dump) = std::env::var("NINJA_DUMP")
            && progress > 0.30
            && !motor
        {
            let ram: Vec<u8> = (0..=0xffffu16).map(|a| h.ui.state.driver.peek(a)).collect();
            std::fs::write(&dump, ram).unwrap();
            println!("RAM dumped at {second}s, progress {:.2}%", progress * 100.0);
            break;
        }
        // At the 16 KB block's end (37.8 %): where is it in RAM, and how much of it matches?
        if let Ok(block) = std::env::var("NINJA_BLOCK")
            && progress > 0.379
            && std::mem::replace(&mut last, 2.0) < 1.0
        {
            let block = std::fs::read(block).unwrap();
            let ram: Vec<u8> = (0..=0xffffu16).map(|a| h.ui.state.driver.peek(a)).collect();
            let start = (0..ram.len() - 16).find(|&a| ram[a..a + 16] == block[..16]);
            println!("block's first 16 bytes in RAM at {start:04X?}");
            if let Some(start) = start {
                let same = block.iter().zip(&ram[start..]).take_while(|(a, b)| a == b).count();
                println!("matching bytes from there: {same} of {}", block.len());
                if same < block.len() {
                    println!("first difference at +{same:04X}: tape {:02X?} ram {:02X?}", &block[same..(same + 8).min(block.len())], &ram[start + same..(start + same + 8).min(ram.len())]);
                }
            }
        }
    }
    shot(&mut h, "ninja_tape");
}

/// SHOT_DISK=<file.dsk> SHOT_SIZE=<w>x<h> SHOT_SECONDS=<n>: autostarts the disk and saves the
/// screen after n seconds to DRAWNCPC_SHOTS (for the README's picture and the site's share image).
#[test]
#[ignore = "makes pictures for the README and the site"]
fn disk_screenshot() {
    let Ok(file) = std::env::var("SHOT_DISK") else { return };
    let (w, h_) = std::env::var("SHOT_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((1280, 800));
    let seconds: f64 = std::env::var("SHOT_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let disk = crate::Disk { image: std::fs::read(&file).unwrap(), path: file.clone().into() };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), w, h_, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    run_ms(&mut h, 3000.0);
    menu_line(&mut h, crate::menu::FILE_MENU, "Autostart");
    run_ms(&mut h, seconds * 1000.0);
    shot(&mut h, "disk_screenshot");
}

/// SHOT_BASIC=<file of BASIC lines> SHOT_SIZE=<w>x<h> SHOT_SECONDS=<n>: types the lines (the last one
/// usually RUN) with the drawn keyboard shown, and saves the screen after n seconds to DRAWNCPC_SHOTS.
#[test]
#[ignore = "makes pictures for the README and the site"]
fn basic_screenshot() {
    let Ok(file) = std::env::var("SHOT_BASIC") else { return };
    let (w, h_) = std::env::var("SHOT_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((1280, 800));
    let seconds: f64 = std::env::var("SHOT_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let mut h = host(w, h_);
    if !h.ui.state.keymap.shown {
        let button = h.ui.state.keyboard_button;
        click(&mut h, button);
        run_ms(&mut h, 200.0);
    }
    for line in std::fs::read_to_string(&file).unwrap().lines().filter(|l| !l.trim().is_empty()) {
        h.ui.state.typer.type_line(line);
        while !h.ui.state.typer.is_idle() {
            run_ms(&mut h, 200.0);
        }
    }
    run_ms(&mut h, seconds * 1000.0);
    shot(&mut h, "basic_screenshot");
}

#[test]
fn a_narrow_window_opens_a_drawer_holding_every_menu() {
    let mut h = host(400, 600);
    assert_eq!(h.ui.state.menu.narrow, Some(true));
    let hamburger = h.ui.state.menu.hamburger;
    let open = |h: &mut Headless<App>| {
        assert!(!shown(h, h.ui.state.menu.drawer_layer), "the drawer's layer stays shown after closing");
        click(h, hamburger);
        run_ms(h, 600.0);
        assert_eq!(h.ui.state.menu.open, Some(HAMBURGER));
    };
    open(&mut h);
    shot(&mut h, "drawer");
    // The window's full height, from the left, at most 85 % of the window wide.
    let drawer = h.rect(h.ui.state.menu.drawer);
    assert!(drawer.left.abs() < 1.0 && drawer.top.abs() < 1.0 && (drawer.bottom - 600.0).abs() < 1.0, "drawer at {drawer:?}");
    assert!((drawer.width() - 320.0).abs() < 1.0, "drawer {} wide", drawer.width());
    // Every menu is in it: Help's About too, and Recent's lines under its caption.
    let lines = h.ui.state.menu.action_lines();
    assert!(lines.iter().any(|l| l == "About") && lines.iter().any(|l| l == "Reset"), "{lines:?}");
    // A tap on the dim beside it closes it.
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Down, 380.0, 300.0, t);
    h.ui.pointer(drawnui::PointerKind::Up, 380.0, 300.0, t + 50.0);
    run_ms(&mut h, 600.0);
    assert_eq!(h.ui.state.menu.open, None, "a tap on the dim did not close the drawer");
    assert!(!shown(&h, h.ui.state.menu.drawer_layer), "the drawer's layer stays shown after closing");
    // A tap on its empty space (beside its name at the top) closes it too.
    open(&mut h);
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Down, 250.0, 25.0, t);
    h.ui.pointer(drawnui::PointerKind::Up, 250.0, 25.0, t + 50.0);
    run_ms(&mut h, 600.0);
    assert_eq!(h.ui.state.menu.open, None, "a tap on the drawer's empty space did not close it");
    // A line still runs: Help > About, the last line, reached by scrolling.
    open(&mut h);
    for _ in 0..20 {
        h.wheel(150.0, 300.0, -120.0);
        run_ms(&mut h, 60.0);
    }
    shot(&mut h, "drawer_end");
    // Scrolled to the end, About is the bottom line.
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Down, 60.0, 578.0, t);
    h.ui.pointer(drawnui::PointerKind::Up, 60.0, 578.0, t + 50.0);
    run_ms(&mut h, 600.0);
    assert_eq!(h.ui.state.tools.route, "about", "About did not run from the drawer");
    assert_eq!(h.ui.state.menu.open, None, "the drawer stays open after a line ran");
    // Escape closes it; F10 then H opens it on Help's first line.
    key(&mut h, "Escape");
    let screen = h.ui.state.screen;
    click(&mut h, screen);
    open(&mut h);
    key(&mut h, "Escape");
    run_ms(&mut h, 600.0);
    assert_eq!(h.ui.state.menu.open, None, "Escape did not close the drawer");
    key(&mut h, "F10");
    key(&mut h, "KeyH");
    run_ms(&mut h, 600.0);
    let lit = h.ui.state.menu.highlighted.map(|l| h.ui.state.menu.action_lines()[l].clone());
    assert_eq!(lit.as_deref(), Some("How to use"), "H did not light Help's first line");
}

#[test]
fn an_empty_recent_keeps_its_mark_and_opens_nothing() {
    let mut h = host(1280, 800);
    h.ui.state.recent_media.items.clear();
    let file = h.ui.state.menu.titles[crate::menu::FILE_MENU];
    click(&mut h, file);
    let recent = h.ui.state.menu.action_lines().iter().position(|l| l == "Recent").expect("no Recent");
    let line = h.ui.state.menu.items[recent];
    let r = h.rect(line);
    // The mouse on it, a click, then Enter and Right on it: no submenu.
    h.hover(r.center_x(), r.center_y());
    run_ms(&mut h, 100.0);
    click(&mut h, line);
    assert!(h.ui.state.menu.sub_items.is_empty(), "an empty Recent opened");
    key(&mut h, "Enter");
    key(&mut h, "ArrowRight");
    assert!(h.ui.state.menu.sub_items.is_empty(), "an empty Recent opened from the keyboard");
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::FILE_MENU), "the menu closed");
    shot(&mut h, "empty_recent");
}

#[test]
fn the_bar_lets_go_of_the_keyboard_on_a_press_elsewhere_or_when_the_window_loses_it() {
    let mut h = host(1280, 800);
    let screen = h.ui.state.screen;
    click(&mut h, screen);
    key(&mut h, "F10");
    assert_eq!(h.ui.state.menu.bar_title, Some(0), "F10 did not light the first title");
    // A press on the CPC screen: the bar lets go, the keys reach the CPC again.
    click(&mut h, screen);
    assert_eq!(h.ui.state.menu.bar_title, None, "the title stays lit after a press elsewhere");
    assert!(key(&mut h, "KeyA"), "the keys did not come back to the CPC");
    // A press on a title while the bar has the keyboard: its menu opens, as with the mouse.
    key(&mut h, "F10");
    let commands = h.ui.state.menu.titles[crate::menu::COMMANDS_MENU];
    click(&mut h, commands);
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::COMMANDS_MENU));
    key(&mut h, "Escape");
    // The window loses the keyboard: the bar lets go.
    click(&mut h, screen);
    key(&mut h, "F10");
    assert_eq!(h.ui.state.menu.bar_title, Some(0));
    drawnui::App::window_focus(&mut h.ui, false);
    run_ms(&mut h, 60.0);
    assert_eq!(h.ui.state.menu.bar_title, None, "the title stays lit after the window lost the keyboard");
}

#[test]
fn tab_off_the_bar_lets_it_go_and_the_focus_stays_where_it_went() {
    let mut h = host(1280, 800);
    // Tab moves the focus as the desktop host's keyboard navigation does.
    h.ui.set_keyboard_navigation(true);
    let screen = h.ui.state.screen;
    click(&mut h, screen);
    key(&mut h, "F10");
    assert_eq!(h.ui.state.menu.bar_title, Some(0), "F10 did not light the first title");
    key(&mut h, "Tab");
    // The keyboard (the overlay's focus, which Enter presses) went to the next stop.
    let went = h.ui.accessibility_focused();
    let titles: Vec<ControlId> = h.ui.state.menu.titles.iter().map(|t| ControlId::from(*t)).collect();
    assert!(went.is_some_and(|f| !titles.contains(&f)), "Tab stayed on the bar: {went:?}");
    assert_eq!(h.ui.state.menu.bar_title, None, "the title stays lit after Tab moved the keyboard off the bar");
    // It stays where Tab put it: nothing hands it back to the CPC screen.
    run_ms(&mut h, 100.0);
    assert_eq!(h.ui.accessibility_focused(), went, "the keyboard was moved again after Tab");
}

#[test]
fn fire_pressed_while_moving_keeps_the_move() {
    let mut h = host(1280, 800);
    let screen = h.ui.state.screen;
    click(&mut h, screen);
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    h.ui.key(KeyKind::Down, "ArrowLeft", "", Modifiers::default(), false);
    run_ms(&mut h, 100.0);
    assert!(held(&h, "JoystickLeft"), "left does not move the joystick");
    // Fire while left stays down, as a browser reports it (Ctrl now in the modifiers), with the
    // browser's repeats of the held arrow carrying Ctrl too.
    h.ui.key(KeyKind::Down, "ControlLeft", "", Modifiers::default(), false);
    run_ms(&mut h, 60.0);
    h.ui.key(KeyKind::Down, "ArrowLeft", "", ctrl, true);
    run_ms(&mut h, 100.0);
    let names: Vec<&str> = h.ui.state.held.iter().map(|k| k.key).collect();
    eprintln!("PROBE held with fire: {names:?}");
    assert!(held(&h, "JoystickFire1"), "fire is not held");
    assert!(held(&h, "JoystickLeft"), "left let go when fire came");
    h.ui.key(KeyKind::Up, "ControlLeft", "", Modifiers::default(), false);
    run_ms(&mut h, 100.0);
    assert!(held(&h, "JoystickLeft"), "left let go when fire went");
}

#[test]
fn commands_joystick_switches_the_joystick_off_and_on() {
    let mut h = host(1280, 800);
    assert!(h.ui.state.joystick.on);
    menu_line(&mut h, crate::menu::COMMANDS_MENU, "Joystick");
    assert!(!h.ui.state.joystick.on, "Tools > Joystick left the joystick on");
    assert_eq!(h.ui.state.joystick.map("ArrowLeft"), None, "the arrows still move the joystick");
    menu_line(&mut h, crate::menu::COMMANDS_MENU, "Joystick");
    assert!(h.ui.state.joystick.on, "Tools > Joystick did not switch it back on");
}

/// Settings > Language > Deutsch: the window is built again in German and Settings stays open.
#[test]
fn the_language_switch_rebuilds_the_window_on_settings() {
    let mut h = host(1280, 800);
    h.ui.set_accessibility_enabled(true);
    open_settings(&mut h, crate::settings::Section::Language);
    run_ms(&mut h, 1200.0);
    let deutsch = h.ui.accessibility_nodes().iter().find(|n| n.label == "Deutsch").map(|n| n.id).unwrap_or_else(|| panic!("no Deutsch button: {:?}", h.ui.accessibility_nodes().iter().map(|n| &n.label).collect::<Vec<_>>()));
    h.ui.accessibility_activate(deutsch);
    run_ms(&mut h, 1500.0);
    shot(&mut h, "deutsch");
    let german = (h.ui.state.language, crate::i18n::current(), h.ui.state.tools.route.clone());
    let labels: Vec<String> = h.ui.accessibility_nodes().iter().map(|n| n.label.clone()).collect();
    crate::i18n::set("en");
    assert_eq!(german, ("de", "de", "settings".to_owned()), "the language or the open screen is wrong");
    assert!(labels.iter().any(|l| l == "Sprache von DrawnCPC"), "the window does not speak German: {labels:?}");
    assert!(labels.iter().any(|l| l == "Einstellungen"), "Settings is not open: {labels:?}");
}

/// Every language gives each menu title its own access letter (Alt + letter, F10 + letter).
#[test]
fn each_language_has_one_letter_per_menu() {
    for (code, _) in crate::i18n::LANGUAGES {
        crate::i18n::set(code);
        let keys: Vec<String> = (0..4).map(crate::menu::title_key).collect();
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert!(unique.len() == 4 && !keys.iter().any(|k| k.ends_with('?')), "{code}: {keys:?}");
    }
    crate::i18n::set("en");
}

#[test]
fn alt_s_saves_a_screenshot_and_s_alone_stays_the_cpcs() {
    let mut h = host(1280, 800);
    let folder = std::env::temp_dir().join(format!("drawncpc-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    h.ui.state.screenshots.folder = Some(folder.clone());
    let alt = Modifiers { alt: true, ..Default::default() };
    let shots = |folder: &std::path::Path| std::fs::read_dir(folder).unwrap().count();
    assert!(key(&mut h, "KeyS"), "S did not reach the CPC");
    assert_eq!(shots(&folder), 0, "S alone took a screenshot");
    h.ui.key(KeyKind::Down, "AltLeft", "", alt, false);
    h.ui.key(KeyKind::Down, "KeyS", "", alt, false);
    h.ui.key(KeyKind::Up, "KeyS", "", alt, false);
    h.ui.key(KeyKind::Up, "AltLeft", "", Modifiers::default(), false);
    run_ms(&mut h, 200.0);
    assert!(folder.join("DrawnCPC 1.png").is_file(), "Alt+S saved no screenshot");
    // Settings: Alt+F5 becomes the screenshot's; F5 stays the CPC's f5.
    open_settings(&mut h, crate::settings::Section::Screenshot);
    let button = key_button(&h, crate::settings::KeySetting::Screenshot);
    click(&mut h, button);
    h.ui.key(KeyKind::Down, "AltLeft", "", alt, false);
    h.ui.key(KeyKind::Down, "F5", "", alt, false);
    run_ms(&mut h, 60.0);
    let map = &h.ui.state.keymap;
    assert_eq!((map.screenshot, map.screenshot_alt, map.cpc_key("F5")), (Some("F5"), true, Some("Numpad5")));
    let _ = std::fs::remove_dir_all(&folder);
}

/// 1:1 screenshots: each doubled line once, a mode 1 pixel one wide; mode 2's thin pixels keep
/// the full width.
#[test]
fn screenshots_at_cpc_pixels_halve_the_screen_unless_mode_2_needs_its_width() {
    use drawncpc_core::constants::{SCREEN_BUFFER_HEIGHT as H, SCREEN_BUFFER_WIDTH as W};
    // Mode 1 stripes: pixels two wide, every line drawn twice.
    let mut frame: Vec<u8> = (0..W * H).flat_map(|i| if (i % W) / 2 % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
    let (w, h, pixels) = crate::cpc_pixels(&frame);
    assert_eq!((w, h), (W / 2, H / 2));
    assert_eq!(&pixels[..8], &[255, 0, 0, 255, 0, 0, 255, 255], "a mode 1 pixel is one pixel wide");
    // One thin mode 2 pixel anywhere: the full width.
    frame[(100 * W + 301) * 4..(100 * W + 302) * 4].copy_from_slice(&[0, 255, 0, 255]);
    let (w, h, _) = crate::cpc_pixels(&frame);
    assert_eq!((w, h), (W, H / 2));
}

/// The catalog's letters: A to Z by the first character (accents dropped), '0' for digits and
/// symbols.
#[test]
fn titles_are_listed_under_their_first_letter_or_0() {
    use crate::software::first_letter;
    assert_eq!(first_letter("Barbarian"), 'B');
    assert_eq!(first_letter("barbarian"), 'B');
    assert_eq!(first_letter("Élite"), 'E');
    assert_eq!(first_letter("1942"), '0');
    assert_eq!(first_letter("'Allo 'Allo"), '0');
    assert_eq!(first_letter(""), '0');
}

/// The CPC's frames fall into the screen's rhythm whatever the frame clock's jitter: one a
/// refresh at 50 Hz, every other at 100 Hz, five in six at 60 Hz, always in the same pattern.
#[test]
fn cpc_frames_follow_the_screens_refreshes() {
    let pattern = |hz: f32, frames: usize| {
        let (mut pending, mut drift) = (0.0, 0.0);
        (0..frames)
            .map(|i| {
                // The frame clock wobbles by up to a tenth of a refresh.
                let jitter = [0.0, 0.08, -0.1, 0.05, -0.03][i % 5];
                let delta = (1.0 + jitter) / hz;
                super::steps_due(&mut pending, super::refresh_us(delta, hz, &mut drift))
            })
            .collect::<Vec<_>>()
    };
    assert!(pattern(50.0, 200).iter().all(|&s| s == 1));
    assert_eq!(pattern(100.0, 200).chunks(2).filter(|c| c == &[0, 1] || c == &[1, 0]).count(), 100);
    let at60 = pattern(60.0, 600);
    assert!(at60.chunks(6).all(|c| c.iter().sum::<u32>() == 5), "five CPC frames every six refreshes");
    assert!(at60.windows(12).all(|w| w[..6] == w[6..]), "the same pattern, refresh after refresh");
    // A missed refresh runs the time it took.
    let (mut pending, mut drift) = (0.0, 0.0);
    assert_eq!(super::steps_due(&mut pending, super::refresh_us(0.04, 50.0, &mut drift)), 2);
    // At a rate that is not the screen's, the CPC still keeps the clock's time.
    let (mut pending, mut drift) = (0.0, 0.0);
    let steps: u32 = (0..300).map(|_| super::steps_due(&mut pending, super::refresh_us(0.02, 60.0, &mut drift))).sum();
    assert!((297..=300).contains(&steps), "{steps} CPC frames in 6 s");
}

/// Fullscreen: the CPC alone on the screen (no top bar, no keyboard); Esc leaves it and every
/// part comes back.
#[test]
fn fullscreen_shows_the_cpc_alone_and_esc_leaves_it() {
    let mut h = host(1280, 800);
    let button = h.ui.state.keyboard_button;
    click(&mut h, button);
    run_ms(&mut h, 100.0);
    let keyboard = h.ui.state.keyboard_view;
    assert!(shown(&h, keyboard));
    let top = h.rect(h.ui.state.screen).top;
    assert!(top >= 40.0, "the CPC under the top bar: {top}");
    menu_line(&mut h, crate::menu::COMMANDS_MENU, crate::i18n::tr("Fullscreen"));
    run_ms(&mut h, 100.0);
    assert!(h.ui.state.fullscreen);
    assert!(!shown(&h, keyboard), "the keyboard stays in fullscreen");
    assert_eq!(h.rect(h.ui.state.screen).top, 0.0, "the top bar stays in fullscreen");
    // A mouse move brings the button that leaves fullscreen, for a moment.
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Move, 640.0, 400.0, t);
    run_ms(&mut h, 100.0);
    assert!(h.ui.state.fullscreen_exit_ms > 0.0, "no button to leave after a mouse move");
    shot(&mut h, "fullscreen");
    run_ms(&mut h, 3000.0);
    assert_eq!(h.ui.state.fullscreen_exit_ms, 0.0, "the button to leave stays");
    key(&mut h, "Escape");
    assert!(!h.ui.state.fullscreen, "Esc did not leave fullscreen");
    assert!(shown(&h, keyboard));
    assert_eq!(h.rect(h.ui.state.screen).top, top);
    // The keyboard setting itself did not change.
    assert!(h.ui.state.keymap.shown);
}

/// The bar's Reset button, left of Autostart: a fresh CPC, its screen back at BASIC's Ready.
#[test]
fn the_bar_reset_button_resets_the_cpc() {
    let mut h = host(1280, 800);
    for code in ["KeyC", "KeyL", "KeyS", "Enter"] {
        assert!(key(&mut h, code));
    }
    run_ms(&mut h, 500.0);
    let cleared = yellow(&mut h);
    let button = h.ui.state.reset_button;
    click(&mut h, button);
    run_ms(&mut h, 2500.0);
    let after = yellow(&mut h);
    assert!(after > cleared * 5 && after > 200, "no boot text after Reset: {cleared} -> {after}");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

/// Tools > Pixel smoothing: off (the default) draws the CPC's own colors, on blends them at every
/// pixel edge.
#[test]
fn pixel_smoothing_blends_and_off_keeps_the_cpcs_colors() {
    // A big window: about three screen pixels per CPC pixel, flat so the colors are the CPC's own.
    let mut h = host(2560, 1600);
    h.ui.state.keymap.curved = false;
    run_ms(&mut h, 3000.0);
    assert!(!h.ui.state.keymap.smooth, "off by default");
    let colors = |h: &mut Headless<App>| {
        let r = h.rect(h.ui.state.screen);
        let mut seen = Vec::new();
        for y in (r.top as i32..r.bottom as i32).step_by(3) {
            for x in (r.left as i32..r.right as i32).step_by(3) {
                let c = h.pixel(x, y);
                seen.push((c.r(), c.g(), c.b()));
            }
        }
        seen
    };
    let raw = colors(&mut h);
    menu_line(&mut h, crate::menu::COMMANDS_MENU, "Pixel smoothing");
    run_ms(&mut h, 100.0);
    assert!(h.ui.state.keymap.smooth);
    let smooth = colors(&mut h);
    assert!(yellow(&mut h) > 0, "the CPC's text is still drawn");
    // Off shows only the CPC's own colors; smoothing blends them at every edge.
    let mut own = raw.clone();
    own.sort();
    own.dedup();
    assert!(own.len() <= 4, "off: only the CPC's colors, got {}", own.len());
    assert!(smooth.iter().any(|c| !own.contains(c)), "smoothing blends the edges");
}

#[test]
fn the_pixels_choice_is_saved() {
    let file = std::env::temp_dir().join(format!("drawncpc-pixels-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&file);
    assert!(!crate::keys::KeyMap::load(Some(file.clone())).smooth);
    crate::keys::KeyMap::load(Some(file.clone())).set_smooth(true);
    assert!(crate::keys::KeyMap::load(Some(file.clone())).smooth);
    assert!(crate::keys::KeyMap::load(Some(file.clone())).curved, "curved by default");
    crate::keys::KeyMap::load(Some(file.clone())).set_curved(false);
    let map = crate::keys::KeyMap::load(Some(file.clone()));
    assert!(!map.curved && map.smooth);
    let _ = std::fs::remove_file(&file);
}

#[test]
fn commands_curved_screen_bends_the_picture_and_rounds_its_corners() {
    let mut h = host(2560, 1600);
    run_ms(&mut h, 3000.0);
    assert!(h.ui.state.keymap.curved, "curved by default");
    menu_line(&mut h, crate::menu::COMMANDS_MENU, "Curved screen");
    run_ms(&mut h, 100.0);
    assert!(!h.ui.state.keymap.curved);
    let r = h.rect(h.ui.state.screen);
    // The picture's own corner: the CPC's border color when flat.
    let k = (r.width() / 768.0).min(r.height() / 544.0);
    let (left, top) = (r.center_x() - 384.0 * k, r.center_y() - 272.0 * k);
    let corner = |h: &mut Headless<App>| {
        let c = h.pixel(left as i32 + 3, top as i32 + 3);
        (c.r(), c.g(), c.b())
    };
    let flat = corner(&mut h);
    let text = yellow(&mut h);
    shot(&mut h, "flat");
    menu_line(&mut h, crate::menu::COMMANDS_MENU, "Curved screen");
    run_ms(&mut h, 100.0);
    assert!(h.ui.state.keymap.curved);
    shot(&mut h, "curved");
    assert_ne!(flat, (0, 0, 0), "flat: the border reaches the corner");
    assert_eq!(corner(&mut h), (0, 0, 0), "curved: the corner is rounded off");
    let bent = yellow(&mut h);
    assert!(bent > text / 2, "the CPC's text still shows: {text} -> {bent}");
}


/// Joystick on: a drag on the CPC picture steers 8 ways, a tap fires, a second finger holds fire;
/// a drag that starts beside the picture does nothing; lifting lets everything go.
#[test]
fn a_drag_on_the_picture_steers_the_joystick_and_a_tap_fires() {
    let mut h = host(1280, 800);
    run_ms(&mut h, 200.0);
    let r = h.rect(h.ui.state.screen);
    let (x, y) = (r.center_x(), r.center_y());
    let move_to = |h: &mut Headless<App>, kind: drawnui::PointerKind, x: f32, y: f32| {
        let t = h.time_ms();
        h.ui.pointer(kind, x, y, t);
        run_ms(h, 60.0);
    };
    move_to(&mut h, drawnui::PointerKind::Down, x, y);
    move_to(&mut h, drawnui::PointerKind::Move, x + 60.0, y);
    assert!(held(&h, "JoystickRight") && !held(&h, "JoystickUp"), "a drag right does not steer right");
    move_to(&mut h, drawnui::PointerKind::Move, x + 60.0, y - 60.0);
    assert!(held(&h, "JoystickRight") && held(&h, "JoystickUp"), "a drag up-right does not steer up-right");
    // Back the other way: the point it steers from followed the finger, so it turns at once.
    move_to(&mut h, drawnui::PointerKind::Move, x, y - 60.0);
    assert!(held(&h, "JoystickLeft") && !held(&h, "JoystickRight"), "turning back does not steer back");
    move_to(&mut h, drawnui::PointerKind::Up, x, y - 60.0);
    run_ms(&mut h, 100.0);
    for key in ["JoystickUp", "JoystickDown", "JoystickLeft", "JoystickRight", "JoystickFire1"] {
        assert!(!held(&h, key), "{key} stays down after the finger lifted");
    }
    // A tap fires once.
    move_to(&mut h, drawnui::PointerKind::Down, x, y);
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Up, x, y, t);
    h.frame_after(20.0);
    let fired = held(&h, "JoystickFire1");
    run_ms(&mut h, 200.0);
    assert!(fired, "a tap does not fire");
    assert!(!held(&h, "JoystickFire1"), "fire stays down after a tap");
    // A second finger holds fire while the first steers.
    let t = h.time_ms();
    h.ui.pointer_touch(drawnui::PointerKind::Down, x, y, t);
    run_ms(&mut h, 60.0);
    let t = h.time_ms();
    h.ui.pointer_finger(2, drawnui::PointerKind::Down, x + 100.0, y + 100.0, t);
    h.ui.pointer_touch(drawnui::PointerKind::Move, x - 60.0, y, t);
    run_ms(&mut h, 60.0);
    assert!(held(&h, "JoystickLeft") && held(&h, "JoystickFire1"), "a second finger does not hold fire");
    let t = h.time_ms();
    h.ui.pointer_finger(2, drawnui::PointerKind::Up, x + 100.0, y + 100.0, t);
    h.ui.pointer_touch(drawnui::PointerKind::Up, x - 60.0, y, t);
    run_ms(&mut h, 200.0);
    assert!(!held(&h, "JoystickLeft") && !held(&h, "JoystickFire1"), "keys stay down after both fingers lifted");
    // Under the picture (the drawn keyboard is hidden): it steers there too.
    move_to(&mut h, drawnui::PointerKind::Down, x, r.bottom - 40.0);
    move_to(&mut h, drawnui::PointerKind::Move, x + 60.0, r.bottom - 40.0);
    assert!(held(&h, "JoystickRight"), "a drag under the picture does not steer");
    move_to(&mut h, drawnui::PointerKind::Up, x + 60.0, r.bottom - 40.0);
    run_ms(&mut h, 100.0);
    // Beside the picture (the black at its sides): nothing.
    move_to(&mut h, drawnui::PointerKind::Down, r.left + 2.0, y);
    move_to(&mut h, drawnui::PointerKind::Move, r.left + 80.0, y);
    assert!(!held(&h, "JoystickRight"), "a drag beside the picture steers");
    move_to(&mut h, drawnui::PointerKind::Up, r.left + 80.0, y);
}

#[test]
fn the_464_starts_and_saves_to_its_disk_drive() {
    use crate::typing::Model;
    let folder = std::env::temp_dir().join(format!("drawncpc-464-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("data.dsk");
    std::fs::write(&file, blank_data_disk()).unwrap();
    let disk = crate::Disk { image: std::fs::read(&file).unwrap(), path: file.clone() };
    let mut h = Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    h.ui.state.set_model(Model::English464);
    run_ms(&mut h, 3000.0);
    shot(&mut h, "cpc464");
    assert!(yellow(&mut h) > 200, "the 464 did not start");
    // AMSDOS on the 464, as with the DDI-1: BASIC 1.0 saves to the disk.
    h.ui.state.typer.type_line("10 print \"saved\"");
    run_ms(&mut h, 3000.0);
    h.ui.state.typer.type_line("save \"hello\"");
    run_ms(&mut h, 8000.0);
    let saved = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
    assert!(saved.contains("HELLO   BAS"), "the 464 did not save to its disk");
    h.ui.state.set_model(Model::French464);
    run_ms(&mut h, 3000.0);
    shot(&mut h, "cpc464_french");
    assert!(yellow(&mut h) > 200, "the French 464 did not start");
    assert_eq!(crate::typing::char_of("Q", false), Some('a'), "the French 464 is not AZERTY");
    h.ui.state.set_model(Model::English);
    let _ = std::fs::remove_dir_all(&folder);
}
