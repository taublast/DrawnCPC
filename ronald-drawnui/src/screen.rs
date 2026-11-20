//! The CPC screen: draws the emulator's last frame, scaled to fit, and takes the keyboard.
//! While it has the focus every key goes to the CPC (Tab, Escape and Enter included), except the
//! function keys and Alt, which stay the app's (the menus).

use drawnui::prelude::*;
use drawnui::skia::{FilterMode, Image, MipmapMode, Paint, SamplingOptions};
use ronald_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};

pub struct Screen {
    pub frame: Option<Image>,
    /// Keys since the last emulator step: (DOM code, pressed).
    pub keys: Vec<(InputKey, bool)>,
    /// The screen lost the keyboard: every CPC key is released.
    pub focus_lost: bool,
}

impl Screen {
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> Build<Screen> {
        Build::new(Screen { frame: None, keys: Vec::new(), focus_lost: false }).can_be_focused(true)
    }
}

fn is_function_key(key: &str) -> bool {
    key.len() >= 2 && key.starts_with('F') && key[1..].bytes().all(|b| b.is_ascii_digit())
}

impl Control for Screen {
    fn paint(&self, cx: &mut PaintCx) {
        let Some(frame) = &self.frame else { return };
        // The CPC picture keeps its proportions, centered in the room it has.
        let (w, h) = (SCREEN_BUFFER_WIDTH as f32, SCREEN_BUFFER_HEIGHT as f32);
        let r = cx.rect;
        let k = (r.width() / w).min(r.height() / h);
        let (dw, dh) = (w * k, h * k);
        let dst = Rect::from_xywh(r.left + (r.width() - dw) / 2.0, r.top + (r.height() - dh) / 2.0, dw, dh);
        let sampling = SamplingOptions::new(FilterMode::Linear, MipmapMode::None);
        cx.canvas.draw_image_rect_with_sampling_options(frame, None, dst, sampling, &Paint::default());
    }

    /// A press on the screen gives it the keyboard. It takes the press and the tap: the canvas
    /// hands the focus to the control that took the completed tap (one that can be focused) and
    /// clears it for a tap over nothing.
    fn on_gesture(&mut self, cx: &mut GestureCx, gesture: &Gesture) -> Handled {
        match gesture.kind {
            GestureKind::Down => {
                cx.focus();
                Handled::Yes
            }
            GestureKind::Tapped => Handled::Yes,
            _ => Handled::No,
        }
    }

    fn on_key(&mut self, _cx: &mut GestureCx, event: &KeyEvent) -> bool {
        match event.kind {
            // The app's: the function keys, Alt and Alt + a key (the menus).
            _ if is_function_key(event.key) || matches!(event.key, "AltLeft" | "AltRight") || event.modifiers().alt => false,
            KeyKind::Down if !event.repeat => {
                self.keys.push((event.key, true));
                true
            }
            KeyKind::Up => {
                self.keys.push((event.key, false));
                true
            }
            // Auto-repeat is the CPC's own; typed text has no meaning for its matrix.
            _ => true,
        }
    }

    fn on_focus_changed(&mut self, _cx: &mut GestureCx, focused: bool) {
        if !focused {
            self.focus_lost = true;
        }
    }

    fn on_window_focus(&mut self, _cx: &mut GestureCx, active: bool) {
        if !active {
            self.focus_lost = true;
        }
    }

    fn accessibility_role(&self) -> Option<&'static str> {
        Some(Aria::IMG)
    }
}
