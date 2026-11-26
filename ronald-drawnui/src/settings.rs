//! Settings: the sections at the left (at the top on a narrow window), the chosen one's options
//! beside them. Keyboard: the PC keys of the CPC's special keys and of the menu bar. Joystick: on
//! or off and its keys. Sound: the CPC's and the drive's, and the drive sound's tuning. About.
//! Every key button works the same way: click it, press the new key; Escape keeps the old one.

use drawnui::Detached;
use drawnui::prelude::*;

use crate::joystick::{self, key_label};
use crate::keys::KEYS;
use crate::menu::BUTTON_HOVER;
use crate::tools::{self, ACCENT, BUTTON, SELECTED};
use crate::typing::Model;
use ronald_core::system::CrtcType;
use crate::App;

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const EDGE: u32 = 0xFF3B4256;
const NAV: u32 = 0xFF1A1D27;
/// A section's options are at most this wide.
const CONTENT_WIDTH: f32 = 560.0;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Section {
    #[default]
    Keyboard,
    Joystick,
    Sound,
}

/// In the order people look for them: the keys first.
const SECTIONS: [(Section, &str); 3] = [(Section::Keyboard, "Keyboard"), (Section::Joystick, "Joystick"), (Section::Sound, "Sound")];

/// A setting that takes a PC key.
#[derive(Clone, Copy, PartialEq)]
pub enum KeySetting {
    /// The key that takes the keyboard to the menu bar.
    Menu,
    /// Row `i` of `keys::KEYS`.
    Cpc(usize),
    /// Input `i` of the joystick.
    Joystick(usize),
}

#[derive(Default)]
pub struct Settings {
    pub section: Section,
    /// The key button waiting for a key.
    pub capturing: Option<KeySetting>,
    /// The Tune drive sound button, where its panel opens.
    pub(crate) tune_button: Handle<SkiaButton>,
    /// The key buttons and the switches of the page, for tests and screen readers' order.
    pub key_buttons: Vec<(KeySetting, Handle<SkiaButton>)>,
    pub switches: Vec<(&'static str, Handle<SkiaSwitch>)>,
}

/// The PC key a setting has now.
fn current(app: &App, setting: KeySetting) -> Option<InputKey> {
    match setting {
        KeySetting::Menu => app.keymap.menu,
        KeySetting::Cpc(i) => app.keymap.keys[i],
        KeySetting::Joystick(i) => app.joystick.keys[i],
    }
}

/// `key` becomes the setting's key, and leaves any other setting that had it.
fn assign(app: &mut App, setting: KeySetting, key: InputKey) {
    // Keys held now were pressed under the old places.
    app.release_all();
    match setting {
        KeySetting::Joystick(i) => {
            app.keymap.free(key);
            app.joystick.assign(i, key);
        }
        KeySetting::Menu => {
            app.joystick.free(key);
            app.keymap.assign(None, Some(key));
        }
        KeySetting::Cpc(i) => {
            app.joystick.free(key);
            app.keymap.assign(Some(i), Some(key));
        }
    }
}

/// Opens Settings over the CPC; the keyboard leaves the CPC while it shows.
pub fn open(app: &mut App, cx: &mut Cx) {
    if app.tools.route == "settings" {
        return;
    }
    if !app.tools.route.is_empty() {
        cx.pop_to_root(app.shell);
    }
    app.settings.capturing = None;
    cx.go_to(app.shell, "settings", true);
    cx.focus(None::<ControlId>);
}

/// Opens Help's page `route` ("help" or "about") over the CPC.
pub fn open_page(app: &mut App, cx: &mut Cx, route: &str) {
    if app.tools.route == route {
        return;
    }
    if !app.tools.route.is_empty() {
        cx.pop_to_root(app.shell);
    }
    cx.go_to(app.shell, route, true);
    cx.focus(None::<ControlId>);
}

pub fn routes(shell: Build<SkiaShell>) -> Build<SkiaShell> {
    shell
        .titles([("settings", "Settings"), ("help", "How to use"), ("about", "About")])
        .route("settings", |app: &mut App, _| page(app))
        .route("help", |_app: &mut App, _| text_page(help_page()))
        .route("about", |_app: &mut App, _| text_page(about_section()))
}

/// A page of text: scrolls, at most `CONTENT_WIDTH` wide.
fn text_page(content: Build<SkiaLayout>) -> Build<SkiaScroll> {
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(tools::PAGE))
        .content(SkiaLayer::new().fill_x().padding((24, 28, 24, 40)).maximum_width_request(CONTENT_WIDTH + 48.0).children(content))
}

fn paragraph(text: &str) -> Build<SkiaLabel> {
    tools::page_text(text).font_size(14).line_height(1.35).text_color(Color::new(TEXT)).fill_x()
}

/// Help > How to use: in the order of a first session (find something, start it, type, play).
fn help_page() -> Build<SkiaLayout> {
    let lines: Vec<Detached> = vec![
        heading("How to use DrawnCPC").into(),
        sub_heading("Find software").into(),
        paragraph("File > From Internet… lists games, demos and music from the Internet Archive, CPC-Power, Genesis8bit and pouet.net. Search or pick a source, open a title, then Play: it downloads, goes into drive A and starts.").into(),
        paragraph("Your own disk or tape: File > Insert disk or tape… (.dsk, .cdt, .tzx, or a .zip holding one). The green Play in the top bar starts what you put in last; File > Recent puts the last ones back.").into(),
        sub_heading("Type").into(),
        paragraph("Click the CPC screen and type: a key gives the CPC the same character as on your PC. The CPC's special keys sit on PC keys: COPY on Left Alt, f1 to f9 on F1 to F9 and on the numeric pad, f0 on numpad 0. Settings > Keyboard moves any of them.").into(),
        paragraph("Settings > Keyboard picks the CPC: the English 6128 (QWERTY) or the French one (AZERTY, with é, è, à, ù and ç). There too, PC keys can go by where they sit instead of what they type, for games that read keys by place (QAOP, WASD).").into(),
        paragraph("COPY copies text from the screen: hold Shift and press the arrows to move the copy cursor onto a name (from a CAT list, say), then press COPY once per letter.").into(),
        paragraph("F10 takes the keyboard to the menus: the arrows and Enter move through them, a title's first letter opens it, Escape gives the keyboard back to the CPC.").into(),
        sub_heading("The CPC's keyboard on screen").into(),
        paragraph("The keyboard button in the top bar shows the 6128's keyboard under the screen. Click or touch its keys; SHIFT and CONTROL stay down for the next key. The keys the CPC holds light up.").into(),
        sub_heading("Joystick").into(),
        paragraph("The arrows move the CPC's joystick and Left Ctrl and Right Ctrl fire, as long as it is on. Settings > Joystick switches it off (the arrows are then the cursor keys) and puts it on other keys.").into(),
        sub_heading("Commands").into(),
        paragraph("Commands > Reset starts the CPC afresh. Cat, Run, |cpm, List and Cls are typed for you, and the lines you typed come back under Typed lately.").into(),
        sub_heading("Saving").into(),
        paragraph("SAVE, a game's high scores and FORMAT go into the disk in drive A. On the desktop they go into its file too, after a copy of the file as it was (name.dsk.bak); in the browser the disk keeps them for the visit.").into(),
        sub_heading("Tapes").into(),
        paragraph("A tape plays in real time, as on the CPC: Play types |TAPE and RUN\" for you, then the loading takes its minutes. The top bar shows how far it is.").into(),
        sub_heading("Debug").into(),
        paragraph("Debug > Freeze stops the CPC where it is. The debugger, the hex editor, the disassembler, the BASIC listing and the chips' screens show and change what is inside.").into(),
    ];
    SkiaStack::new().spacing(8).fill_x().children(lines)
}

fn page(app: &mut App) -> Build<SkiaLayout> {
    app.settings.capturing = None;
    app.settings.key_buttons.clear();
    app.settings.switches.clear();
    let narrow = app.menu.narrow == Some(true);
    let show = |s: Section| move |me: &mut Mut<'_, SkiaLayout>, app: &App| me.set_is_visible(app.settings.section == s);
    let content = SkiaScroll::new().fill().content(
        SkiaLayer::new()
            .fill_x()
            .padding(if narrow { (16, 16, 16, 24) } else { (40, 28, 40, 40) })
            .maximum_width_request(CONTENT_WIDTH + 80.0)
            .children((
                keyboard_section(app).observe(show(Section::Keyboard)),
                joystick_section(app).observe(show(Section::Joystick)),
                sound_section(app).observe(show(Section::Sound)),
            )),
    );
    let nav = SkiaLayout::new()
        .accessibility_role(Aria::RADIO_GROUP)
        .accessibility_label("Settings sections")
        .children(SECTIONS.iter().map(|(s, title)| nav_item(*s, title, narrow)).collect::<Vec<_>>());
    if narrow {
        // The sections in a row above the options.
        SkiaGrid::new().fill().row_definitions("Auto, *").row_spacing(0).background_color(Color::new(tools::PAGE)).children((
            SkiaLayer::new().fill_x().row(0).background_color(Color::new(NAV)).padding((8, 6)).children(nav.layout_type(LayoutType::Row).spacing(4)),
            content.row(1),
        ))
    } else {
        SkiaGrid::new().fill().column_definitions("200, *").column_spacing(0).background_color(Color::new(tools::PAGE)).children((
            SkiaLayer::new().fill().column(0).background_color(Color::new(NAV)).children((
                nav.layout_type(LayoutType::Column).spacing(2).fill_x().padding((8, 12)),
                SkiaShape::new().width_request(1).fill_y().horizontal_options(LayoutOptions::End).background_color(Color::new(EDGE)).accessibility_role(Aria::PRESENTATION),
            )),
            content.column(1),
        ))
    }
}

/// A section's line in the list: selected look for the one shown, lighter under the mouse.
fn nav_item(section: Section, title: &'static str, narrow: bool) -> Build<SkiaShape> {
    let item = SkiaShape::new()
        .corner_radius(6)
        .height_request(36)
        .padding((14, 0))
        .stroke_width(1)
        .accessibility_role(Aria::RADIO)
        .accessibility_label(title)
        .observe(move |me, app: &App| {
            let on = app.settings.section == section;
            me.set_accessibility_is_pressed(Some(on));
            me.set_background_color(Color::new(if on { SELECTED } else { NAV }));
            me.set_stroke_color(if on { Color::new(ACCENT) } else { Color::TRANSPARENT });
        })
        .on_hovered(move |me, app: &mut App, _cx, on| {
            if app.settings.section != section {
                me.set_background_color(Color::new(if on { BUTTON_HOVER } else { NAV }));
            }
        })
        .on_tapped(move |_me, app: &mut App, _cx| {
            app.settings.section = section;
            app.settings.capturing = None;
        })
        .children(SkiaLabel::new(title).font_size(14).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION));
    if narrow { item } else { item.fill_x() }
}

fn heading(text: &str) -> Build<SkiaLabel> {
    tools::page_text(text).font_size(20).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING)
}

fn sub_heading(text: &str) -> Build<SkiaLabel> {
    tools::page_text(text).font_size(15).text_color(Color::new(TEXT)).margin((0, 10, 0, 0)).accessibility_role(Aria::HEADING)
}

fn note(text: &str) -> Build<SkiaLabel> {
    tools::page_text(text).font_size(13).text_color(Color::new(MUTED)).fill_x()
}

/// A setting's line: its name at the left, its control at the right.
fn setting_row(name: impl Into<String>, control: impl Into<Detached>) -> Build<SkiaLayout> {
    SkiaLayer::new().fill_x().height_request(36).children((
        SkiaLabel::new(name.into()).font_size(14).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
        control.into(),
    ))
}

/// A choice among a few: its name, then one button per option, the chosen one selected (a radio
/// group for screen readers and the arrow keys).
fn choice_row<T: Copy + PartialEq + 'static, const N: usize>(name: &'static str, options: [(&'static str, T); N], current: impl Fn(&App) -> T + Copy + 'static, set: impl Fn(&mut App, T) + Copy + 'static) -> Build<SkiaLayout> {
    let buttons: Vec<Detached> = options
        .into_iter()
        .map(|(text, value)| {
            SkiaShape::new()
                .corner_radius(6)
                .height_request(32)
                .padding((12, 0))
                .stroke_width(1)
                .accessibility_role(Aria::RADIO)
                .accessibility_label(text)
                .observe(move |me, app: &App| {
                    let on = current(app) == value;
                    me.set_accessibility_is_pressed(Some(on));
                    me.set_background_color(Color::new(if on { SELECTED } else { BUTTON }));
                    me.set_stroke_color(if on { Color::new(ACCENT) } else { Color::TRANSPARENT });
                })
                .on_hovered(move |me, app: &mut App, _cx, on| {
                    if current(app) != value {
                        me.set_background_color(Color::new(if on { BUTTON_HOVER } else { BUTTON }));
                    }
                })
                .on_tapped(move |_me, app: &mut App, _cx| set(app, value))
                .children(SkiaLabel::new(text).font_size(13).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION))
                .into()
        })
        .collect();
    SkiaStack::new().spacing(6).fill_x().margin((0, 4, 0, 0)).children((
        SkiaLabel::new(name).font_size(14).text_color(Color::new(TEXT)).accessibility_role(Aria::PRESENTATION),
        SkiaWrap::new().spacing(8).accessibility_role(Aria::RADIO_GROUP).accessibility_label(name).children(buttons),
    ))
}

/// The text of a key button.
fn key_text(app: &App, setting: KeySetting) -> String {
    match (app.settings.capturing == Some(setting), current(app, setting)) {
        (true, _) => "Press a key…".into(),
        (_, Some(key)) => key_label(key),
        (_, None) => "None".into(),
    }
}

/// A button showing the PC key of `setting`: click it, then press the key that should do it.
/// Escape keeps the old key (on the ESC row, Escape is the key). `name` is read by screen readers.
fn key_button(setting: KeySetting, name: String) -> Build<SkiaButton> {
    SkiaButton::new("")
        .font_size(13)
        .text_color(Color::new(TEXT))
        .background_color(Color::new(BUTTON))
        .stroke_width(1)
        .corner_radius(6)
        .width_request(150)
        .height_request(30)
        .padding((12, 0))
        .horizontal_options(LayoutOptions::End)
        .vertical_options(LayoutOptions::Center)
        .accessibility_hint("Press it, then press the key that should do this")
        .observe(move |me, app: &App| {
            let capturing = app.settings.capturing == Some(setting);
            let text = key_text(app, setting);
            me.set_accessibility_label(format!("{name}: {text}"));
            me.set_text(text);
            me.set_background_color(Color::new(if capturing { SELECTED } else { BUTTON }));
            me.set_stroke_color(if capturing { Color::new(ACCENT) } else { Color::TRANSPARENT });
        })
        .on_hovered(move |me, app: &mut App, _cx, on| {
            if app.settings.capturing != Some(setting) {
                me.set_background_color(Color::new(if on { BUTTON_HOVER } else { BUTTON }));
            }
        })
        .on_tapped(move |me, app: &mut App, cx| {
            if app.settings.capturing == Some(setting) {
                app.settings.capturing = None;
                return;
            }
            app.settings.capturing = Some(setting);
            // The next key comes to this button, before the canvas's navigation, so Tab, an arrow
            // or Alt can be picked too.
            cx.focus(Some(me.id()));
        })
        .on_key_down(move |_me, app: &mut App, _cx, event| {
            if app.settings.capturing != Some(setting) {
                return false;
            }
            let esc_row = matches!(setting, KeySetting::Cpc(i) if KEYS[i].1 == "Escape");
            if event.key != "Escape" || esc_row {
                assign(app, setting, event.key);
            }
            app.settings.capturing = None;
            true
        })
}

const CLEAR_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M6.4 5L12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4z'/></svg>";

/// A small × that leaves `setting` with no key, shown while it has one.
fn clear_button(setting: KeySetting, name: String) -> Build<SkiaShape> {
    let hint = format!("{name}: no key");
    SkiaShape::new()
        .corner_radius(6)
        .width_request(30)
        .height_request(30)
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(hint.clone())
        .tooltip("No key")
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .children(SkiaSvg::from_string(CLEAR_ICON).width_request(14).height_request(14).tint_color(Color::new(MUTED)).horizontal_options(LayoutOptions::Center).vertical_options(LayoutOptions::Center))
        .on_tapped(move |_me, app: &mut App, _cx| {
        app.release_all();
        match setting {
            KeySetting::Menu => app.keymap.assign(None, None),
            KeySetting::Cpc(i) => app.keymap.assign(Some(i), None),
            KeySetting::Joystick(i) => {
                if let Some(key) = app.joystick.keys[i] {
                    app.joystick.free(key);
                }
            }
        }
        app.settings.capturing = None;
    })
    .observe(move |me, app: &App| {
        let set = current(app, setting).is_some();
        me.set_opacity(if set { 1.0 } else { 0.0 });
        me.set_accessibility_can_interact(Some(set));
    })
}

/// A key setting's line: the name, then Clear and the key button at the right.
fn key_row(app: &mut App, setting: KeySetting, name: &str) -> Build<SkiaLayout> {
    let mut handle = Handle::default();
    let row = setting_row(
        name.to_owned(),
        SkiaRow::new().spacing(8).horizontal_options(LayoutOptions::End).vertical_options(LayoutOptions::Center).children((
            clear_button(setting, name.to_owned()),
            key_button(setting, name.to_owned()).assign(&mut handle),
        )),
    );
    app.settings.key_buttons.push((setting, handle));
    row
}

fn small_button(text: &str, hint: &str, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
    tools::button(text, hint, run).vertical_options(LayoutOptions::Center).accessibility_label(hint)
}

/// A switch line: the name at the left, the switch at the right.
fn switch_row(app: &mut App, name: &'static str, on: bool, set: impl Fn(&mut App, bool) + 'static) -> Build<SkiaLayout> {
    switch_row_following(app, name, on, set, |_| None)
}

/// A switch line whose state can also change elsewhere: `now` gives it, the switch follows.
fn switch_row_following(app: &mut App, name: &'static str, on: bool, set: impl Fn(&mut App, bool) + 'static, now: impl Fn(&App) -> Option<bool> + 'static) -> Build<SkiaLayout> {
    let mut handle = Handle::default();
    let row = setting_row(
        name,
        SkiaSwitch::new()
            .default_value(on)
            .observe(move |me, app: &App| {
                if let Some(on) = now(app) {
                    me.set_default_value(on);
                }
            })
            .horizontal_options(LayoutOptions::End)
            .vertical_options(LayoutOptions::Center)
            .accessibility_label(name)
            .on_toggled(move |_me, app: &mut App, _cx, on| set(app, on))
            .assign(&mut handle),
    );
    app.settings.switches.push((name, handle));
    row
}

fn keyboard_section(app: &mut App) -> Build<SkiaLayout> {
    let shown = app.keymap.shown;
    let mut rows: Vec<Detached> = vec![
        heading("Keyboard").into(),
        sub_heading("The CPC").into(),
        choice_row(
            "CPC model",
            [("English 6128 (QWERTY)", Model::English), ("French 6128 (AZERTY)", Model::French)],
            |app| app.keymap.model,
            |app, model| app.set_model(model),
        )
        .into(),
        note("The French 6128 has its own ROMs: an AZERTY keyboard and its accented letters (é, è, à, ù, ç). Changing the model restarts the CPC.").into(),
        choice_row(
            "CRTC type",
            [
                ("0 (HD6845S, UM6845)", CrtcType::Type0),
                ("1 (UM6845R)", CrtcType::Type1),
                ("2 (MC6845)", CrtcType::Type2),
                ("4 (AMS40226)", CrtcType::Type4),
            ],
            |app| app.keymap.crtc,
            |app, crtc| app.set_crtc(crtc),
        )
        .into(),
        note("The video chip of your CPC: most CPCs have type 0 or 1, late cost-down models type 4. Demos and games that test the CRTC run as on that chip. Changing it restarts the CPC.").into(),
        choice_row(
            "PC keys go by",
            [("What they type", false), ("Where they sit", true)],
            |app| app.keymap.by_place,
            |app, by_place| {
                app.release_all();
                app.keymap.set_by_place(by_place);
            },
        )
        .into(),
        note("What they type: the CPC gets the character your PC types, whatever its layout. Where they sit: the CPC key in the same place, for games that read keys by place (QAOP, WASD).").into(),
        sub_heading("On screen").into(),
        switch_row_following(app, "CPC keyboard on screen", shown, |app, on| app.keymap.set_shown(on), |app| Some(app.keymap.shown)).into(),
        note("The 6128's keyboard under the CPC screen, also shown and hidden by the keyboard button in the top bar.").into(),
        sub_heading("Menu bar").into(),
        note("This key takes the keyboard from the CPC to the menus; Escape gives it back.").into(),
        key_row(app, KeySetting::Menu, "Menu bar").into(),
        sub_heading("CPC keys").into(),
        note("These CPC keys type no character: pick the PC key each one sits on. Click a key, then press the new one; Escape keeps the old one.").into(),
    ];
    for (i, (name, _, _)) in KEYS.iter().enumerate() {
        if *name == "f0" {
            rows.push(sub_heading("Function keys").into());
            rows.push(note("f0 to f9 are also the PC's numeric pad.").into());
        }
        rows.push(key_row(app, KeySetting::Cpc(i), name).into());
    }
    rows.push(
        SkiaRow::new()
            .margin((0, 12, 0, 0))
            .children(small_button("Reset to defaults", "Puts every key of this page back where it started", |app: &mut App, _cx| {
                app.release_all();
                app.keymap.reset();
                app.settings.capturing = None;
            }))
            .into(),
    );
    SkiaStack::new().spacing(6).fill_x().children(rows)
}

fn joystick_section(app: &mut App) -> Build<SkiaLayout> {
    let on = app.joystick.on;
    let mut rows: Vec<Detached> = vec![
        heading("Joystick").into(),
        note("While it is on, these keys move the CPC's joystick instead of typing; off, the arrows are the CPC's cursor keys.").into(),
        switch_row(app, "Use joystick", on, |app, on| {
            // Keys held now were pressed under the other places.
            app.release_all();
            app.joystick.set_on(on);
        })
        .into(),
        sub_heading("Keys").into(),
    ];
    for (i, (name, _, _)) in joystick::ACTIONS.iter().enumerate() {
        rows.push(key_row(app, KeySetting::Joystick(i), name).into());
    }
    rows.push(
        SkiaRow::new()
            .margin((0, 12, 0, 0))
            .children(small_button("Reset to defaults", "Puts the arrows, Left Ctrl and Right Ctrl back", |app: &mut App, _cx| {
                app.release_all();
                for (_, _, key) in joystick::ACTIONS {
                    app.keymap.free(key);
                }
                app.joystick.reset();
                app.settings.capturing = None;
            }))
            .into(),
    );
    SkiaStack::new().spacing(6).fill_x().children(rows)
}

fn sound_section(app: &mut App) -> Build<SkiaLayout> {
    let (chip, drive) = (app.sound.chip_on, app.sound.drive_on);
    let chip = switch_row(app, "CPC sound", chip, |app, on| app.sound.set_chip_on(on));
    let drive = switch_row(app, "Drive sound", drive, |app, on| app.sound.set_drive_on(on));
    SkiaStack::new().spacing(6).fill_x().children((
        heading("Sound"),
        chip,
        drive,
        note("The disk drive's motor and head, as a real drive sounds."),
        SkiaRow::new().margin((0, 8, 0, 0)).children(
            small_button("Tune drive sound…", "Opens the drive sound's tuning", |app: &mut App, cx| {
                let anchor = app.settings.tune_button.into();
                crate::tune::open(app, cx, anchor);
            })
            .assign(&mut app.settings.tune_button),
        ),
    ))
}

fn about_section() -> Build<SkiaLayout> {
    SkiaStack::new().spacing(8).fill_x().children((
        SkiaRow::new().spacing(14).children((
            SkiaImage::new("assets/app-icon.png").width_request(48).height_request(48).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
            SkiaStack::new().spacing(2).vertical_options(LayoutOptions::Center).children((heading("DrawnCPC"), note(&format!("Version {}", env!("CARGO_PKG_VERSION"))))),
        )),
        tools::page_text("An Amstrad CPC 6128 emulator for the desktop and the browser, drawn with DrawnUI for Rust. Disks and tapes from the Internet Archive, CPC-Power, Genesis8bit and pouet.net, or your own.")
            .font_size(14)
            .line_height(1.3)
            .text_color(Color::new(TEXT))
            .fill_x(),
        sub_heading("Credits"),
        note("The emulation core is based on Ronald by Marc Dominik Migge (MIT license) and reworked for DrawnCPC: the Z80's interrupts and timing, the CRTC's frames, the AY sound chip, the disk controller, tapes. Sound comes from the psg crate. The .YM tune player is ST-Sound by Arnaud Carré (MIT license). The CRTC follows the technical information of the Amstrad CPC CRTC Compendium by Longshot (CC BY-NC-ND). Amstrad allows the CPC ROMs to be shipped with emulators."),
        SkiaRow::new().spacing(8).margin((0, 8, 0, 0)).children((
            small_button("DrawnCPC on GitHub", "Opens DrawnCPC's source on GitHub in the browser", |_app: &mut App, cx| cx.open_url("https://github.com/taublast/DrawnCPC"))
                // The repository is private for now: the public site shows no link that answers 404.
                .is_visible(!cfg!(target_os = "emscripten")),
            small_button("DrawnUI", "Opens drawnui.net in the browser", |_app: &mut App, cx| cx.open_url("https://drawnui.net")),
            small_button("Ronald", "Opens Ronald's page in the browser", |_app: &mut App, cx| cx.open_url("https://github.com/mdm/ronald")),
        )),
    ))
}
