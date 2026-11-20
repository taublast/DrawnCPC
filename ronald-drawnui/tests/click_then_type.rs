//! A click on the CPC screen gives it the keyboard, and it keeps it: the keys typed next reach
//! the CPC (the canvas gives the focus to whoever took the completed tap).

use drawnui::App as _;
use drawnui::prelude::Modifiers;
use drawnui::testing::Headless;

#[test]
fn a_click_on_the_screen_keeps_the_keyboard() {
    let mut h = Headless::new(ronald_drawnui::ui(None, None, None), 1280, 800, 1.0);
    h.frame();
    h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
    h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
    for _ in 0..50 {
        h.frame_after(20.0);
    }
    // A plain click: down and up at once, a tap.
    h.ui.pointer(drawnui::PointerKind::Down, 640.0, 400.0, h.time_ms());
    h.ui.pointer(drawnui::PointerKind::Up, 640.0, 400.0, h.time_ms() + 50.0);
    for _ in 0..5 {
        h.frame_after(20.0);
    }
    for code in ["KeyC", "KeyA", "KeyT"] {
        assert!(h.key_down(code, Modifiers::default()), "{code} did not reach the CPC screen");
        h.key_up(code, Modifiers::default());
        h.frame_after(20.0);
    }
}
