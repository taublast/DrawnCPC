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
    click(h, h.ui.state.menu.titles[title]);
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
fn commands_cls_by_mouse_clears_the_screen_and_the_keyboard_comes_back() {
    let mut h = host(1280, 800);
    let before = yellow(&mut h);
    assert!(before > 200, "no boot text to clear: {before}");
    let commands = h.ui.state.menu.titles[crate::menu::MACRO_MENU];
    click(&mut h, commands);
    assert_eq!(h.ui.state.menu.open, Some(crate::menu::MACRO_MENU));
    shot(&mut h, "commands");
    let cls = h.ui.state.menu.items[4];
    click(&mut h, cls);
    assert_eq!(h.ui.state.menu.open, None);
    run_ms(&mut h, 1500.0);
    let after = yellow(&mut h);
    assert!(after < before / 10, "CLS did not clear the screen: {before} -> {after}");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn a_typed_line_shows_in_recent_and_runs_again_from_there() {
    let mut h = host(1280, 800);
    for code in ["KeyC", "KeyL", "KeyS", "Enter"] {
        assert!(key(&mut h, code));
    }
    assert_eq!(h.ui.state.recent.items, ["cls"]);
    let recent = h.ui.state.menu.titles[crate::menu::MACRO_MENU];
    click(&mut h, recent);
    shot(&mut h, "recent");
    // The five macros, the typed line, then Clear typed lines.
    assert_eq!(h.ui.state.menu.items.len(), 7);
    let line = h.ui.state.menu.items[5];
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
    let commands = h.ui.state.menu.titles[crate::menu::MACRO_MENU];
    click(&mut h, commands);
    key(&mut h, "ArrowDown");
    shot(&mut h, "keyboard");
    // Macro's lines: Cat, Run, |cpm, List, Cls.
    key(&mut h, "ArrowDown");
    key(&mut h, "ArrowDown");
    key(&mut h, "ArrowDown");
    key(&mut h, "ArrowDown");
    assert_eq!(h.ui.state.menu.highlighted, Some(4));
    key(&mut h, "Enter");
    assert_eq!(h.ui.state.menu.open, None);
    run_ms(&mut h, 1500.0);
    assert!(yellow(&mut h) < before / 10, "Cls from the keyboard did not clear the screen");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
    // No shortcut of the app's own: F1 to F10 are the CPC's f1 to f9 and f0, Alt opens nothing.
    key(&mut h, "AltLeft");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None), "Alt opened the menus");
    for code in ["F1", "F2", "F5", "F8", "F9", "F10"] {
        assert!(key(&mut h, code), "{code} did not reach the CPC");
        assert_eq!((h.ui.state.menu.open, h.ui.state.menu.bar_title), (None, None), "{code} opened the menus");
    }
    assert!(h.ui.state.joystick.on, "F9 switched the joystick");
}

#[test]
fn escape_leaves_the_menus_and_the_cpc_gets_its_keys_again() {
    let mut h = host(1280, 800);
    let commands = h.ui.state.menu.titles[crate::menu::MACRO_MENU];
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
    let commands = h.ui.state.menu.titles[crate::menu::MACRO_MENU];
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


#[test]
fn sound_menu_switches_and_the_tuning_panel() {
    let mut h = sound_host();
    let sound = h.ui.state.menu.titles[crate::menu::HARDWARE_MENU];
    click(&mut h, sound);
    shot(&mut h, "sound_menu");
    // Reset, the joystick's two, then CPC sound, Drive sound, Tune drive sound…
    assert_eq!(h.ui.state.menu.items.len(), 6);
    let drive = h.ui.state.menu.items[4];
    click(&mut h, drive);
    assert!(!h.ui.state.sound.drive_on);
    click(&mut h, sound);
    let tune = h.ui.state.menu.items[5];
    click(&mut h, tune);
    assert!(h.ui.state.tune.popup.is_some(), "the tuning panel did not open");
    run_ms(&mut h, 100.0);
    shot(&mut h, "tune");
    key(&mut h, "Escape");
    assert!(h.ui.state.tune.popup.is_none(), "Escape did not close the panel");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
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
    let mut h = host(1280, 800);
    assert!(h.ui.state.joystick.on);
    assert_eq!(h.ui.state.joystick.map("ArrowLeft"), Some("JoystickLeft"));
    // Use joystick switches it off: the arrows are cursor keys again.
    menu_line(&mut h, crate::menu::HARDWARE_MENU, "Use joystick");
    assert!(!h.ui.state.joystick.on);
    menu_line(&mut h, crate::menu::HARDWARE_MENU, "Use joystick");
    assert!(h.ui.state.joystick.on);
    // Assign keys: click Fire 1, press Space.
    let joystick = h.ui.state.menu.titles[crate::menu::HARDWARE_MENU];
    click(&mut h, joystick);
    let assign = h.ui.state.menu.items[2];
    click(&mut h, assign);
    assert!(h.ui.state.joystick.popup.is_some(), "the assign panel did not open");
    run_ms(&mut h, 100.0);
    shot(&mut h, "joystick");
    let fire = h.ui.state.joystick_button(4);
    click(&mut h, fire);
    let t = h.time_ms();
    h.ui.key(KeyKind::Down, "Space", "", Modifiers::default(), false);
    h.ui.key(KeyKind::Up, "Space", "", Modifiers::default(), false);
    let _ = t;
    run_ms(&mut h, 40.0);
    assert_eq!(h.ui.state.joystick.map("Space"), Some("JoystickFire1"));
    assert_eq!(h.ui.state.joystick.map("ControlLeft"), None);
    // The button shows the new key and no longer waits for one.
    let button = h.ui.tree.find::<SkiaButton>(fire).unwrap();
    assert_eq!(button.p.text, crate::joystick::key_label("Space"));
    assert_eq!(h.ui.tree.base(fire).and_then(|b| b.p.background_color), Some(Color::new(0xFF2B3042)));
    // Escape while a key waits keeps the old one and leaves the panel open.
    click(&mut h, fire);
    h.ui.key(KeyKind::Down, "Escape", "", Modifiers::default(), false);
    run_ms(&mut h, 40.0);
    assert!(h.ui.state.joystick.popup.is_some(), "Escape while assigning closed the panel");
    assert_eq!(h.ui.state.joystick.map("Space"), Some("JoystickFire1"));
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
    let k = (r.width() / 768.0).min(r.height() / 560.0);
    let (x, y) = (r.center_x() as i32, (r.top + (r.height() - 560.0 * k) / 2.0 + 8.0 * k) as i32);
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

/// RONALD_START_DISK=<dsk>: Start disk (F2) on a real image; DRAWNCPC_SHOTS shows what it started.
#[test]
fn start_disk_on_a_real_image() {
    let Ok(path) = std::env::var("RONALD_START_DISK") else { return };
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
    // RONALD_THEN_KEY=<code>: a key pressed then (a menu choice), and what follows.
    if let Ok(codes) = std::env::var("RONALD_THEN_KEY") {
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
    let mut recent = crate::RecentMedia::load(Some(file.clone()));
    for i in 0..7 {
        recent.add(std::path::Path::new(&format!("d{i}.dsk")), &format!("Disk {i}"));
    }
    // Put in again: back on top, once.
    recent.add(std::path::Path::new("d3.dsk"), "Disk 3");
    let names: Vec<&str> = recent.items.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["Disk 3", "Disk 6", "Disk 5", "Disk 4", "Disk 2"]);
    // Kept across runs.
    let again = crate::RecentMedia::load(Some(file));
    assert_eq!(again.items, recent.items);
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
fn the_hamburger_menus_recent_submenu_opens_level_with_its_line() {
    let mut h = host(480, 700);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into())];
    let hamburger = h.ui.state.menu.hamburger;
    click(&mut h, hamburger);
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
    let mut h = host(480, 700);
    h.popup_windows(true);
    h.ui.state.recent_media.items = vec![("a.dsk".into(), "Disk A".into())];
    let hamburger = h.ui.state.menu.hamburger;
    click(&mut h, hamburger);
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
    let mut recent = crate::RecentMedia::load(None);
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
