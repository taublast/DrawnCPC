//! Software: a catalogue of CPC disks, as a Linux software centre. Each source is an index file
//! (JSON, `Index`) listing titles with their screenshot, text and the address of their disk; the
//! app ships one source of software that is free to share (`assets/software`), and the user adds
//! others by address. Play downloads the disk from its author's site (a ZIP or a bare DSK),
//! keeps it in the data folder and starts it.

use std::path::PathBuf;

use drawnui::Detached;
use drawnui::prelude::*;
use serde::Deserialize;

use crate::tools::{self, button, caption, field, set_note};
use crate::{App, Disk, zip};

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const CARD: u32 = 0xFF262B3B;
const CARD_HOVER: u32 = 0xFF2F3548;
const EDGE: u32 = 0xFF3B4256;
const CHIP: u32 = 0xFF1E3A66;

/// The source that comes with the app.
const BUILT_IN: &str = include_str!("../assets/software/index.json");
const BUILT_IN_FOLDER: &str = "assets/software/";

/// A source's index file.
#[derive(Deserialize, Clone)]
pub struct Index {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// A title of a source. `download` is a DSK or a ZIP holding one (`file` names it when there are
/// several); `screenshot` and `download` may be relative to the index file.
#[derive(Deserialize, Clone)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub screenshot: String,
    #[serde(default)]
    pub page: String,
    pub download: String,
    #[serde(default)]
    pub file: Option<String>,
}

pub enum State {
    Loading,
    Ready,
    Failed(String),
}

pub struct Source {
    /// `None`: the one that comes with the app.
    pub url: Option<String>,
    pub name: String,
    pub entries: Vec<Entry>,
    pub state: State,
}

impl Source {
    /// `path` of this source as an address to load: relative ones are next to its index file.
    fn resolve(&self, path: &str) -> String {
        if path.contains("://") || path.is_empty() {
            return path.to_owned();
        }
        match &self.url {
            None => format!("{BUILT_IN_FOLDER}{path}"),
            Some(url) => match url.rfind('/') {
                Some(i) => format!("{}{path}", &url[..=i]),
                None => path.to_owned(),
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    List,
    Item,
    Sources,
}

#[derive(Default)]
pub struct Software {
    pub sources: Vec<Source>,
    /// Where the added sources' addresses are kept, and the downloaded disks.
    file: Option<PathBuf>,
    cache: Option<PathBuf>,
    pub page: Option<Page>,
    query: String,
    grid: Handle<SkiaLayout>,
    grid_shown: Option<String>,
    /// The title the details page shows: its source and index.
    pub item: Option<(usize, usize)>,
    status: Handle<SkiaLabel>,
    play_button: Handle<SkiaButton>,
    pub busy: bool,
    list: Handle<SkiaLayout>,
    list_shown: Option<String>,
    new_source: String,
}

impl Software {
    /// The built-in source, then the addresses kept in `data` (loaded when the screen opens).
    pub fn load(data: Option<PathBuf>) -> Self {
        let mut sources = Vec::new();
        if let Ok(index) = serde_json::from_str::<Index>(BUILT_IN) {
            sources.push(Source { url: None, name: index.name, entries: index.entries, state: State::Ready });
        }
        let file = data.as_ref().map(|d| d.join("sources.txt"));
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            for url in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
                sources.push(Source { url: Some(url.to_owned()), name: url.to_owned(), entries: Vec::new(), state: State::Loading });
            }
        }
        Software { sources, file, cache: data.map(|d| d.join("disks")), ..Default::default() }
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let urls: Vec<&str> = self.sources.iter().filter_map(|s| s.url.as_deref()).collect();
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, urls.join("\n"));
    }
}

/// The shell's route changed: which Software screen shows (going back shows one again).
pub fn route_changed(app: &mut App, route: &str) {
    app.software.page = match split_route(route).0 {
        "software" => Some(Page::List),
        "software-item" => Some(Page::Item),
        "software-sources" => Some(Page::Sources),
        _ => None,
    };
}

/// Asks for every added source's index that is not here yet.
fn load_sources(app: &mut App, cx: &mut Cx) {
    for (i, source) in app.software.sources.iter().enumerate() {
        if let (Some(url), State::Loading) = (&source.url, &source.state) {
            let url = url.clone();
            cx.fetch_bytes(&url.clone(), move |cx, bytes| {
                cx.postpone_before_draw(move |app: &mut App, _cx| source_arrived(app, i, &url, bytes));
            });
        }
    }
}

fn source_arrived(app: &mut App, i: usize, url: &str, bytes: Vec<u8>) {
    let Some(source) = app.software.sources.get_mut(i).filter(|s| s.url.as_deref() == Some(url)) else { return };
    if bytes.is_empty() {
        source.state = State::Failed("no answer from that address".into());
        return;
    }
    match serde_json::from_slice::<Index>(&bytes) {
        Ok(index) => {
            source.name = index.name;
            source.entries = index.entries;
            source.state = State::Ready;
        }
        Err(error) => source.state = State::Failed(format!("not a DrawnCPC index ({error})")),
    }
}

/// The routes of the Software screens.
pub fn routes(shell: Build<SkiaShell>) -> Build<SkiaShell> {
    shell
        .titles([("software", "Software"), ("software-item", "Software"), ("software-sources", "Sources")])
        .route("software", |app: &mut App, _| list_page(app))
        .route("software-item", |app: &mut App, arguments| {
            let get = |key: &str| arguments.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.parse::<usize>().ok());
            if let (Some(source), Some(entry)) = (get("source"), get("entry")) {
                app.software.item = Some((source, entry));
            }
            item_page(app)
        })
        .route("software-sources", |app: &mut App, _| sources_page(app))
}

/// File > Software: the catalogue, over the CPC.
pub fn open(app: &mut App, cx: &mut Cx) {
    cx.pop_to_root(app.shell);
    cx.go_to(app.shell, "software", true);
    cx.focus(None::<ControlId>);
    load_sources(app, cx);
}

/// Every frame on a Software screen: the grid and the source list follow the sources.
pub fn tick(app: &mut App, cx: &mut Cx) {
    match app.software.page {
        Some(Page::List) => {
            let entries = visible(app);
            let shown: String = entries.iter().map(|(s, e)| format!("{s}:{e};")).collect::<String>() + &app.software.query;
            if app.software.grid_shown.as_ref() != Some(&shown) {
                app.software.grid_shown = Some(shown);
                let grid = app.software.grid;
                cx.clear_children(grid);
                if entries.is_empty() {
                    cx.add_child(grid, caption("Nothing matches. Try another word, or add a source."));
                }
                for (s, e) in entries {
                    let card = card(app, s, e);
                    cx.add_child(grid, card);
                }
            }
        }
        Some(Page::Sources) => {
            let shown: String = app.software.sources.iter().map(|s| format!("{}{}{};", s.name, s.entries.len(), state_text(s))).collect();
            if app.software.list_shown.as_ref() != Some(&shown) {
                app.software.list_shown = Some(shown);
                let list = app.software.list;
                cx.clear_children(list);
                for i in 0..app.software.sources.len() {
                    let row = source_row(app, i);
                    cx.add_child(list, row);
                }
            }
        }
        _ => {}
    }
}

/// The titles shown: every ready source's, matching the search in title, author, kind or text.
fn visible(app: &App) -> Vec<(usize, usize)> {
    let query = app.software.query.trim().to_lowercase();
    let mut list = Vec::new();
    for (s, source) in app.software.sources.iter().enumerate() {
        for (e, entry) in source.entries.iter().enumerate() {
            let text = format!("{} {} {} {}", entry.title, entry.author, entry.kind, entry.description).to_lowercase();
            if query.split_whitespace().all(|word| text.contains(word)) {
                list.push((s, e));
            }
        }
    }
    list.sort_by_key(|(s, e)| app.software.sources[*s].entries[*e].title.to_lowercase());
    list
}

fn meta(entry: &Entry) -> String {
    let year = entry.year.map(|y| y.to_string());
    [year.as_deref(), Some(entry.author.as_str()).filter(|a| !a.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn card(app: &App, s: usize, e: usize) -> Build<SkiaShape> {
    let source = &app.software.sources[s];
    let entry = &source.entries[e];
    let label = format!("{}, {}. {}", entry.title, meta(entry), entry.kind);
    SkiaShape::new()
        .corner_radius(10)
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .width_request(252)
        .padding(6)
        .accessibility_role(Aria::BUTTON)
        .accessibility_label(label)
        .accessibility_hint("Shows the title, with Play")
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(Color::new(if on { CARD_HOVER } else { CARD })))
        .on_tapped(move |_me, app: &mut App, cx| show_item(app, cx, s, e))
        .children(SkiaStack::new().spacing(6).fill_x().children((
            // The kind as a badge on the screenshot.
            SkiaLayer::new().width_request(240).height_request(175).children((
                SkiaImage::new(source.resolve(&entry.screenshot)).fill().aspect(TransformAspect::AspectFit).accessibility_role(Aria::PRESENTATION),
                chip(&entry.kind).horizontal_options(LayoutOptions::Start).vertical_options(LayoutOptions::Start).margin(8),
            )),
            SkiaLabel::new(entry.title.clone()).font_size(14).text_color(Color::new(TEXT)).max_lines(1).margin((4, 2, 4, 0)).accessibility_role(Aria::PRESENTATION),
            SkiaLabel::new(meta(entry)).font_size(12).text_color(Color::new(MUTED)).max_lines(1).margin((4, 0, 4, 4)).accessibility_role(Aria::PRESENTATION),
        )))
}

fn chip(text: &str) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(8)
        .background_color(Color::new(CHIP))
        .padding((8, 2))
        .is_visible(!text.is_empty())
        .accessibility_role(Aria::PRESENTATION)
        .children(SkiaLabel::new(text).font_size(11).text_color(Color::new(TEXT)))
}

fn show_item(app: &mut App, cx: &mut Cx, s: usize, e: usize) {
    app.software.item = Some((s, e));
    cx.go_to_with(app.shell, "software-item", true, vec![("source".into(), s.to_string()), ("entry".into(), e.to_string())]);
}

fn page(rows: Vec<Detached>) -> Build<SkiaScroll> {
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(tools::PAGE))
        .content(SkiaStack::new().spacing(14).padding((24, 20)).fill_x().maximum_width_request(1100).children(rows))
}

fn list_page(app: &mut App) -> Build<SkiaScroll> {
    app.tools.view = None;
    app.software.page = Some(Page::List);
    app.software.grid_shown = None;
    page(vec![
        SkiaRow::new()
            .spacing(10)
            .fill_x()
            .children((
                field(app.software.query.clone(), "Search the software", 280.0).placeholder_text("Search titles, authors, kinds").on_text_changed(|_me, app: &mut App, _cx, text| app.software.query = text.to_owned()),
                button("Sources…", "The places the list comes from; add your own", |app: &mut App, cx| cx.go_to(app.shell, "software-sources", true)).horizontal_options(LayoutOptions::End),
            ))
            .into(),
        caption("Free to share software from its authors. Click a title for more and Play.").into(),
        SkiaWrap::new().spacing(14).fill_x().accessibility_role(Aria::LIST).accessibility_label("Software").assign(&mut app.software.grid).into(),
    ])
}

fn item_page(app: &mut App) -> Build<SkiaScroll> {
    app.tools.view = None;
    app.software.page = Some(Page::Item);
    let Some((source, entry)) = app.software.item.and_then(|(s, e)| Some((app.software.sources.get(s)?, app.software.sources.get(s)?.entries.get(e)?.clone()))) else {
        return page(vec![caption("This title is gone from its source.").into()]);
    };
    let screenshot = source.resolve(&entry.screenshot);
    let source_name = source.name.clone();
    let page_url = entry.page.clone();
    let mut details: Vec<Detached> = vec![
        SkiaLabel::new(entry.title.clone()).font_size(22).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING).into(),
        SkiaLabel::new(meta(&entry)).font_size(14).text_color(Color::new(MUTED)).into(),
        chip(&entry.kind).horizontal_options(LayoutOptions::Start).into(),
        SkiaLabel::new(entry.description.clone()).font_size(14).line_height(1.3).text_color(Color::new(TEXT)).fill_x().into(),
    ];
    if !entry.license.is_empty() {
        details.push(caption(&format!("License: {}", entry.license)).into());
    }
    details.push(caption(&format!("From: {source_name}")).into());
    let mut buttons: Vec<Detached> = vec![button("Play", "Downloads the disk from its author, puts it in drive A and starts it", play).width_request(110).assign(&mut app.software.play_button).into()];
    if !page_url.is_empty() {
        buttons.push(
            button("Author's page", "Opens the author's page in the browser", move |_app: &mut App, cx| cx.open_url(page_url.clone()))
                .into(),
        );
    }
    details.push(SkiaRow::new().spacing(10).margin((0, 6, 0, 0)).children(buttons).into());
    details.push(SkiaLabel::new("").font_size(13).text_color(Color::new(tools::ACCENT)).fill_x().accessibility_live(Aria::LIVE_POLITE).assign(&mut app.software.status).into());
    page(vec![
        SkiaWrap::new()
            .spacing(24)
            .fill_x()
            .children((
                SkiaImage::new(screenshot).width_request(480).height_request(350).aspect(TransformAspect::AspectFit).accessibility_label(format!("{} screenshot", entry.title)),
                SkiaStack::new().spacing(10).width_request(420).children(details),
            ))
            .into(),
    ])
}

fn status(app: &App, cx: &mut Cx, text: &str) {
    if let Some(mut label) = cx.get_mut(app.software.status) {
        label.set_text(text.to_owned());
    }
}

/// Play: the disk from the cache, or downloaded from its author; then into drive A and started.
fn play(app: &mut App, cx: &mut Cx) {
    let Some((s, e)) = app.software.item else { return };
    let Some(entry) = app.software.sources.get(s).and_then(|x| x.entries.get(e)).cloned() else { return };
    if app.software.busy {
        return;
    }
    let cached = app.software.cache.as_ref().map(|c| c.join(format!("{}.dsk", safe_name(&entry.id))));
    if let Some(image) = cached.as_ref().and_then(|p| std::fs::read(p).ok()) {
        start(app, cx, image, cached.unwrap());
        return;
    }
    let url = app.software.sources[s].resolve(&entry.download);
    app.software.busy = true;
    status(app, cx, "Downloading…");
    cx.fetch_bytes(&url, move |cx, bytes| {
        cx.postpone_before_draw(move |app: &mut App, cx| downloaded(app, cx, &entry, cached, bytes));
    });
}

fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// The disk in `bytes` (a DSK, or a ZIP holding one): `file` names it, else the only DSK.
pub fn disk_from(bytes: &[u8], file: Option<&str>) -> Result<Vec<u8>, &'static str> {
    let image = if bytes.starts_with(b"PK") {
        let names = zip::names(bytes).ok_or("the ZIP file cannot be read")?;
        let name = match file {
            Some(f) => names.into_iter().find(|n| n == f).ok_or("the ZIP file does not hold the disk the source names")?,
            None => {
                let disks: Vec<String> = names.into_iter().filter(|n| n.to_lowercase().ends_with(".dsk")).collect();
                if disks.len() != 1 {
                    return Err("the ZIP file holds no disk, or several and the source names none");
                }
                disks.into_iter().next().unwrap()
            }
        };
        zip::read(bytes, &name).ok_or("the disk in the ZIP file cannot be unpacked")?
    } else {
        bytes.to_vec()
    };
    match ronald_core::system::bus::fdc::dsk_file::Disk::load(image.clone(), PathBuf::new()) {
        Ok(disk) if !disk.tracks.is_empty() => Ok(image),
        _ => Err("it is not a disk image DrawnCPC can read"),
    }
}

fn downloaded(app: &mut App, cx: &mut Cx, entry: &Entry, cached: Option<PathBuf>, bytes: Vec<u8>) {
    app.software.busy = false;
    if bytes.is_empty() {
        let why = if cfg!(target_os = "emscripten") {
            "The author's site does not let a browser page download it. Use the Author's page button, or the desktop DrawnCPC."
        } else {
            "No answer from the author's site. Check the connection, or use the Author's page button."
        };
        status(app, cx, why);
        return;
    }
    match disk_from(&bytes, entry.file.as_deref()) {
        Ok(image) => {
            let path = match &cached {
                Some(path) => {
                    if let Some(folder) = path.parent() {
                        let _ = std::fs::create_dir_all(folder);
                    }
                    let _ = std::fs::write(path, &image);
                    path.clone()
                }
                None => PathBuf::from(format!("{}.dsk", safe_name(&entry.id))),
            };
            start(app, cx, image, path);
        }
        Err(why) => status(app, cx, &format!("Downloaded, but {why}.")),
    }
}

/// The disk into drive A and started; the CPC shows again.
fn start(app: &mut App, cx: &mut Cx, image: Vec<u8>, path: PathBuf) {
    crate::put_in_drive(app, cx, Disk { image, path });
    cx.pop_to_root(app.shell);
}

fn state_text(source: &Source) -> String {
    match &source.state {
        State::Loading => "loading…".into(),
        State::Ready => format!("{} titles", source.entries.len()),
        State::Failed(why) => format!("cannot be read: {why}"),
    }
}

fn source_row(app: &App, i: usize) -> Build<SkiaShape> {
    let source = &app.software.sources[i];
    let title = if source.url.is_none() { format!("{} (comes with DrawnCPC)", source.name) } else { source.name.clone() };
    let mut text: Vec<Detached> = vec![
        SkiaLabel::new(title).font_size(14).text_color(Color::new(TEXT)).into(),
        caption(&state_text(source)).into(),
    ];
    if let Some(url) = &source.url {
        text.push(SkiaLabel::new(url.clone()).font_family(tools::MONO).font_size(12).text_color(Color::new(MUTED)).into());
    }
    let mut row: Vec<Detached> = vec![SkiaStack::new().spacing(4).vertical_options(LayoutOptions::Center).children(text).into()];
    if source.url.is_some() {
        row.push(
            button("Remove", "Removes this source", move |app: &mut App, _cx| {
                app.software.sources.remove(i);
                app.software.save();
            })
            .horizontal_options(LayoutOptions::End)
            .vertical_options(LayoutOptions::Center)
            .into(),
        );
    }
    SkiaShape::new()
        .corner_radius(8)
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .padding((14, 10))
        .fill_x()
        .accessibility_role(Aria::LIST_ITEM)
        .children(SkiaLayer::new().fill_x().children(row))
}

fn sources_page(app: &mut App) -> Build<SkiaScroll> {
    app.tools.view = None;
    app.software.page = Some(Page::Sources);
    app.software.list_shown = None;
    page(vec![
        caption("A source is a DrawnCPC index file on the web: its name and a list of titles, each with its screenshot, text and disk address.").fill_x().into(),
        SkiaStack::new().spacing(8).fill_x().accessibility_role(Aria::LIST).accessibility_label("Sources").assign(&mut app.software.list).into(),
        SkiaRow::new()
            .spacing(8)
            .children((
                caption("Add"),
                field(app.software.new_source.clone(), "Address of a source's index file", 420.0)
                    .placeholder_text("https://example.org/cpc/index.json")
                    .on_text_changed(|_me, app: &mut App, _cx, text| app.software.new_source = text.to_owned()),
                button("Add", "Adds the source and loads its list", add_source),
            ))
            .into(),
        SkiaLabel::new("").font_size(13).text_color(Color::new(tools::ACCENT)).fill_x().is_visible(false).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.tools.note).into(),
    ])
}

fn add_source(app: &mut App, cx: &mut Cx) {
    let url = app.software.new_source.trim().to_owned();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        set_note(app, cx, "Type the full address of the index file, starting with https://.");
        return;
    }
    if app.software.sources.iter().any(|s| s.url.as_deref() == Some(url.as_str())) {
        set_note(app, cx, "That source is in the list already.");
        return;
    }
    app.software.sources.push(Source { url: Some(url.clone()), name: url, entries: Vec::new(), state: State::Loading });
    app.software.save();
    load_sources(app, cx);
    set_note(app, cx, "Added. Its titles show in the list once it has loaded.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{click, host, run_ms, shot};
    use drawnui::App as _;

    fn open_software(h: &mut drawnui::testing::Headless<App>) {
        click(h, h.ui.state.menu.titles[0]);
        click(h, h.ui.state.menu.items[0]);
        run_ms(h, 500.0);
    }

    #[test]
    fn the_catalogue_lists_searches_and_shows_a_title() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        assert_eq!(h.ui.state.software.page, Some(Page::List));
        let grid = h.ui.state.software.grid;
        assert_eq!(h.ui.tree.children(grid).len(), 5, "every built-in title as a card");
        // The screenshots, read from the app's folder as the desktop host reads them.
        let asked = h.deliver_images(|source| std::fs::read(source).ok());
        assert_eq!(asked.iter().filter(|r| r.source.starts_with("assets/software/")).count(), 5, "a screenshot for every card");
        run_ms(&mut h, 800.0);
        shot(&mut h, "software_list");
        h.ui.state.software.query = "puzzle".into();
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.tree.children(grid).len(), 1, "the search finds the match-3 puzzle game only");
        let card = h.ui.tree.children(grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 500.0);
        assert_eq!(h.ui.state.software.page, Some(Page::Item));
        let (s, e) = h.ui.state.software.item.unwrap();
        assert_eq!(h.ui.state.software.sources[s].entries[e].id, "traxtor");
        h.deliver_images(|source| std::fs::read(source).ok());
        run_ms(&mut h, 200.0);
        shot(&mut h, "software_item");
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert_eq!(h.ui.state.software.page, Some(Page::List), "Escape goes back one screen");
    }

    /// RONALD_SOFTWARE_ZIP=<the Traxtor ZIP as its author serves it>: Play unpacks it, puts the
    /// disk in drive A and the game starts.
    #[test]
    fn play_unpacks_the_download_and_starts_the_game() {
        let Ok(path) = std::env::var("RONALD_SOFTWARE_ZIP") else { return };
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.state.software.query = "traxtor".into();
        run_ms(&mut h, 100.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 500.0);
        h.ui.state.software.cache = None;
        let (s, e) = h.ui.state.software.item.unwrap();
        let entry = h.ui.state.software.sources[s].entries[e].clone();
        let play = h.ui.state.software.play_button;
        click(&mut h, play);
        assert!(h.ui.state.software.busy, "Play did not ask for the download");
        // DrawnUI numbers the asset loads from 2^20 on: the download is this test's first.
        let id = 1 << 20;
        h.ui.asset(id, std::fs::read(path).unwrap());
        run_ms(&mut h, 15000.0);
        assert!(!h.ui.state.software.busy);
        assert_eq!(h.ui.state.disk.as_ref().map(|d| d.path.to_string_lossy().into_owned()), Some(format!("{}.dsk", entry.id)));
        assert!(h.ui.state.software.page.is_none(), "the CPC shows again");
        shot(&mut h, "software_played");
    }

    #[test]
    fn the_built_in_source_reads_and_every_title_has_its_screenshot() {
        let index: Index = serde_json::from_str(BUILT_IN).unwrap();
        assert!(index.entries.len() >= 5);
        for entry in &index.entries {
            assert!(std::path::Path::new(&format!("{BUILT_IN_FOLDER}{}", entry.screenshot)).exists(), "{}", entry.id);
            assert!(entry.download.starts_with("https://"), "{}", entry.id);
        }
    }

    #[test]
    fn a_zip_gives_its_disk_and_relative_paths_follow_the_index() {
        let zip = include_bytes!("../tests/fixtures/sample.zip");
        assert!(disk_from(zip, Some("missing.dsk")).is_err());
        // The fixture's DSK is a header only: unpacked, then refused as unreadable.
        assert!(matches!(disk_from(zip, None), Err("it is not a disk image DrawnCPC can read")));
        let source = Source { url: Some("https://example.org/cpc/index.json".into()), name: String::new(), entries: Vec::new(), state: State::Ready };
        assert_eq!(source.resolve("shots/a.png"), "https://example.org/cpc/shots/a.png");
        assert_eq!(source.resolve("https://x.org/b.png"), "https://x.org/b.png");
        let built_in = Source { url: None, name: String::new(), entries: Vec::new(), state: State::Ready };
        assert_eq!(built_in.resolve("a.png"), "assets/software/a.png");
    }
}
