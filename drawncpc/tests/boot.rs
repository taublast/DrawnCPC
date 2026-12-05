//! Boots the CPC headless, types CAT and checks the screen shows the disk's directory: the whole
//! path (ROMs, frame loop, keyboard, disk, screen) works. DRAWNCPC_SHOT=<file.png> saves the frame.

use drawnui::App as _;
use drawnui::testing::Headless;
use drawnui::prelude::Modifiers;
use drawncpc::{Disk, ui};

fn run_ms(h: &mut Headless<drawncpc::App>, ms: f64) {
    for _ in 0..(ms / 20.0) as usize {
        h.frame_after(20.0);
    }
}

fn key(h: &mut Headless<drawncpc::App>, code: &str) {
    // A quick tap, down and up in one frame: the CPC still sees it.
    h.key_down(code, Modifiers::default());
    h.key_up(code, Modifiers::default());
    run_ms(h, 100.0);
}

#[test]
fn boots_and_lists_the_disk() {
    let disk = std::env::var("DRAWNCPC_DISK").ok().map(|p| Disk { image: std::fs::read(&p).unwrap(), path: p.into() });
    let mut h = Headless::new(ui(disk, None, None), 1280, 800, 1.0);
    h.frame();
    // The desktop host reads the registered font itself; headless it is handed in.
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    h.frame_after(20.0);
    run_ms(&mut h, 3000.0);
    // The screen is black before the CPC drew; the boot screen is blue (ink 1 on the default palette).
    let boot = h.pixel(640, 300);
    for code in ["KeyC", "KeyA", "KeyT", "Enter"] {
        key(&mut h, code);
    }
    run_ms(&mut h, 2000.0);
    if let Ok(path) = std::env::var("DRAWNCPC_SHOT") {
        h.save_png(&path);
    }
    assert_ne!(boot, drawnui::skia::Color::BLACK, "the CPC screen stayed black");
    // CAT answered: yellow text on the line under the typed command ("Drive A: ..."), which
    // stays blue when the keys never reached the CPC. A band of rows, as the line's place
    // follows the picture's scale.
    let mut yellow = |y: i32| (225..560).filter(|&x| {
        let c = h.pixel(x, y);
        c.r() > 200 && c.g() > 200 && c.b() < 100
    }).count();
    assert!((390..430).any(|y| yellow(y) > 20), "CAT printed nothing: the keys did not reach the CPC");
}
