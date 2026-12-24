//! Settings: the sections at the left (at the top on a narrow window), the chosen one's options
//! beside them. Keyboard: the PC keys of the CPC's special keys and of the menu bar. Joystick: on
//! or off and its keys. Sound: the CPC's and the drive's, and the drive sound's tuning. About.
//! Every key button works the same way: click it, press the new key; Escape keeps the old one.

use crate::i18n::{n_, tr, trf};
use drawnui::Detached;
use drawnui::prelude::*;

use crate::joystick::{self, key_label};
use crate::keys::KEYS;
use crate::menu::BUTTON_HOVER;
use crate::tools::{self, ACCENT, BUTTON, SELECTED};
use crate::typing::Model;
use drawncpc_core::system::CrtcType;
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
    Hardware,
    Keyboard,
    Joystick,
    Sound,
    Screenshot,
    Language,
}

/// In the order people look for them: the machine first (as in other emulators), then the keys,
/// the language (set once) last.
const SECTIONS: [(Section, &str); 6] = [
    (Section::Hardware, n_("Hardware")),
    (Section::Keyboard, n_("Keyboard")),
    (Section::Joystick, n_("Joystick")),
    (Section::Sound, n_("Sound")),
    (Section::Screenshot, n_("Screenshot")),
    (Section::Language, n_("Language")),
];

/// A setting that takes a PC key.
#[derive(Clone, Copy, PartialEq)]
pub enum KeySetting {
    /// The key that takes the keyboard to the menu bar.
    Menu,
    /// The key that saves a screenshot.
    Screenshot,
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
        KeySetting::Screenshot => app.keymap.screenshot,
        KeySetting::Cpc(i) => app.keymap.keys[i],
        KeySetting::Joystick(i) => app.joystick.keys[i],
    }
}

/// `key` becomes the setting's key (the screenshot's with Alt held when `alt`), and leaves any
/// other setting that had it.
fn assign(app: &mut App, setting: KeySetting, key: InputKey, alt: bool) {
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
        KeySetting::Screenshot => {
            if !alt {
                app.joystick.free(key);
            }
            app.keymap.assign_screenshot(Some(key), alt);
        }
        KeySetting::Cpc(i) => {
            app.joystick.free(key);
            app.keymap.assign(Some(i), Some(key));
        }
    }
}

/// Opens Settings over the screen showing; the keyboard leaves the CPC while it shows.
pub fn open(app: &mut App, cx: &mut Cx) {
    if !crate::screen_over(app, cx, "settings") {
        return;
    }
    app.settings.capturing = None;
    cx.go_to(app.shell, "settings", true);
    cx.focus(None::<ControlId>);
}

/// Opens Help's page `route` ("help" or "about") over the screen showing.
pub fn open_page(app: &mut App, cx: &mut Cx, route: &str) {
    if !crate::screen_over(app, cx, route) {
        return;
    }
    cx.go_to(app.shell, route, true);
    cx.focus(None::<ControlId>);
}

pub fn routes(shell: Build<SkiaShell>) -> Build<SkiaShell> {
    shell
        .titles([("settings", tr("Settings")), ("help", tr("How to use")), ("about", tr("About")), ("whats-new", tr("What's new"))])
        .route("settings", |app: &mut App, _| page(app))
        .route("help", |_app: &mut App, _| text_page(help_page()))
        .route("about", |_app: &mut App, _| text_page(about_section()))
        .route("whats-new", |app: &mut App, _| text_page(whats_new_section(crate::whatsnew::page(app))))
}

/// A page of text: scrolls, a centred column at most `TEXT_PAGE_WIDTH` wide.
fn text_page(content: Build<SkiaLayout>) -> Build<SkiaScroll> {
    SkiaScroll::new().fill().background_color(Color::new(tools::PAGE)).content(
        SkiaLayer::new()
            .fill_x()
            .padding((20, 32, 20, 48))
            .children(content.horizontal_options(LayoutOptions::Center).maximum_width_request(TEXT_PAGE_WIDTH)),
    )
}

const TEXT_PAGE_WIDTH: f32 = 720.0;
/// Cards on the page: a step lighter than it, with a fine edge.
const CARD: u32 = 0xFF272C3A;
const CARD_EDGE: u32 = 0xFF343B4F;

fn paragraph(text: &str) -> Build<SkiaLabel> {
    tools::page_text(text).font_size(14).line_height(1.4).text_color(Color::new(TEXT)).fill_x()
}

/// A page's title and the line under it.
fn hero(title: &str, subtitle: &str) -> Build<SkiaLayout> {
    SkiaStack::new().spacing(6).fill_x().margin((0, 0, 0, 8)).children((
        tools::page_text(title).font_size(28).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING),
        tools::page_text(subtitle).font_size(15).line_height(1.35).text_color(Color::new(MUTED)).fill_x(),
    ))
}

/// A square tile with an icon in the accent colour.
fn icon_tile(svg: &'static str, size: f32) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(size * 0.25)
        .width_request(size)
        .height_request(size)
        .background_color(Color::new(SELECTED))
        .accessibility_role(Aria::PRESENTATION)
        .children(
            SkiaSvg::from_string(svg)
                .width_request(size * 0.55)
                .height_request(size * 0.55)
                .tint_color(Color::new(ACCENT))
                .horizontal_options(LayoutOptions::Center)
                .vertical_options(LayoutOptions::Center),
        )
}

/// A rounded card holding a section.
fn card(content: impl IntoChildren) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(12)
        .fill_x()
        .padding((20, 18))
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(CARD_EDGE))
        .stroke_width(1)
        .children(content)
}

/// A Help topic: its icon, its title and what to know, in a card.
fn topic(icon: &'static str, title: &str, lines: &[&str]) -> Build<SkiaShape> {
    let mut text: Vec<Detached> = vec![tools::page_text(title).font_size(17).text_color(Color::new(ACCENT)).accessibility_role(Aria::HEADING).into()];
    text.extend(lines.iter().map(|l| paragraph(l).into()));
    card(
        SkiaRow::new().spacing(16).fill_x().children((
            icon_tile(icon, 40.0).vertical_options(LayoutOptions::Start),
            SkiaStack::new().spacing(8).fill_x().children(text),
        )),
    )
}

// Material Design icons (Apache 2.0).
const ICON_CLOUD: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M19.35 10.04A7.49 7.49 0 0 0 12 4C9.11 4 6.6 5.64 5.35 8.04A5.994 5.994 0 0 0 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM17 13l-5 5-5-5h3V9h4v4h3z'/></svg>";
const ICON_KEYBOARD: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M20 5H4c-1.1 0-1.99.9-1.99 2L2 17c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm-9 3h2v2h-2V8zm0 3h2v2h-2v-2zM8 8h2v2H8V8zm0 3h2v2H8v-2zm-1 2H5v-2h2v2zm0-3H5V8h2v2zm9 7H8v-2h8v2zm0-4h-2v-2h2v2zm0-3h-2V8h2v2zm3 3h-2v-2h2v2zm0-3h-2V8h2v2z'/></svg>";
const ICON_COPY: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z'/></svg>";
const ICON_MENU: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M3 18h18v-2H3v2zm0-5h18v-2H3v2zm0-7v2h18V6H3z'/></svg>";
const ICON_SCREEN_KEYS: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M21 4H3c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h18c1.1 0 1.99-.9 1.99-2L23 6c0-1.1-.9-2-2-2zm-2 14H5V6h14v12z'/></svg>";
const ICON_MONITOR: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M21 3H3c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h5v2h8v-2h5c1.1 0 1.99-.9 1.99-2L23 5c0-1.1-.9-2-2-2zm0 14H3V5h18v12z'/></svg>";
const ICON_GAMEPAD: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M21 6H3c-1.1 0-2 .9-2 2v8c0 1.1.9 2 2 2h18c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2zm-10 7H8v3H6v-3H3v-2h3V8h2v3h3v2zm4.5 2c-.83 0-1.5-.67-1.5-1.5s.67-1.5 1.5-1.5 1.5.67 1.5 1.5-.67 1.5-1.5 1.5zm4-3c-.83 0-1.5-.67-1.5-1.5S18.67 9 19.5 9s1.5.67 1.5 1.5-.67 1.5-1.5 1.5z'/></svg>";
const ICON_CODE: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M9.4 16.6L4.8 12l4.6-4.6L8 6l-6 6 6 6 1.4-1.4zm5.2 0l4.6-4.6-4.6-4.6L16 6l6 6-6 6-1.4-1.4z'/></svg>";
const ICON_SAVE: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M17 3H5c-1.11 0-2 .9-2 2v14c0 1.1.89 2 2 2h14c1.1 0 2-.9 2-2V7l-4-4zm-5 16c-1.66 0-3-1.34-3-3s1.34-3 3-3 3 1.34 3 3-1.34 3-3 3zm3-10H5V5h10v4z'/></svg>";
const ICON_PLAY: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 14.5v-9l6 4.5-6 4.5z'/></svg>";
const ICON_BUG: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M20 8h-2.81a5.985 5.985 0 0 0-1.82-1.96L17 4.41 15.59 3l-2.17 2.17C12.96 5.06 12.49 5 12 5s-.96.06-1.41.17L8.41 3 7 4.41l1.62 1.63C7.88 6.55 7.26 7.22 6.81 8H4v2h2.09c-.05.33-.09.66-.09 1v1H4v2h2v1c0 .34.04.67.09 1H4v2h2.81c1.04 1.79 2.97 3 5.19 3s4.15-1.21 5.19-3H20v-2h-2.09c.05-.33.09-.66.09-1v-1h2v-2h-2v-1c0-.34-.04-.67-.09-1H20V8zm-6 8h-4v-2h4v2zm0-4h-4v-2h4v2z'/></svg>";
const ICON_CHECK: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41z'/></svg>";

/// Help > How to use: in the order of a first session (find something, start it, type, play).
fn help_page() -> Build<SkiaLayout> {
    SkiaStack::new().spacing(14).fill_x().children((
        hero(tr("How to use DrawnCPC"), tr("From finding a game to looking inside the CPC, in the order you meet it.")),
        topic(ICON_CLOUD, tr("Find software"), &[
            tr("File > From Internet lists games, demos and music from the Internet Archive, CPC-Power, Genesis8bit and pouet.net. Search or pick a source, open a title, then Play: it downloads, goes into drive A and starts."),
            tr("Insert, next to Play, puts the title in drive A without starting it: type CAT to see what is on it, or press the green Play."),
            tr("File > Copy link to this title gives a link that opens DrawnCPC in the browser and starts the title from the Internet you put in. Send it to a friend or put it on a web page. Your own disks have no link."),
            tr("Your own disk or tape: File > Insert disk or tape (.dsk, .cdt, .tzx, or a .zip holding one) puts it in without starting it. Green Play in the top bar starts what you put in last; File > Recent puts the last ones back."),
        ]),
        topic(ICON_KEYBOARD, tr("Type"), &[
            &trf("Click the CPC screen and type: a key gives the CPC the same character as on your PC. The CPC's special keys sit on PC keys: COPY on {key}, f1 to f9 on F1 to F9 and on the numeric pad, f0 on numpad 0. Settings > Keyboard moves any of them.", &[("key", &key_label("AltLeft"))]),
            tr("Settings > Hardware picks the CPC: 6128 or 464, English (QWERTY) or French (AZERTY, with é, è, à, ù and ç), and its CRTC chip. In Settings > Keyboard, PC keys can go by where they sit instead of what they type, for games that read keys by place (QAOP, WASD)."),
        ]),
        topic(ICON_COPY, tr("Copy text from the screen"), &[
            tr("Hold Shift and press the arrows to move the copy cursor onto a name (from a CAT list, say), then press COPY once per letter."),
        ]),
        topic(ICON_MENU, tr("Menus from the keyboard"), &[
            tr("F10 takes the keyboard to the menus: arrows and Enter move through them, a title's first letter opens it, Escape gives the keyboard back to the CPC."),
        ]),
        topic(ICON_SCREEN_KEYS, tr("CPC keyboard on screen"), &[
            tr("The keyboard button in the top bar shows the 6128's keyboard under the screen. Click or touch its keys; SHIFT and CONTROL stay down for the next key. The keys the CPC holds light up."),
        ]),
        topic(ICON_MONITOR, tr("Picture"), &[
            tr("The CPC's picture is drawn as on its own monitor: on curved glass, with rounded corners. Tools > Curved screen switches to a flat picture, Tools > Pixel smoothing blends the CPC's pixels into a softer one. Both are in Settings > Hardware too."),
        ]),
        topic(ICON_GAMEPAD, tr("Joystick"), &[
            &format!(
                "{}{}",
                trf(
                    "Arrows move the CPC's joystick and {fire1} and {fire2} fire, as long as it is on. Settings > Joystick switches it off (arrows are then cursor keys) and puts it on other keys.",
                    &[("fire1", &key_label(joystick::fire()[0])), ("fire2", &key_label(joystick::fire()[1]))]
                ),
                if joystick::mac() { tr(" Fire is on Command rather than Ctrl because macOS keeps Ctrl + arrow for Mission Control and switching desktops.") } else { "" }
            ),
            tr("On the screen too: drag on the CPC picture, or under it, to steer, and tap or click to fire. A second finger, or the right mouse button, holds fire while you steer."),
        ]),
        topic(ICON_CODE, tr("Tools"), &[
            tr("Tools > Reset starts the CPC afresh. Cat, |cpm, List and Cls are typed for you; Run types RUN\" and waits for the program's name. The lines you typed come back under Typed lately."),
        ]),
        topic(ICON_SAVE, tr("Saving"), &[
            tr("SAVE, a game's high scores and FORMAT go into the disk in drive A. On the desktop they go into its file too, after a copy of the file as it was (name.dsk.bak); in the browser the disk keeps them for the visit."),
            tr("File > Save disk as saves the disk in drive A as a .dsk file of your own, with everything written to it: the browser downloads it, the desktop asks where."),
        ]),
        topic(ICON_PLAY, tr("Tapes"), &[
            tr("A tape plays in real time, as on the CPC: Play types |TAPE and RUN\" for you, then the loading takes its minutes. The top bar shows how far it is."),
        ]),
        topic(ICON_BUG, tr("Debug"), &[
            tr("Debug > Hard Pause stops the CPC where it is. The debugger, hex editor, disassembler, BASIC listing and chips' screens show and change what is inside."),
        ]),
    ))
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
                hardware_section(app).observe(show(Section::Hardware)),
                keyboard_section(app).observe(show(Section::Keyboard)),
                joystick_section(app).observe(show(Section::Joystick)),
                sound_section(app).observe(show(Section::Sound)),
                screenshot_section(app).observe(show(Section::Screenshot)),
                language_section().observe(show(Section::Language)),
            )),
    );
    let nav = SkiaLayout::new()
        .accessibility_role(Aria::RADIO_GROUP)
        .accessibility_label(tr("Settings sections"))
        .children(SECTIONS.iter().map(|(s, title)| nav_item(*s, tr(title), narrow)).collect::<Vec<_>>());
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
        (true, _) => tr("Press a key…").into(),
        (_, Some(key)) if setting == KeySetting::Screenshot && app.keymap.screenshot_alt => {
            format!("{}+{}", if crate::joystick::mac() { "Option" } else { "Alt" }, key_label(key))
        }
        (_, Some(key)) => key_label(key),
        (_, None) => tr("None").into(),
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
        .accessibility_hint(tr("Press it, then press the key that should do this"))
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
            // The screenshot takes Alt + a key: Alt alone waits for the key.
            let alt = setting == KeySetting::Screenshot && event.modifiers().alt;
            if alt && matches!(event.key, "AltLeft" | "AltRight") {
                return true;
            }
            let esc_row = matches!(setting, KeySetting::Cpc(i) if KEYS[i].1 == "Escape");
            if event.key != "Escape" || esc_row {
                assign(app, setting, event.key, alt);
            }
            app.settings.capturing = None;
            true
        })
}

pub(crate) const CLEAR_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M6.4 5L12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4z'/></svg>";

/// A small × that leaves `setting` with no key, shown while it has one.
fn clear_button(setting: KeySetting, name: String) -> Build<SkiaShape> {
    let hint = trf("{name}: no key", &[("name", &name)]);
    SkiaShape::new()
        .corner_radius(6)
        .width_request(30)
        .height_request(30)
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(hint.clone())
        .tooltip(tr("No key"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .children(SkiaSvg::from_string(CLEAR_ICON).width_request(14).height_request(14).tint_color(Color::new(MUTED)).horizontal_options(LayoutOptions::Center).vertical_options(LayoutOptions::Center))
        .on_tapped(move |_me, app: &mut App, _cx| {
        app.release_all();
        match setting {
            KeySetting::Menu => app.keymap.assign(None, None),
            KeySetting::Screenshot => app.keymap.assign_screenshot(None, false),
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

fn hardware_section(app: &mut App) -> Build<SkiaLayout> {
    let rows: Vec<Detached> = vec![
        heading(tr("Hardware")).into(),
        choice_row(
            tr("CPC model"),
            [
                (tr("English 6128 (QWERTY)"), Model::English),
                (tr("French 6128 (AZERTY)"), Model::French),
                (tr("English 464 (QWERTY)"), Model::English464),
                (tr("French 464 (AZERTY)"), Model::French464),
            ],
            |app| app.keymap.model,
            |app, model| app.set_model(model),
        )
        .into(),
        note(tr("The French models have their own ROMs: an AZERTY keyboard and its accented letters (é, è, à, ù, ç). The 464 has 64 KB, BASIC 1.0 and one disk drive, as with its DDI-1 interface; games that need 128 KB run on the 6128. Changing the model restarts the CPC.")).into(),
        choice_row(
            tr("CRTC type"),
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
        note(tr("The video chip of your CPC: most CPCs have type 0 or 1, late cost-down models type 4. Demos and games that test the CRTC run as on that chip. Some games and demos are made for type 0 only. Changing it restarts the CPC.")).into(),
        switch_row_following(app, tr("Curved screen"), app.keymap.curved, |app, on| app.keymap.set_curved(on), |app| Some(app.keymap.curved)).into(),
        note(tr("The picture as on the CPC's own monitor: on its bulging glass, with rounded corners, darker edges and a faint reflection. Off: a flat picture. Also in Tools > Curved screen.")).into(),
        switch_row_following(app, tr("Pixel smoothing"), app.keymap.smooth, |app, on| app.keymap.set_smooth(on), |app| Some(app.keymap.smooth)).into(),
        note(tr("The real CPC's picture is small and is enlarged to fill your bigger screen. Off: the CPC's own sharp pixels. On: softer, blended pixels. Also in Tools > Pixel smoothing.")).into(),
    ];
    SkiaStack::new().spacing(6).fill_x().children(rows)
}

fn keyboard_section(app: &mut App) -> Build<SkiaLayout> {
    let shown = app.keymap.shown;
    let mut rows: Vec<Detached> = vec![
        heading(tr("Keyboard")).into(),
        choice_row(
            tr("PC keys go by"),
            [(tr("What they type"), false), (tr("Where they sit"), true)],
            |app| app.keymap.by_place,
            |app, by_place| {
                app.release_all();
                app.keymap.set_by_place(by_place);
            },
        )
        .into(),
        note(tr("What they type: the CPC gets the character your PC types, whatever its layout. Where they sit: the CPC key in the same place, for games that read keys by place (QAOP, WASD).")).into(),
        sub_heading(tr("On screen")).into(),
        switch_row_following(app, tr("CPC keyboard on screen"), shown, |app, on| app.keymap.set_shown(on), |app| Some(app.keymap.shown)).into(),
        note(tr("The 6128's keyboard under the CPC screen, also shown and hidden by the keyboard button in the top bar.")).into(),
        sub_heading(tr("Menu bar")).into(),
        note(tr("This key takes the keyboard from the CPC to the menus; Escape gives it back.")).into(),
        key_row(app, KeySetting::Menu, tr("Menu bar")).into(),
        sub_heading(tr("CPC keys")).into(),
        note(tr("These CPC keys type no character: pick the PC key each one sits on. Click a key, then press the new one; Escape keeps the old one.")).into(),
    ];
    for (i, (name, _, _)) in KEYS.iter().enumerate() {
        if *name == "f0" {
            rows.push(sub_heading(tr("Function keys")).into());
            rows.push(note(tr("f0 to f9 are also the PC's numeric pad.")).into());
        }
        rows.push(key_row(app, KeySetting::Cpc(i), name).into());
    }
    rows.push(
        SkiaRow::new()
            .margin((0, 12, 0, 0))
            .children(small_button(tr("Reset to defaults"), tr("Puts every key of this page back where it started"), |app: &mut App, _cx| {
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
        heading(tr("Joystick")).into(),
        note(tr("While it is on, these keys move the CPC's joystick instead of typing; off, the arrows are the CPC's cursor keys.")).into(),
        switch_row(app, tr("Use joystick"), on, |app, on| {
            // Keys held now were pressed under the other places.
            app.release_all();
            app.joystick.set_on(on);
        })
        .into(),
        sub_heading(tr("Keys")).into(),
    ];
    for (i, (name, _, _)) in joystick::actions().iter().enumerate() {
        rows.push(key_row(app, KeySetting::Joystick(i), tr(name)).into());
    }
    rows.push(
        SkiaRow::new()
            .margin((0, 12, 0, 0))
            .children(small_button(tr("Reset to defaults"), &trf("Puts the arrows, {fire1} and {fire2} back", &[("fire1", &key_label(joystick::fire()[0])), ("fire2", &key_label(joystick::fire()[1]))]), |app: &mut App, _cx| {
                app.release_all();
                for (_, _, key) in joystick::actions() {
                    app.keymap.free(key);
                }
                app.joystick.reset();
                app.settings.capturing = None;
            }))
            .into(),
    );
    SkiaStack::new().spacing(6).fill_x().children(rows)
}

fn screenshot_section(app: &mut App) -> Build<SkiaLayout> {
    let mut rows: Vec<Detached> = vec![
        heading(tr("Screenshot")).into(),
        note(tr("Saves the CPC's picture as a PNG file, without the window around it. Tools > Screenshot does it too.")).into(),
        key_row(app, KeySetting::Screenshot, tr("Take a screenshot")).into(),
        choice_row(
            tr("Size"),
            [(tr("CPC pixels (1:1)"), false), (tr("Doubled (768x544)"), true)],
            |app| app.keymap.screenshot_doubled,
            |app, doubled| app.keymap.set_screenshot_doubled(doubled),
        )
        .into(),
        note(tr("CPC pixels: 384x272 with the border, 768x272 when the picture holds mode 2's thin pixels. Doubled: each CPC pixel drawn 2x2, as the screen shows it.")).into(),
    ];
    #[cfg(not(target_os = "emscripten"))]
    {
        rows.push(sub_heading(tr("Folder")).into());
        rows.push(
            note("")
                .observe(|me, app: &App| {
                    me.set_text(match &app.screenshots.folder {
                        Some(folder) => folder.display().to_string(),
                        None => tr("Not chosen yet: the first screenshot asks where to keep them.").to_owned(),
                    })
                })
                .into(),
        );
        rows.push(
            SkiaRow::new()
                .margin((0, 4, 0, 0))
                .children(small_button(tr("Change folder…"), tr("Picks the folder screenshots are saved in"), |app: &mut App, _cx| crate::pick_screenshot_folder(app, None)))
                .into(),
        );
    }
    #[cfg(target_os = "emscripten")]
    rows.push(note(tr("The browser downloads each screenshot.")).into());
    SkiaStack::new().spacing(10).fill_x().maximum_width_request(CONTENT_WIDTH).children(rows)
}

/// The languages: the system's first, then each by its own name, so anyone finds theirs.
fn language_section() -> Build<SkiaLayout> {
    let system: &'static str = Box::leak(trf("System ({language})", &[("language", crate::i18n::native_name(crate::i18n::system()))]).into_boxed_str());
    let mut options = [("", ""); crate::i18n::LANGUAGES.len() + 1];
    options[0] = (system, "");
    for (i, (code, name)) in crate::i18n::LANGUAGES.iter().enumerate() {
        options[i + 1] = (*name, *code);
    }
    SkiaStack::new().spacing(10).fill_x().maximum_width_request(CONTENT_WIDTH).children((
        heading(tr("Language")),
        choice_row(tr("Language of DrawnCPC"), options, |app| app.language, |app, code| crate::set_language(app, code)),
    ))
}

fn sound_section(app: &mut App) -> Build<SkiaLayout> {
    let (chip, drive) = (app.sound.chip_on, app.sound.drive_on);
    let chip = switch_row(app, tr("CPC sound"), chip, |app, on| app.sound.set_chip_on(on));
    let drive = switch_row(app, tr("Drive sound"), drive, |app, on| app.sound.set_drive_on(on));
    SkiaStack::new().spacing(6).fill_x().children((
        heading(tr("Sound")),
        chip,
        volume_row(app, tr("CPC volume"), |app| app.sound.chip_on, |app| app.sound.chip_volume, |app, v| app.sound.set_chip_volume(v)),
        drive,
        volume_row(app, tr("Drive volume"), |app| app.sound.drive_on, |app| app.sound.drive_volume, |app, v| app.sound.set_drive_volume(v)),
        note(tr("The disk drive's motor and head, as a real drive sounds.")),
        SkiaRow::new().margin((0, 8, 0, 0)).children(
            small_button(tr("Tune drive sound…"), tr("Opens the drive sound's tuning"), |app: &mut App, cx| {
                let anchor = app.settings.tune_button.into();
                crate::tune::open(app, cx, anchor);
            })
            .assign(&mut app.settings.tune_button),
        ),
    ))
}

/// A volume: its name and value over a slider, shown while its sound is `on`.
fn volume_row(app: &App, name: &'static str, on: fn(&App) -> bool, volume: fn(&App) -> f32, set: fn(&mut App, f32)) -> Build<SkiaLayout> {
    let percent = |v: f32| format!("{v:.0} %");
    SkiaStack::new()
        .spacing(2)
        .fill_x()
        .is_visible(on(app))
        .observe(move |me, app: &App| me.set_is_visible(on(app)))
        .children((
            SkiaLayer::new().fill_x().children((
                SkiaLabel::new(name).font_size(14).text_color(Color::new(TEXT)).accessibility_role(Aria::PRESENTATION),
                SkiaLabel::new(percent(volume(app)))
                    .font_size(14)
                    .text_color(Color::new(MUTED))
                    .horizontal_options(LayoutOptions::End)
                    .accessibility_role(Aria::PRESENTATION)
                    .observe(move |me, app: &App| me.set_text(percent(volume(app)))),
            )),
            SkiaSlider::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .end(volume(app))
                .fill_x()
                .track_selected_color(Color::new(ACCENT))
                .accessibility_label(name)
                .on_end_changed(move |_me, app: &mut App, _cx, value| set(app, value)),
        ))
}

/// One line of What's inside: a check and the line.
fn feature(text: &str) -> Build<SkiaLayout> {
    SkiaRow::new().spacing(10).fill_x().children((
        SkiaSvg::from_string(ICON_CHECK).width_request(16).height_request(16).tint_color(Color::new(ACCENT)).vertical_options(LayoutOptions::Start).margin((0, 2, 0, 0)).accessibility_role(Aria::PRESENTATION),
        paragraph(text),
    ))
}

/// A credit: who, what for, and a link when there is one.
fn credit(name: &str, what: &str, link: Option<(&'static str, &'static str)>) -> Build<SkiaLayout> {
    let mut row: Vec<Detached> = vec![SkiaStack::new()
        .spacing(2)
        .fill_x()
        .vertical_options(LayoutOptions::Center)
        .children((tools::page_text(name).font_size(14).text_color(Color::new(TEXT)), note(what)))
        .into()];
    if let Some((label, url)) = link {
        row.push(small_button(label, &trf("Opens {url} in the browser", &[("url", url)]), move |_app: &mut App, cx| cx.open_url(url)).into());
    }
    SkiaRow::new().spacing(12).fill_x().children(row)
}

/// About's line for rights holders, the address inside it a link that writes an email.
fn rights_contact() -> Build<SkiaLabel> {
    const EMAIL: &str = "support@drawnui.net";
    let text = tr("Own the rights to a title and want it gone from the catalog? Write to {email} and we remove it.");
    let (before, after) = text.split_once("{email}").unwrap_or((text, ""));
    paragraph("")
        .spans((
            TextSpan::new(before),
            TextSpan::new(EMAIL).text_color(Color::new(ACCENT)).underline(true).on_tapped(|_me, _app: &mut App, cx| cx.open_url(&format!("mailto:{EMAIL}"))),
            TextSpan::new(after),
        ))
        .accessibility_label(text.replace("{email}", EMAIL))
}

/// What's new: what the versions since the user's last brought.
fn whats_new_section(notes: Vec<String>) -> Build<SkiaLayout> {
    let lines: Vec<Detached> = notes.iter().map(|n| feature(n).into()).collect();
    SkiaStack::new().spacing(14).fill_x().children((
        hero(tr("What's new"), &trf("DrawnCPC {version}", &[("version", env!("CARGO_PKG_VERSION"))])),
        card(SkiaStack::new().spacing(10).fill_x().children(lines)),
    ))
}

fn about_section() -> Build<SkiaLayout> {
    SkiaStack::new().spacing(14).fill_x().children((
        card(
            SkiaStack::new().spacing(10).fill_x().padding((0, 14)).children((
                SkiaImage::new(crate::asset("app-icon.png")).width_request(88).height_request(88).horizontal_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
                tools::page_text("DrawnCPC").font_size(30).text_color(Color::new(TEXT)).horizontal_options(LayoutOptions::Center).accessibility_role(Aria::HEADING),
                SkiaShape::new()
                    .corner_radius(10)
                    .padding((10, 3))
                    .background_color(Color::new(SELECTED))
                    .horizontal_options(LayoutOptions::Center)
                    .children(tools::page_text(&trf("Version {version}", &[("version", env!("CARGO_PKG_VERSION"))])).font_size(12).text_color(Color::new(ACCENT))),
                tools::page_text(tr("Amstrad CPC 6128 and 464 for desktop and browser with apps search"))
                    .font_size(16)
                    .text_color(Color::new(MUTED))
                    .horizontal_options(LayoutOptions::Center),
                small_button("DrawnCPC on GitHub", "Opens DrawnCPC's source on GitHub in the browser", |_app: &mut App, cx| cx.open_url("https://github.com/taublast/DrawnCPC"))
                    .horizontal_options(LayoutOptions::Center),
            )),
        ),
        card(SkiaStack::new().spacing(10).fill_x().children((
            sub_heading(tr("What's inside")).margin(0).text_color(Color::new(ACCENT)),
            feature(tr("Games, demos and music from the Internet Archive, CPC-Power, Genesis8bit and pouet.net, or your own disks and tapes.")),
            feature(tr("Autostart: Play types the command that starts each disk or tape for you.")),
            feature(tr("Built-in music player for .YM chip tunes.")),
            feature(tr("6128 keyboard on screen, and a joystick on any keys.")),
            feature(tr("A Z80 that passes ZEXALL, z80test and Z80 Full Test, flags and timing included.")),
            feature(tr("CRTC and Gate Array counted as the chips count: overscan, split screens, rasters and interlace, with CRTC types 0, 1, 2 and 4.")),
            feature(tr("Debugger, hex editor, disassembler and BASIC listing, live on the running CPC.")),
            feature(tr("Whole interface drawn with DrawnUI for Rust.")),
        ))),
        card(SkiaStack::new().spacing(14).fill_x().children((
            sub_heading(tr("Credits")).margin(0).text_color(Color::new(ACCENT)),
            credit(tr("Emulation core"), tr("Emulation core based on Ronald by Marc Dominik Migge (MIT license), reworked and enhanced."), Some(("Ronald", "https://github.com/mdm/ronald"))),
            credit("DrawnUI for Rust", tr("The interface."), Some(("DrawnUI for Rust", "https://github.com/DrawnUi/DrawnUi.Rust"))),
            credit("Amstrad CPC CRTC Compendium", tr("How the CRTC and Gate Array behave. Longshot, CC BY-NC-ND."), None),
            credit("ST-Sound", tr(".YM tune player. Arnaud Carré, MIT license."), None),
            credit(tr("psg crate"), tr("AY sound chip."), None),
            credit("Amstrad", tr("Allows the CPC ROMs to be shipped with emulators."), None),
        ))),
        card(SkiaStack::new().spacing(10).fill_x().children((
            sub_heading(tr("Catalog and rights")).margin(0).text_color(Color::new(ACCENT)),
            paragraph(tr("DrawnCPC hosts no disk or tape images. Its catalog shows titles, descriptions and pictures as Internet Archive, CPC-Power, Genesis8bit and pouet.net publish them, with links to them. Play loads each disk straight from its source. Names and trademarks belong to their owners.")),
            rights_contact(),
        ))),
        card(SkiaStack::new().spacing(10).fill_x().children((
            sub_heading(tr("Need an app?")).margin(0).text_color(Color::new(ACCENT)),
            paragraph(tr("Hire me to build cross-platform apps for desktop, mobile and web.")),
            small_button(tr("Contacts"), tr("Opens Nick Kovalsky's contacts in the browser"), |_app: &mut App, cx| cx.open_url(crate::HIRE_URL)).horizontal_options(LayoutOptions::Start),
        ))),
    ))
}
