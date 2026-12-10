//! The CPC screen: draws the emulator's last frame, scaled to fit, and takes the keyboard.
//! While it has the focus every key goes to the CPC (Tab, Escape and Enter included), except the
//! function keys and Alt, which stay the app's (the menus).

use drawnui::prelude::*;
use drawnui::skia::runtime_effect::ChildPtr;
use drawnui::skia::{Data, FilterMode, Image, MipmapMode, Paint, RuntimeEffect, SamplingOptions, TileMode};
use drawncpc_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};

/// A key event for the CPC, in the order the host sent them.
pub enum KeyInput {
    /// The key, and whether Alt was held.
    Down(InputKey, bool),
    Up(InputKey),
    /// The character the key just pressed types on the PC's keyboard layout.
    Text(String),
}

/// The CTM644's curved glass. The faceplate is a sphere (radius `r`) seen from a desk (distance `d`,
/// both in half-diagonals of the picture): a point at distance `x` from the center bulges `z` toward the
/// viewer and looks `d / (d - z)` times further out, so the picture's edges bow out and its corners
/// round off. Each CPC pixel is drawn whole with only its edge blended over one screen pixel (`s` =
/// screen pixels per CPC pixel; `s = 1` gives plain bilinear, the smoothed look), then the
/// tube's look: edges darker than the center (the beam lands slanted there), rounded corners of the
/// tube's opening, and a faint reflection of the room on the glass.
const CURVED_SKSL: &str = "
uniform shader img;
uniform float2 center;
uniform float hd;
uniform float2 half_size;
uniform float2 tsize;
uniform float k;
uniform float s;
uniform float r;
uniform float d;
uniform float g0;
uniform float px;
float bulge(float2 q) { return d / (d - (r - sqrt(r * r - dot(q, q)))); }
half4 main(float2 p) {
    float2 q = (p - center) / hd;
    float2 x = q * bulge(q) / g0;
    float rc = 0.07;
    float2 e = abs(x) - half_size + rc;
    float edge = length(max(e, 0.0)) + min(max(e.x, e.y), 0.0) - rc;
    float inside = clamp(0.5 - edge / px, 0.0, 1.0);
    float2 t = x * hd / k + tsize * 0.5;
    float2 f = fract(t) - 0.5;
    float m = 0.5 - 0.5 / s;
    half3 c = img.eval(floor(t) + (f - clamp(f, -m, m)) * s + 0.5).rgb;
    c *= half(1.0 - 0.22 * dot(x, x));
    float2 g = q - float2(-0.38, -0.42);
    c += half(0.045 * exp(-dot(g, g) * 7.0));
    return half4(c * half(inside), 1.0);
}";

/// The curve of the glass, in half-diagonals of the picture. The 14" tube's radius was never
/// published: a standard spherical panel scaled to its 34 cm visible diagonal gives 55 cm; the picture is
/// about 27 x 20 cm (17 cm half-diagonal), seen from 60 cm (DIN 66234: 50 to 70 cm). Corners of the
/// opening rounded by about 5 % of its height.
const GLASS_RADIUS: f32 = 55.0 / 17.0;
const VIEW_DISTANCE: f32 = 60.0 / 17.0;

thread_local! {
    static CURVED: Option<RuntimeEffect> = RuntimeEffect::make_for_shader(CURVED_SKSL, None)
        .map_err(|e| eprintln!("drawncpc: curved screen shader: {e}"))
        .ok();
}

pub struct Screen {
    pub frame: Option<Image>,
    /// Blended (bilinear) pixels instead of the CPC's own.
    pub smooth: bool,
    /// Drawn on the CTM644's curved glass instead of flat.
    pub curved: bool,
    /// Keys since the last emulator step.
    pub keys: Vec<KeyInput>,
    /// The screen lost the keyboard: every CPC key is released.
    pub focus_lost: bool,
}

impl Screen {
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> Build<Screen> {
        Build::new(Screen { frame: None, smooth: false, curved: true, keys: Vec::new(), focus_lost: false }).can_be_focused(true)
    }

    /// The picture on curved glass; false when the shader cannot be made (then it is drawn flat).
    fn paint_curved(&self, cx: &mut PaintCx, frame: &Image, dst: Rect, k: f32, linear: SamplingOptions) -> bool {
        let device = cx.canvas.local_to_device_as_3x3().scale_x().abs().max(f32::EPSILON);
        // Bent pixels land between CPC pixels: nearest would shimmer, so each keeps a one-pixel soft edge.
        let s = if self.smooth { 1.0 } else { (k * device).max(1.0) };
        let hd = 0.5 * (dst.width() * dst.width() + dst.height() * dst.height()).sqrt();
        let (r, d) = (GLASS_RADIUS, VIEW_DISTANCE);
        let half = (dst.width() * 0.5 / hd, dst.height() * 0.5 / hd);
        // The bulge at the middle of the left and right edges: the picture's widest point fills the width.
        let g0 = d / (d - (r - (r * r - half.0 * half.0).sqrt()));
        let center = dst.center();
        let uniforms = [center.x, center.y, hd, half.0, half.1, frame.width() as f32, frame.height() as f32, k, s, r, d, g0, 1.0 / (hd * device)];
        let shader = CURVED.with(|effect| {
            let effect = effect.as_ref()?;
            let child = frame.to_shader((TileMode::Clamp, TileMode::Clamp), linear, None)?;
            let bytes: Vec<u8> = uniforms.iter().flat_map(|v| v.to_ne_bytes()).collect();
            effect.make_shader(Data::new_copy(&bytes), &[ChildPtr::from(child)], None)
        });
        let Some(shader) = shader else { return false };
        let mut paint = Paint::default();
        paint.set_shader(shader);
        cx.canvas.draw_rect(dst, &paint);
        true
    }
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
        let linear = SamplingOptions::new(FilterMode::Linear, MipmapMode::None);
        if self.curved && self.paint_curved(cx, frame, dst, k, linear) {
            return;
        }
        let filter = if self.smooth { FilterMode::Linear } else { FilterMode::Nearest };
        cx.canvas.draw_image_rect_with_sampling_options(frame, None, dst, SamplingOptions::new(filter, MipmapMode::None), &Paint::default());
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
            // Every key is the CPC's (the app has no shortcut), but Alt+F4: it closes the window.
            _ if event.key == "F4" && event.modifiers().alt => false,
            KeyKind::Down if !event.repeat => {
                self.keys.push(KeyInput::Down(event.key, event.modifiers().alt));
                true
            }
            KeyKind::Up => {
                self.keys.push(KeyInput::Up(event.key));
                true
            }
            KeyKind::Char if !event.repeat => {
                self.keys.push(KeyInput::Text(event.text.to_owned()));
                true
            }
            // Auto-repeat is the CPC's own.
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
