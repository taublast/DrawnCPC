//! The drive sound's tuning panel: a slider per setting with its value, a test that runs the
//! motor and seeks across the disk without one, defaults, and Done. Changes are heard at once
//! and kept when the panel closes.

use drawnui::prelude::*;

use crate::App;
use crate::drive_sound::KNOBS;
use crate::menu::BUTTON_HOVER;

const PANEL: u32 = 0xFF262B3B;
const EDGE: u32 = 0xFF3B4256;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const ACCENT: u32 = 0xFF6EA8FE;
const BUTTON: u32 = 0xFF2B3042;

#[derive(Default)]
pub struct TuneState {
    pub popup: Option<PopupId>,
    values: Vec<Handle<SkiaLabel>>,
    sliders: Vec<Handle<SkiaSlider>>,
}

fn value_text(i: usize, value: f32) -> String {
    let k = &KNOBS[i];
    if k.step < 1.0 { format!("{value:.1} {}", k.unit) } else { format!("{value:.0} {}", k.unit) }
}

/// Opens the panel under `anchor` (the Sound title, or the hamburger on a narrow window).
pub fn open(app: &mut App, cx: &mut Cx, anchor: ControlId) {
    if let Some(popup) = app.tune.popup.take() {
        cx.close_popup_window(popup);
    }
    let (mut values, mut sliders) = (Vec::new(), Vec::new());
    let rows: Vec<Build<SkiaLayout>> = KNOBS
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let value = app.sound.drive.knob(i);
            let (mut value_handle, mut slider_handle) = (Handle::default(), Handle::default());
            let row = SkiaStack::new().spacing(0).fill_x().children((
                SkiaLayer::new().fill_x().children((
                    SkiaLabel::new(k.name).font_size(13).text_color(Color::new(TEXT)).accessibility_role(Aria::PRESENTATION),
                    SkiaLabel::new(value_text(i, value))
                        .font_size(13)
                        .text_color(Color::new(MUTED))
                        .horizontal_options(LayoutOptions::End)
                        .accessibility_role(Aria::PRESENTATION)
                        .assign(&mut value_handle),
                )),
                SkiaSlider::new()
                    .min(k.min)
                    .max(k.max)
                    .step(k.step)
                    .end(value)
                    .fill_x()
                    .track_selected_color(Color::new(ACCENT))
                    .accessibility_label(k.name)
                    .on_end_changed(move |_me, app: &mut App, cx, value| {
                        app.sound.drive.set_knob(i, value);
                        if let Some(mut label) = cx.get_mut(app.tune.values[i]) {
                            label.set_text(value_text(i, value));
                        }
                    })
                    .assign(&mut slider_handle),
            ));
            values.push(value_handle);
            sliders.push(slider_handle);
            row
        })
        .collect();
    let panel = SkiaShape::new()
        .corner_radius(10)
        .background_color(Color::new(PANEL))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1.5)
        .width_request(360)
        .padding((18, 14))
        .accessibility_role(Aria::DIALOG)
        .accessibility_label("Drive sound")
        .accessibility_modal(true)
        .children(SkiaStack::new().spacing(10).fill_x().children((
            SkiaLabel::new("Drive sound").font_size(15).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING),
            SkiaLabel::new("Tune it by ear: Play test runs the motor and seeks across the disk.").font_size(12).text_color(Color::new(MUTED)).fill_x(),
            SkiaStack::new().spacing(6).fill_x().children(rows),
            SkiaRow::new().spacing(8).horizontal_options(LayoutOptions::End).margin((0, 6, 0, 0)).children((
                button("Play test", "Runs the drive for three seconds: motor, a seek out and back, reading", |app: &mut App, _cx| {
                    app.drive_test = Some(0.0);
                }),
                button("Defaults", "Puts every setting back to its starting value", |app: &mut App, cx| defaults(app, cx)),
                button("Done", "Closes the panel and keeps the settings", |app: &mut App, cx| {
                    if let Some(popup) = app.tune.popup {
                        cx.close_popup_window(popup);
                    }
                }),
            )),
        )));
    (app.tune.values, app.tune.sliders) = (values, sliders);
    // The keys leave the CPC while the panel is open (Escape closes it, Tab moves in it).
    cx.focus(None::<ControlId>);
    app.tune.popup = Some(cx.open_popup_window(panel, anchor, PopupWindowOptions { cpu: true, ..Default::default() }));
}

fn defaults(app: &mut App, cx: &mut Cx) {
    for (i, k) in KNOBS.iter().enumerate() {
        app.sound.drive.set_knob(i, k.default);
        if let Some(mut slider) = cx.get_mut(app.tune.sliders[i]) {
            slider.set_end(k.default);
        }
        if let Some(mut label) = cx.get_mut(app.tune.values[i]) {
            label.set_text(value_text(i, k.default));
        }
    }
}

/// A button of the panel: lighter under the mouse.
fn button(text: &str, hint: &str, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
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

/// The panel closed (Done, Escape, a click outside): the settings are kept, the keys go back to
/// the CPC.
pub fn popup_closed(app: &mut App, id: PopupId, cx: &mut Cx) {
    if app.tune.popup == Some(id) {
        app.tune.popup = None;
        app.sound.save();
        cx.focus(Some(app.screen));
    }
}
