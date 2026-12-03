//! The tune player: a collection of .YM tunes (a ZIP of them, as Genesis8bit has the CPC's game
//! music) played through the built-in ST-Sound library, on a screen over the CPC. The CPC's own
//! sound is muted while a tune plays; leaving the screen stops it.

use crate::i18n::{tr, trf};
use drawnui::Detached;
use drawnui::prelude::*;

use crate::App;
use crate::tools::{self, ACCENT, BUTTON, SELECTED};
use crate::ym::Tune;

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const CARD: u32 = 0xFF262B3B;
const EDGE: u32 = 0xFF3B4256;
const HOVER: u32 = 0xFF39405A;
/// The progress bar's length.
const BAR: f32 = 420.0;

const PREVIOUS: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M6 5h2v14H6zm3.5 7L19 5.5v13z'/></svg>";
const PLAY: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M8 5v14l11-7z'/></svg>";
const PAUSE: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M7 5h4v14H7zm6 0h4v14h-4z'/></svg>";
const NEXT: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M16 5h2v14h-2zM5 5.5 14.5 12 5 18.5z'/></svg>";

#[derive(Default)]
pub struct Music {
    /// The collection: its name and its tunes (file name, bytes).
    title: String,
    files: Vec<(String, Vec<u8>)>,
    pub current: Option<usize>,
    pub playing: bool,
    /// The tune shown: its name and the line under it.
    name: String,
    about: String,
    length_ms: u32,
    shown: bool,
    now_name: Handle<SkiaLabel>,
    now_about: Handle<SkiaLabel>,
    time: Handle<SkiaLabel>,
    bar: Handle<SkiaShape>,
    play_icon: Handle<SkiaSvg>,
    rows: Vec<Handle<SkiaShape>>,
    lit: Option<usize>,
}

/// The tunes of `files` (those ending in .ym) on the player screen, the first one playing.
pub fn open(app: &mut App, cx: &mut Cx, title: &str, files: Vec<(String, Vec<u8>)>) {
    let mut files: Vec<(String, Vec<u8>)> = files.into_iter().filter(|(n, _)| n.to_lowercase().ends_with(".ym")).collect();
    files.sort_by_key(|(n, _)| n.to_lowercase());
    app.music = Music { title: title.to_owned(), files, ..Default::default() };
    cx.go_to(app.shell, "music", true);
    select(app, cx, 0);
}

/// The files of a ZIP when it holds .YM tunes and no disk image.
pub fn tunes_in(zip: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let names = crate::zip::names(zip)?;
    if names.iter().any(|n| n.to_lowercase().ends_with(".dsk")) || !names.iter().any(|n| n.to_lowercase().ends_with(".ym")) {
        return None;
    }
    Some(names.iter().filter(|n| n.to_lowercase().ends_with(".ym")).filter_map(|n| Some((n.rsplit('/').next().unwrap_or(n).to_owned(), crate::zip::read(zip, n)?))).collect())
}

/// A tune's name as the list shows it: its file name, without .YM.
fn file_title(file: &str) -> String {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem).replace('_', " ")
}

/// Tune `i` starts from its beginning.
fn select(app: &mut App, cx: &mut Cx, i: usize) {
    let Some((file, bytes)) = app.music.files.get(i) else { return };
    let (file, bytes) = (file.clone(), bytes.clone());
    match Tune::load(&bytes, app.sound.rate()) {
        Some(mut tune) => {
            let known = |text: &str| !text.is_empty() && !text.eq_ignore_ascii_case("unknown");
            app.music.name = if known(&tune.name) { tune.name.clone() } else { file_title(&file) };
            app.music.about = [tune.author.clone(), tune.comment.clone()].into_iter().filter(|t| known(t)).collect::<Vec<_>>().join(" · ");
            app.music.length_ms = tune.length_ms;
            tune.play();
            app.sound.set_tune(Some(tune));
            app.music.playing = true;
        }
        None => {
            app.sound.set_tune(None);
            app.music.name = file_title(&file);
            app.music.about = tr("ST-Sound cannot read this file.").into();
            app.music.length_ms = 0;
            app.music.playing = false;
        }
    }
    app.music.current = Some(i);
    app.music.shown = false;
    let _ = cx;
}

/// The collection's name and the tune now chosen, for tests.
#[cfg(test)]
pub fn now(app: &App) -> (String, Option<usize>, bool, usize) {
    (app.music.name.clone(), app.music.current, app.music.playing, app.music.files.len())
}

#[cfg(test)]
pub fn play_icon(app: &App) -> Handle<SkiaSvg> {
    app.music.play_icon
}

#[cfg(test)]
pub fn row(app: &App, i: usize) -> Handle<SkiaShape> {
    app.music.rows[i]
}

fn toggle(app: &mut App) {
    let playing = !app.music.playing;
    if app.sound.with_tune(|tune| if playing { tune.play() } else { tune.pause() }).is_some() {
        app.music.playing = playing;
    }
}

fn step(app: &mut App, cx: &mut Cx, by: isize) {
    let count = app.music.files.len() as isize;
    if count == 0 {
        return;
    }
    let i = (app.music.current.unwrap_or(0) as isize + by).rem_euclid(count) as usize;
    select(app, cx, i);
}

/// Leaving the screen: the tune stops, the CPC is heard again.
pub fn stop(app: &mut App) {
    app.sound.set_tune(None);
    app.music.playing = false;
}

fn clock(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Every frame while the screen shows: the time, the bar, the next tune at the end of one.
pub fn tick(app: &mut App, cx: &mut Cx) {
    if app.tools.route != "music" {
        return;
    }
    let state = app.sound.with_tune(|tune| (tune.position_ms(), tune.is_over()));
    if let Some((_, true)) = state
        && app.music.playing
    {
        // The next tune; the list ends where it started.
        let next = app.music.current.map_or(0, |c| c + 1);
        if next < app.music.files.len() {
            select(app, cx, next);
        } else {
            app.music.playing = false;
        }
        return;
    }
    let position = state.map_or(0, |(p, _)| p);
    let length = app.music.length_ms;
    let time = if length > 0 { format!("{} / {}", clock(position.min(length)), clock(length)) } else { clock(position) };
    if let Some(mut label) = cx.get_mut(app.music.time)
        && label.p.text != time
    {
        label.set_text(time);
    }
    let fraction = if length > 0 { (position as f32 / length as f32).min(1.0) } else { 0.0 };
    if let Some(mut bar) = cx.get_mut(app.music.bar) {
        bar.set_width_request(BAR * fraction);
    }
    if !app.music.shown {
        app.music.shown = true;
        let (name, about) = (app.music.name.clone(), app.music.about.clone());
        if let Some(mut label) = cx.get_mut(app.music.now_name) {
            label.set_text(name);
        }
        if let Some(mut label) = cx.get_mut(app.music.now_about) {
            label.set_text(about);
        }
    }
    let icon = if app.music.playing { PAUSE } else { PLAY };
    if let Some(mut svg) = cx.get_mut(app.music.play_icon) {
        svg.set_svg_string(icon);
    }
    if app.music.lit != app.music.current {
        for (i, row) in app.music.rows.clone().into_iter().enumerate() {
            if let Some(mut r) = cx.get_mut(row) {
                let lit = Some(i) == app.music.current;
                r.set_background_color(Color::new(if lit { SELECTED } else { CARD }));
                r.set_stroke_color(if lit { Color::new(ACCENT) } else { Color::TRANSPARENT });
            }
        }
        app.music.lit = app.music.current;
    }
}

/// A round button's icon, centered: `size` points.
fn icon(svg: &str, size: f32) -> Build<SkiaSvg> {
    SkiaSvg::from_string(svg).width_request(size).height_request(size).tint_color(Color::new(TEXT)).horizontal_options(LayoutOptions::Center).vertical_options(LayoutOptions::Center)
}

fn round_button(icon: Build<SkiaSvg>, label: &str, size: f32, color: u32, act: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaShape> {
    SkiaShape::new()
        .shape_type(ShapeType::Circle)
        .vertical_options(LayoutOptions::Center)
        .width_request(size)
        .height_request(size)
        .background_color(Color::new(color))
        .accessibility_role(Aria::BUTTON)
        .accessibility_label(label)
        .tooltip(label)
        .on_hovered(move |me, _app: &mut App, _cx, on| me.set_opacity(if on { 0.85 } else { 1.0 }))
        .on_tapped(move |_me, app: &mut App, cx| act(app, cx))
        .children(icon)
}

/// The player screen.
pub fn page(app: &mut App) -> Build<SkiaLayout> {
    app.tools.view = None;
    app.music.shown = false;
    app.music.lit = None;
    let count = app.music.files.len();
    let now = SkiaShape::new()
        .corner_radius(12)
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .padding((20, 18))
        .fill_x()
        .children(SkiaStack::new().spacing(10).fill_x().children((
            tools::page_text("").font_size(20).text_color(Color::new(TEXT)).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.music.now_name),
            tools::page_text("").font_size(13).text_color(Color::new(MUTED)).assign(&mut app.music.now_about),
            SkiaLayer::new().width_request(BAR).height_request(6).margin((0, 6, 0, 0)).children((
                SkiaShape::new().fill().corner_radius(3).background_color(Color::new(EDGE)),
                SkiaShape::new().width_request(0).fill_y().corner_radius(3).background_color(Color::new(ACCENT)).assign(&mut app.music.bar),
            )),
            tools::page_text("0:00").font_family(tools::MONO).font_size(13).text_color(Color::new(MUTED)).assign(&mut app.music.time),
            SkiaRow::new().spacing(14).margin((0, 4, 0, 0)).children((
                round_button(icon(PREVIOUS, 18.0), tr("Previous tune"), 40.0, BUTTON, |app, cx| step(app, cx, -1)),
                round_button(icon(PAUSE, 22.0).assign(&mut app.music.play_icon), tr("Play or pause"), 52.0, 0xFF2F6FD8, |app, _cx| toggle(app)),
                round_button(icon(NEXT, 18.0), tr("Next tune"), 40.0, BUTTON, |app, cx| step(app, cx, 1)),
            )),
        )));
    let mut rows: Vec<Detached> = Vec::new();
    let mut handles = Vec::new();
    for (i, (file, _)) in app.music.files.iter().enumerate() {
        let mut handle = Handle::default();
        let name = file_title(file);
        rows.push(
            SkiaShape::new()
                .corner_radius(8)
                .fill_x()
                .padding((12, 7))
                .stroke_width(1)
                .background_color(Color::new(CARD))
                .accessibility_role(Aria::BUTTON)
                .accessibility_label(trf("Play {name}", &[("name", &name)]))
                .on_hovered(move |me, app: &mut App, _cx, on| {
                    if app.music.current != Some(i) {
                        me.set_background_color(Color::new(if on { HOVER } else { CARD }));
                    }
                })
                .on_tapped(move |_me, app: &mut App, cx| select(app, cx, i))
                .children(SkiaRow::new().spacing(12).children((
                    SkiaLabel::new(format!("{:>3}", i + 1)).font_family(tools::MONO).font_size(13).text_color(Color::new(MUTED)).accessibility_role(Aria::PRESENTATION),
                    SkiaLabel::new(name).font_size(14).text_color(Color::new(TEXT)).max_lines(1).accessibility_role(Aria::PRESENTATION),
                )))
                .assign(&mut handle)
                .into(),
        );
        handles.push(handle);
    }
    app.music.rows = handles;
    // The collection, the tune playing and its controls stay at the top; only the tunes scroll,
    // with their own scroll bar.
    let header = SkiaStack::new().fill_x().background_color(Color::new(tools::PAGE)).children((
        SkiaStack::new().spacing(14).padding((24, 20, 24, 12)).fill_x().maximum_width_request(760).children((
            tools::page_text(app.music.title.clone()).font_size(22).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING),
            tools::caption(&trf("{count} tunes · played by ST-Sound, Arnaud Carré's YM player", &[("count", &count.to_string())])),
            now,
            tools::page_text(tr("Tunes")).font_size(15).text_color(Color::new(TEXT)).margin((0, 6, 0, 0)).accessibility_role(Aria::HEADING),
        )),
        SkiaShape::new().fill_x().height_request(1).background_color(Color::new(EDGE)).accessibility_role(Aria::PRESENTATION),
    ));
    SkiaGrid::new()
        .fill()
        .background_color(Color::new(tools::PAGE))
        .row_definitions(vec![GridLength::Auto, GridLength::STAR])
        .row_spacing(0.0)
        .children((
            header,
            SkiaScroll::new()
                .fill()
                .row(1)
                .scroll_bar(SkiaScrollBar::new().thickness(6).thumb_color(Color::from_argb(0x88, 0x9A, 0xA1, 0xB5)).is_draggable(true))
                .content(SkiaStack::new().spacing(4).padding((24, 12, 24, 20)).fill_x().maximum_width_request(760).accessibility_role(Aria::LIST).accessibility_label(tr("Tunes")).children(rows)),
        ))
}
