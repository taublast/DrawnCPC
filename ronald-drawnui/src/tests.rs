//! The top bar's menus, headless: mouse and keyboard, wide and narrow, the recent lines, and the
//! keyboard going back to the CPC after every menu.

use drawnui::App as _;
use drawnui::prelude::*;
use drawnui::testing::Headless;

use crate::App;
use crate::menu::HAMBURGER;

fn host(width: i32, height: i32) -> Headless<App> {
    let mut h = Headless::new(crate::ui(None, None), width, height, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    run_ms(&mut h, 2000.0);
    h
}

fn run_ms(h: &mut Headless<App>, ms: f64) {
    for _ in 0..(ms / 20.0) as usize {
        h.frame_after(20.0);
    }
}

fn click(h: &mut Headless<App>, id: impl Into<ControlId>) {
    let r = h.rect(id.into());
    assert!(!r.is_empty(), "nothing to click: not laid out");
    let t = h.time_ms();
    h.ui.pointer(drawnui::PointerKind::Down, r.center_x(), r.center_y(), t);
    h.ui.pointer(drawnui::PointerKind::Up, r.center_x(), r.center_y(), t + 50.0);
    run_ms(h, 40.0);
}

/// DRAWNCPC_SHOTS=<folder>: saves `name`.png there, to look at the menus.
fn shot(h: &mut Headless<App>, name: &str) {
    if let Ok(folder) = std::env::var("DRAWNCPC_SHOTS") {
        h.save_png(&format!("{folder}/{name}.png"));
    }
}

fn shown(h: &Headless<App>, id: impl Into<ControlId>) -> bool {
    h.ui.tree.base(id).is_some_and(|b| b.p.is_visible)
}

fn key(h: &mut Headless<App>, code: &str) -> bool {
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
    let commands = h.ui.state.menu.titles[1];
    click(&mut h, commands);
    assert_eq!(h.ui.state.menu.open, Some(1));
    shot(&mut h, "commands");
    let cls = h.ui.state.menu.items[3];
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
    let recent = h.ui.state.menu.titles[2];
    click(&mut h, recent);
    shot(&mut h, "recent");
    // The line, then Clear recent.
    assert_eq!(h.ui.state.menu.items.len(), 2);
    let line = h.ui.state.menu.items[0];
    click(&mut h, line);
    run_ms(&mut h, 600.0);
    assert!(h.ui.state.typer.is_idle(), "the recent line was not typed");
    assert_eq!(h.ui.state.recent.items, ["cls"]);
}

#[test]
fn keyboard_f10_arrows_and_enter_run_a_command() {
    let mut h = host(1280, 800);
    assert!(key(&mut h, "F10"));
    assert_eq!(h.ui.state.menu.bar_title, Some(0));
    key(&mut h, "ArrowRight");
    assert_eq!(h.ui.state.menu.bar_title, Some(1));
    key(&mut h, "Enter");
    key(&mut h, "ArrowDown");
    shot(&mut h, "keyboard");
    key(&mut h, "ArrowUp");
    assert_eq!((h.ui.state.menu.open, h.ui.state.menu.highlighted), (Some(1), Some(0)));
    key(&mut h, "ArrowDown");
    key(&mut h, "ArrowDown");
    key(&mut h, "ArrowDown");
    assert_eq!(h.ui.state.menu.highlighted, Some(3));
    let before = yellow(&mut h);
    key(&mut h, "Enter");
    assert_eq!(h.ui.state.menu.open, None);
    run_ms(&mut h, 1500.0);
    assert!(yellow(&mut h) < before / 10, "Cls from the keyboard did not clear the screen");
    assert!(key(&mut h, "KeyA"), "the keyboard did not come back to the CPC");
}

#[test]
fn escape_leaves_the_menus_and_the_cpc_gets_its_keys_again() {
    let mut h = host(1280, 800);
    key(&mut h, "F10");
    key(&mut h, "Enter");
    assert!(h.ui.state.menu.open.is_some());
    key(&mut h, "Escape");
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
    let commands = h.ui.state.menu.titles[1];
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
