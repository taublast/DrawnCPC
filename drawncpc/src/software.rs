//! Software ("From Internet"): a catalogue of CPC disks, as a Linux software centre, from sources
//! on the web: the Internet Archive's CPC library and CPC-Power (`remote`), and index files the
//! user adds by address (JSON, `Index`). Every list fetched is kept in the data folder: the screen
//! opens with the lists of last time and takes the new ones as they arrive. Play downloads the
//! disk from where the source has it (a ZIP or a bare DSK), keeps it and starts it.

use crate::i18n::{n_, tr, tr_any, trf};
use std::path::PathBuf;

use drawnui::Detached;
use drawnui::prelude::*;
use serde::Deserialize;

use crate::tools::{self, button, caption, field, set_note};
use crate::{App, Disk, remote, zip};

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const CARD: u32 = 0xFF262B3B;
const CARD_HOVER: u32 = 0xFF2F3548;
const EDGE: u32 = 0xFF3B4256;
const CHIP: u32 = 0xFF1E3A66;


/// A source's index file.
#[derive(Deserialize, Clone)]
pub struct Index {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// Cards the grid adds at a time, as the list nears its end: whole rows at 3, 4, 5 or 6 columns
/// (a page ending mid-row would lay every card out again).
const PAGE_SIZE: usize = 60;
/// Points before the end where the next cards are asked for: about two screens ahead.
const LOAD_MORE_OFFSET: f32 = 1200.0;
/// A card's width and the room between cards: the columns follow from the window's width.
const CARD_WIDTH: f32 = 252.0;
const CARD_GAP: f32 = 14.0;
/// A card's picture height; on a phone, with two cards a row, shorter.
const CARD_PICTURE: f32 = 175.0;
const CARD_PICTURE_COMPACT: f32 = 110.0;

/// Where a title of a big archive is there, to read its details when it is opened.
#[derive(Clone, Default, PartialEq, Debug)]
pub enum Remote {
    #[default]
    None,
    Archive(String),
    CpcPower(u32),
}

/// A title's description, screenshot and disk: in its index already, or read when opened.
#[derive(Clone, Default, PartialEq, Debug)]
pub enum Details {
    #[default]
    Ready,
    Wanted,
    Loading,
    Failed(String),
}

/// A disk of a CPC-Power title: its name and the keys of its download.
#[derive(Clone, PartialEq, Debug)]
pub struct Dump {
    pub name: String,
    pub slot: u32,
    pub rank: u32,
}

impl Dump {
    /// A tape image (.cdt), not a disk.
    pub fn is_tape(&self) -> bool {
        self.name.to_lowercase().ends_with(".cdt")
    }
}

/// Where a CPC-Power disk or tape is kept once downloaded.
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
fn dump_file(app: &App, num: u32, dump: &Dump) -> Option<PathBuf> {
    let kind = if dump.is_tape() { "cdt" } else { "dsk" };
    app.software.cache.as_ref().map(|c| c.join(format!("cpc-power-{num}-{}-{}.{kind}", dump.slot, dump.rank)))
}

/// A title of a source. `download` is a DSK or a ZIP holding one (`file` names it when there are
/// several); `screenshot` and `download` may be relative to the index file.
#[derive(Deserialize, Clone, Default)]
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
    #[serde(default)]
    pub download: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(skip)]
    pub remote: Remote,
    #[serde(skip)]
    pub details: Details,
    #[serde(skip)]
    pub dumps: Vec<Dump>,
    /// The Internet Archive's own title ("Name (1986)(Publisher)"), kept with its list.
    #[serde(skip)]
    pub full_title: String,
}

#[derive(PartialEq)]
pub enum State {
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Index,
    Archive,
    CpcPower,
    Genesis,
    Pouet,
}

pub struct Source {
    pub kind: Kind,
    /// The index file of a source the user added; `None` for those that come with the app.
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
            None => path.to_owned(),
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
    /// Addresses that gave nothing this run: not asked again.
    missing: std::collections::HashSet<String>,
    pub page: Option<Page>,
    pub query: String,
    search: Handle<SkiaEditor>,
    /// The × in the search field, shown while it holds text.
    search_clear: Handle<SkiaShape>,
    grid: Handle<SkiaLayout>,
    /// The list page's scroll: back at the top when the search, source or letter changes.
    list_scroll: Handle<SkiaScroll>,
    /// Shown when nothing matches (the recycled grid holds cards only).
    nothing: Handle<SkiaLabel>,
    /// The grid's columns now.
    columns: i32,
    /// A phone-wide window: cards with shorter pictures.
    compact: bool,
    /// The list's screen is sliding in: pictures not loaded yet load meanwhile and go on their
    /// cards once it is in place (a picture arriving mid-slide made the slide stop for a moment).
    pub(crate) sliding: bool,
    /// Source lists that arrived during the slide: read once it is in place (reading one and
    /// redrawing the list mid-slide made the slide stop).
    waiting: Vec<Box<dyn FnOnce(&mut App, &mut Cx)>>,
    /// The card images waiting for the slide's end, and their pictures (one that arrives during
    /// the slide still waits when its card is bound again).
    held: std::cell::RefCell<(Vec<Handle<SkiaImage>>, std::collections::HashSet<String>)>,
    /// The picture each card image shows now: a recycled card takes only its current title's.
    bound: std::cell::RefCell<std::collections::HashMap<ControlId, String>>,
    /// Each card image's title cover (the cover and its label) and the title it shows now: a
    /// picture that cannot be had shows the cover instead.
    covers: std::cell::RefCell<std::collections::HashMap<ControlId, (Handle<SkiaShape>, Handle<SkiaLabel>, String)>>,
    /// What the grid shows now: search, source filter, sources' state and page size.
    grid_shown: Option<(String, Option<usize>, Option<char>, u64)>,
    /// The cards' groups for what the grid shows (the grid has `limit` of them at most).
    groups: Vec<Vec<(usize, usize)>>,
    /// The sources changed (titles came in): the grid builds again.
    generation: u64,
    /// The source the grid shows (`None`: all; `FAVORITES`: the favorites of every source), and
    /// its buttons.
    pub filter: Option<usize>,
    filters: Vec<(Option<usize>, Handle<SkiaButton>)>,
    filter_shown: Option<Option<usize>>,
    /// The first letter the grid shows (`None`: any; '0': digits and symbols), and its buttons;
    /// kept in `letter_file` for the next run.
    pub letter: Option<char>,
    letter_file: Option<PathBuf>,
    /// The titles marked as favorites (`favorite_key`), kept in `favorites_file` (in the browser too:
    /// the data folder lives in its storage).
    favorites: std::collections::HashSet<String>,
    favorites_file: Option<PathBuf>,
    /// The title page's heart and its icon.
    favorite_heart: (Handle<SkiaShape>, Handle<SkiaSvg>),
    /// The cards' hearts: the card each one is on now (the grid recycles them).
    hearts: std::cell::RefCell<std::collections::HashMap<ControlId, usize>>,
    letter_buttons: Vec<(Option<char>, Handle<SkiaButton>)>,
    letter_shown: Option<Option<char>>,
    limit: usize,
    count: Handle<SkiaLabel>,
    archive_asked: bool,
    // The details page: the parts that fill in when a title's details arrive.
    description: Handle<SkiaLabel>,
    shot: Handle<SkiaImage>,
    extra: Handle<SkiaLayout>,
    extra_shown: Option<String>,
    // CPC-Power's download check.
    check: Option<std::sync::mpsc::Receiver<remote::Check>>,
    cookie: String,
    letters: String,
    pictures: Option<(Vec<u8>, Vec<u8>)>,
    #[cfg_attr(target_os = "emscripten", allow(dead_code))]
    dump: Option<Dump>,
    /// The title the details page shows: its source and index.
    pub item: Option<(usize, usize)>,
    /// A title's page opened from a link before its source had it (a fresh page): its source and
    /// id, found once the catalogue has loaded.
    linked: Option<(Kind, String)>,
    /// A link with `play=1`: the title starts as if Play was pressed, once its disk is known.
    autoplay: bool,
    item_holder: Handle<SkiaLayout>,
    /// The buttons that download (Play, Insert, of the title and of its CPC-Power disks): off
    /// while a download or a check runs; `downloads_shown_busy` is what they show now.
    download_buttons: Vec<Handle<SkiaButton>>,
    dump_buttons: Vec<Handle<SkiaButton>>,
    downloads_shown_busy: Option<bool>,
    /// CPC-Power's letters: Send is off from a press until CPC-Power answers; `check_round`
    /// counts the checks shown (wrong letters bring new pictures).
    check_send: Handle<SkiaButton>,
    check_field: Handle<SkiaEditor>,
    /// The status again, under the check's Send (on a phone the one at the top is out of view).
    check_status: Handle<SkiaLabel>,
    /// The status's text now (a new check panel starts with it).
    status_text: String,
    /// The picture the title's page shows now.
    shot_source: String,
    check_sending: bool,
    check_round: u32,
    status: Handle<SkiaLabel>,
    play_button: Handle<SkiaButton>,
    pub busy: bool,
    /// The next disk or tape the catalog gets goes in without starting (Insert, not Play).
    insert: bool,
    /// The next file CPC-Power's check gives is saved, not started (Save as…).
    save: bool,
    /// A title's file on its way (desktop: read on a thread): its title and where its disk is kept.
    #[cfg(not(target_os = "emscripten"))]
    download: Option<(std::sync::mpsc::Receiver<Vec<u8>>, Entry, Option<PathBuf>)>,
    list: Handle<SkiaLayout>,
    list_shown: Option<String>,
    new_source: String,
    /// Where the lists fetched are kept (desktop): `lists` in the data folder.
    lists_folder: Option<PathBuf>,
    /// The Internet Archive's list being fetched again, page by page, and the line saying so.
    archive_fresh: Vec<Entry>,
    /// Genesis8bit's pages being fetched again, one after the other.
    genesis_asked: bool,
    /// Pouet: asked once a run; the date of the dump the kept list comes from; a new dump unpacked
    /// off the frame's thread lands here.
    pouet_asked: bool,
    /// CPC-Power: asked once a run, and only when the kept list is from an earlier day.
    cpc_power_asked: bool,
    cpc_power_day: u64,
    pouet_date: String,
    pouet_parsed: std::sync::Arc<std::sync::Mutex<Option<PouetKept>>>,
    genesis_fresh: Vec<(String, String)>,
    /// The disks of the title shown when its ZIP holds several: name, and where it is kept.
    choices: Vec<(String, PathBuf)>,
    /// Their images, for a browser (no disk folder) and until read back.
    picked: std::collections::HashMap<PathBuf, Vec<u8>>,
    progress: Handle<SkiaLabel>,
    progress_text: String,
    /// Added sources asked for in this run.
    asked: std::collections::HashSet<String>,
}

impl Software {
    /// The favorites, kept in `data` (the browser's too: it keeps the settings' folder, not the lists').
    pub fn with_favorites(mut self, data: Option<&std::path::Path>) -> Self {
        self.favorites_file = data.map(|d| d.join("favorites.txt"));
        self.favorites = self.favorites_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default();
        self
    }

    /// The window was built again: every part is shown anew.
    pub fn forget_shown(&mut self) {
        self.grid_shown = None;
        self.filter_shown = None;
        self.letter_shown = None;
        self.extra_shown = None;
        self.downloads_shown_busy = None;
        self.list_shown = None;
        // Keyed by the old cards' images: the new cards add their own.
        self.covers.borrow_mut().clear();
    }
}

/// The source filter showing the favorites of every source.
pub const FAVORITES: usize = usize::MAX;

/// A title as the favorites keep it: its source (address, or kind for the built-in ones) and id.
fn favorite_key(source: &Source, entry: &Entry) -> String {
    format!("{}\t{}", source.url.clone().unwrap_or_else(|| format!("{:?}", source.kind)), entry.id)
}

fn is_favorite(app: &App, s: usize, e: usize) -> bool {
    let source = &app.software.sources[s];
    app.software.favorites.contains(&favorite_key(source, &source.entries[e]))
}

fn favorite_text(on: bool) -> &'static str {
    if on { tr("Remove from favorites") } else { tr("Add to favorites") }
}

const HEART: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z'/></svg>";
const HEART_OUTLINE: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M16.5 3c-1.74 0-3.41.81-4.5 2.09C10.91 3.81 9.24 3 7.5 3 4.42 3 2 5.42 2 8.5c0 3.78 3.4 6.86 8.55 11.54L12 21.35l1.45-1.32C18.6 15.36 22 12.28 22 8.5 22 5.42 19.58 3 16.5 3zm-4.4 15.55l-.1.1-.1-.1C7.14 14.24 4 11.39 4 8.5 4 6.5 5.5 5 7.5 5c1.54 0 3.04.99 3.57 2.36h1.87C13.46 5.99 14.96 5 16.5 5c2 0 3.5 1.5 3.5 3.5 0 2.89-3.14 5.74-7.9 10.05z'/></svg>";
const HEART_RED: u32 = 0xFFE8_4A5F;
/// A heart that is off: quiet, a step above the card's edge.
const HEART_OFF: u32 = 0xFF4E5568;

/// A heart that puts a title in the favorites or takes it out (`on`: it is in); `tapped` gets
/// the heart's id.
fn heart(on: bool, icon: &mut Handle<SkiaSvg>, tapped: impl Fn(&mut App, &mut Cx, ControlId) + 'static) -> Build<SkiaShape> {
    SkiaShape::new()
        .width_request(34)
        .height_request(34)
        .corner_radius(17)
        .background_color(Color::TRANSPARENT)
        .accessibility_role(Aria::BUTTON)
        .accessibility_label(favorite_text(on))
        .accessibility_is_pressed(Some(on))
        .tooltip(favorite_text(on))
        .accessibility_hint(tr("Keeps this title in Favorites, or takes it out"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(CARD_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(move |me, app: &mut App, cx| tapped(app, cx, me.id()))
        .children(
            SkiaSvg::from_string(if on { HEART } else { HEART_OUTLINE })
                .width_request(20)
                .height_request(20)
                .tint_color(Color::new(if on { HEART_RED } else { HEART_OFF }))
                .horizontal_options(LayoutOptions::Center)
                .vertical_options(LayoutOptions::Center)
                .accessibility_role(Aria::PRESENTATION)
                .assign(icon),
        )
}

/// A heart shows whether its title is in the favorites.
fn show_heart(cx: &mut Cx, shape: Handle<SkiaShape>, icon: Handle<SkiaSvg>, on: bool) {
    if let Some(mut s) = cx.get_mut(shape) {
        s.set_accessibility_label(favorite_text(on));
        s.set_accessibility_is_pressed(Some(on));
        s.set_tooltip(favorite_text(on));
    }
    if let Some(mut i) = cx.get_mut(icon) {
        i.set_svg_string(if on { HEART } else { HEART_OUTLINE });
        i.set_tint_color(Color::new(if on { HEART_RED } else { HEART_OFF }));
    }
}

/// A title (all its versions, `group`) goes in or out of the favorites, kept at once: in, its
/// first version; out, every version. Returns whether it is in now.
fn toggle_favorite(app: &mut App, group: &[(usize, usize)]) -> bool {
    let keys: Vec<String> = group.iter().filter_map(|&(s, e)| app.software.sources.get(s).and_then(|source| Some(favorite_key(source, source.entries.get(e)?)))).collect();
    let on = !keys.iter().any(|k| app.software.favorites.contains(k));
    if on {
        app.software.favorites.extend(keys.into_iter().take(1));
    } else {
        for k in &keys {
            app.software.favorites.remove(k);
        }
    }
    // The grid shows its hearts again (and the Favorites filter its titles).
    app.software.generation += 1;
    if let Some(file) = &app.software.favorites_file {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let mut lines: Vec<&String> = app.software.favorites.iter().collect();
        lines.sort();
        let _ = std::fs::write(file, lines.iter().map(|l| format!("{l}\n")).collect::<String>());
    }
    on
}

/// A stable hash of a text (FNV-1a), for file names.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The list kept for `name` in the lists folder.
fn list_file(app: &App, name: &str) -> Option<PathBuf> {
    app.software.lists_folder.as_ref().map(|f| f.join(name))
}

fn keep_list(file: Option<PathBuf>, bytes: &[u8]) {
    let Some(file) = file else { return };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = std::fs::write(file, bytes);
}

const ARCHIVE_LIST: &str = "internet-archive.json";
/// Pouet's CPC prods and the date of the dump they come from.
const POUET_LIST: &str = "pouet.json";

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct PouetKept {
    date: String,
    prods: Vec<remote::PouetProd>,
}

/// Genesis8bit's pages as they came (page, HTML), read again when the screen opens.
const GENESIS_LIST: &str = "genesis8bit.json";

fn genesis_entries(pages: &[(String, String)]) -> Vec<Entry> {
    pages
        .iter()
        .flat_map(|(page, html)| {
            let kind = remote::GENESIS_PAGES.iter().find(|(p, _)| p == page).map_or("", |(_, k)| k);
            remote::genesis_list(html, page, kind)
        })
        .collect()
}

/// CPC-Power's list (its database export), and the day it was fetched: once a day at most.
const CPC_POWER_LIST: &str = "cpc-power.json";

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct CpcPowerKept {
    day: u64,
    titles: Vec<(u32, String, Option<u32>, String, String)>,
}

fn today() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

fn source_list(url: &str) -> String {
    format!("source-{:016x}.json", fnv(url))
}

impl Software {
    /// Where downloaded disks are kept (desktop).
    pub(crate) fn disks_folder_root(&self) -> Option<PathBuf> {
        self.cache.clone()
    }

    /// The internet sources and the ones the user added (their addresses kept in `data`), each
    /// with the list kept from last time; the new lists are fetched when the screen opens.
    pub fn load(data: Option<PathBuf>) -> Self {
        let lists_folder = if cfg!(target_os = "emscripten") { None } else { data.as_ref().map(|d| d.join("lists")) };
        let kept = |name: &str| lists_folder.as_ref().and_then(|f| std::fs::read(f.join(name)).ok());
        let mut sources = Vec::new();
        let archive: Vec<Entry> = kept(ARCHIVE_LIST)
            .and_then(|b| serde_json::from_slice::<Vec<(String, String)>>(&b).ok())
            .map(|list| list.into_iter().map(|(id, title)| remote::archive_entry(id, &title)).collect())
            .unwrap_or_default();
        let state = if archive.is_empty() { State::Loading } else { State::Ready };
        sources.push(Source { kind: Kind::Archive, url: None, name: "Internet Archive".into(), entries: archive, state });
        // CPC-Power, Genesis8bit and pouet.net answer no browser page (no CORS): in the browser
        // they are read through the CORS helper, or left out when the build has none.
        let (mut cpc_power_day, mut pouet_date) = (0, String::new());
        if remote::proxied_sources() {
            let kept_power: CpcPowerKept = kept(CPC_POWER_LIST).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let entries: Vec<Entry> = kept_power.titles.into_iter().map(|(num, title, year, author, kind)| remote::cpc_power_entry(num, title, year, author, kind)).collect();
            let state = if entries.is_empty() { State::Loading } else { State::Ready };
            sources.push(Source { kind: Kind::CpcPower, url: None, name: "CPC-Power".into(), entries, state });
            cpc_power_day = kept_power.day;

            let pages: Vec<(String, String)> = kept(GENESIS_LIST).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let entries = genesis_entries(&pages);
            let state = if entries.is_empty() { State::Loading } else { State::Ready };
            sources.push(Source { kind: Kind::Genesis, url: None, name: "Genesis8bit".into(), entries, state });

            let kept_pouet: PouetKept = kept(POUET_LIST).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let entries: Vec<Entry> = kept_pouet.prods.iter().map(remote::pouet_entry).collect();
            let state = if entries.is_empty() { State::Loading } else { State::Ready };
            sources.push(Source { kind: Kind::Pouet, url: None, name: "Pouët".into(), entries, state });
            pouet_date = kept_pouet.date;
        }
        let file = data.as_ref().map(|d| d.join("sources.txt"));
        let letter_file = data.as_ref().map(|d| d.join("software-letter.txt"));
        let letter = letter_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| t.trim().chars().next()).filter(|c| *c == '0' || c.is_ascii_uppercase());
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            for url in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let index = kept(&source_list(url)).and_then(|b| serde_json::from_slice::<Index>(&b).ok());
                sources.push(match index {
                    Some(index) => Source { kind: Kind::Index, url: Some(url.to_owned()), name: index.name, entries: index.entries, state: State::Ready },
                    None => Source { kind: Kind::Index, url: Some(url.to_owned()), name: url.to_owned(), entries: Vec::new(), state: State::Loading },
                });
            }
        }
        Software { sources, file, letter, letter_file, cache: data.map(|d| d.join("disks")), lists_folder, limit: PAGE_SIZE, pouet_date, cpc_power_day, ..Default::default() }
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
        "software-item" | "play" => Some(Page::Item),
        "software-sources" => Some(Page::Sources),
        _ => None,
    };
}

/// A source's answer: read now, or once the list's screen is in place when it is sliding in.
fn when_in_place(cx: &mut Cx, read: impl FnOnce(&mut App, &mut Cx) + 'static) {
    cx.postpone_before_draw(move |app: &mut App, cx| {
        if app.software.sliding {
            app.software.waiting.push(Box::new(read));
        } else {
            read(app, cx);
        }
    });
}

/// The list's screen is in place (or gone): the answers that came during its slide are read and
/// the pictures held go on their cards (each card's current one: a recycled card may show
/// another title by now).
pub fn slide_done(app: &mut App, cx: &mut Cx) {
    app.software.sliding = false;
    for read in std::mem::take(&mut app.software.waiting) {
        read(app, cx);
    }
    let (held, _) = std::mem::take(&mut *app.software.held.borrow_mut());
    for image in held {
        let Some(source) = app.software.bound.borrow().get(&ControlId::from(image)).cloned() else { continue };
        let picture = shown_picture(app, &source);
        if let Some(mut i) = cx.get_mut(image)
            && i.p.source.is_empty()
        {
            i.set_source(picture);
        }
    }
}

/// Asks once a run for the lists of every source: the kept ones show until the new ones are here.
fn load_sources(app: &mut App, cx: &mut Cx) {
    for (i, source) in app.software.sources.iter().enumerate() {
        if let Some(url) = &source.url
            && app.software.asked.insert(url.clone())
        {
            let url = url.clone();
            cx.fetch_bytes(&url.clone(), move |cx, bytes| {
                when_in_place(cx, move |app: &mut App, _cx| source_arrived(app, i, &url, bytes));
            });
        }
    }
    if !std::mem::replace(&mut app.software.archive_asked, true) {
        app.software.archive_fresh.clear();
        archive_page(cx, 1);
    }
    if source_index(app, Kind::Genesis).is_some() && !std::mem::replace(&mut app.software.genesis_asked, true) {
        app.software.genesis_fresh.clear();
        genesis_page(cx, 0);
    }
    if source_index(app, Kind::Pouet).is_some() && !std::mem::replace(&mut app.software.pouet_asked, true) {
        pouet_check(cx);
    }
    if let Some(i) = source_index(app, Kind::CpcPower)
        && !std::mem::replace(&mut app.software.cpc_power_asked, true)
        && (app.software.cpc_power_day != today() || app.software.sources[i].entries.is_empty())
    {
        cpc_power_list(cx);
    }
}

/// Pouet's CPC prods: our helper's short list of them; when it does not answer, pouet.net's own
/// newest dump. Either lands in `pouet_parsed`.
fn pouet_check(cx: &mut Cx) {
    cx.fetch_bytes(&remote::pouet_cpc_url(), |cx, bytes| {
        when_in_place(cx, move |app: &mut App, cx| {
            let Some((date, prods)) = remote::pouet_cpc_list(&bytes) else {
                pouet_dump(cx);
                return;
            };
            let Some(i) = source_index(app, Kind::Pouet) else { return };
            if date == app.software.pouet_date && !app.software.sources[i].entries.is_empty() {
                return;
            }
            if let Ok(mut s) = app.software.pouet_parsed.lock() {
                *s = Some(PouetKept { date, prods });
            }
        });
    });
}

/// Pouet's dumps: the newest one is downloaded (15 MB) only when the kept list comes from an
/// older one; it is unpacked and read on a thread of its own, and lands in `pouet_parsed`.
fn pouet_dump(cx: &mut Cx) {
    cx.fetch_bytes(&remote::via(remote::POUET_DUMPS), |cx, bytes| {
        when_in_place(cx, move |app: &mut App, cx| {
            let Some(i) = source_index(app, Kind::Pouet) else { return };
            let Some((date, url)) = remote::pouet_newest_dump(&bytes) else {
                if app.software.sources[i].entries.is_empty() {
                    app.software.sources[i].state = State::Failed(tr("no answer from pouet.net").into());
                    app.software.generation += 1;
                }
                return;
            };
            if date == app.software.pouet_date && !app.software.sources[i].entries.is_empty() {
                return;
            }
            if app.software.sources[i].entries.is_empty() {
                app.software.progress_text = tr("Loading Pouët's list (its weekly dump, 15 MB)…").into();
            }
            let slot = app.software.pouet_parsed.clone();
            cx.fetch_bytes(&remote::via(&url), move |_cx, gz| {
                let read = move || {
                    let prods = remote::pouet_cpc_prods(&zip::gunzip(&gz)?)?;
                    Some(PouetKept { date, prods })
                };
                let deliver = move |kept: Option<PouetKept>| {
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(kept.unwrap_or_default());
                    }
                };
                #[cfg(not(target_os = "emscripten"))]
                std::thread::spawn(move || deliver(read()));
                #[cfg(target_os = "emscripten")]
                deliver(read());
            });
        });
    });
}

/// Every frame: Pouet's new list, once read, replaces the kept one and is kept.
fn pouet_arrived(app: &mut App) {
    // Read once the list's screen is in place, as the other sources' answers.
    if app.software.sliding {
        return;
    }
    let Some(kept) = app.software.pouet_parsed.try_lock().ok().and_then(|mut s| s.take()) else { return };
    let Some(i) = source_index(app, Kind::Pouet) else { return };
    if app.software.progress_text == tr("Loading Pouët's list (its weekly dump, 15 MB)…") {
        app.software.progress_text.clear();
    }
    if kept.prods.is_empty() {
        if app.software.sources[i].entries.is_empty() {
            app.software.sources[i].state = State::Failed(tr("its dump could not be read").into());
            app.software.generation += 1;
        }
        return;
    }
    if let Ok(json) = serde_json::to_vec(&kept) {
        keep_list(list_file(app, POUET_LIST), &json);
    }
    replace_entries(app, i, kept.prods.iter().map(remote::pouet_entry).collect());
    app.software.sources[i].state = State::Ready;
    app.software.pouet_date = kept.date;
    app.software.generation += 1;
}

/// Genesis8bit's page `n` (of `GENESIS_PAGES`), the next one asked for when it arrives, one at a
/// time. Its titles show as the pages come the first time; after, the new list takes the kept
/// one's place once all pages are here, and is kept.
fn genesis_page(cx: &mut Cx, n: usize) {
    let Some((page, _)) = remote::GENESIS_PAGES.get(n) else { return };
    cx.fetch_bytes(&remote::via(&remote::genesis_page_url(page)), move |cx, bytes| {
        when_in_place(cx, move |app: &mut App, cx| {
            let Some(i) = source_index(app, Kind::Genesis) else { return };
            let first_time = app.software.sources[i].state == State::Loading;
            if bytes.is_empty() {
                // No answer: the kept list stays; with none, the source says so.
                if first_time && app.software.genesis_fresh.is_empty() {
                    app.software.sources[i].state = State::Failed(tr("no answer from genesis8bit.fr").into());
                    app.software.generation += 1;
                }
                return;
            }
            let (page, _) = remote::GENESIS_PAGES[n];
            app.software.genesis_fresh.push((page.to_owned(), remote::latin1(&bytes)));
            let done = n + 1 == remote::GENESIS_PAGES.len();
            if first_time || done {
                let entries = genesis_entries(&app.software.genesis_fresh);
                let source = &app.software.sources[i];
                if first_time || entries.len() != source.entries.len() || entries.iter().zip(&source.entries).any(|(a, b)| a.id != b.id || a.description != b.description) {
                    replace_entries(app, i, entries);
                    app.software.generation += 1;
                }
                if done {
                    app.software.sources[i].state = State::Ready;
                    if let Ok(json) = serde_json::to_vec(&app.software.genesis_fresh) {
                        keep_list(list_file(app, GENESIS_LIST), &json);
                    }
                }
            }
            if !done {
                genesis_page(cx, n + 1);
            }
        });
    });
}

/// A source's name in a link to one of its titles.
fn kind_slug(kind: Kind) -> &'static str {
    match kind {
        Kind::Index => "index",
        Kind::Archive => "archive",
        Kind::CpcPower => "cpc-power",
        Kind::Genesis => "genesis8bit",
        Kind::Pouet => "pouet",
    }
}

fn kind_from_slug(slug: &str) -> Option<Kind> {
    [Kind::Index, Kind::Archive, Kind::CpcPower, Kind::Genesis, Kind::Pouet].into_iter().find(|k| kind_slug(*k) == slug)
}

/// Source `i`'s list becomes `entries` (a newer or longer one). The titles whose details were
/// read or asked for keep them, and the title page shown stays on its title: a list arriving page
/// by page never sends that page back to "Reading its details…".
fn replace_entries(app: &mut App, i: usize, mut entries: Vec<Entry>) {
    let old = std::mem::take(&mut app.software.sources[i].entries);
    for read in old.iter().filter(|o| o.details != Details::Wanted) {
        if let Some(entry) = entries.iter_mut().find(|e| e.id == read.id) {
            entry.description = read.description.clone();
            entry.screenshot = read.screenshot.clone();
            entry.download = read.download.clone();
            entry.details = read.details.clone();
            entry.dumps = read.dumps.clone();
        }
    }
    if let Some((s, e)) = app.software.item
        && s == i
        && let Some(shown) = old.get(e)
    {
        app.software.item = entries.iter().position(|n| n.id == shown.id).map(|e| (s, e));
    }
    app.software.sources[i].entries = entries;
}

/// Title `id` of source `s`, wherever its list has it now (lists are replaced while details load).
fn entry_mut<'a>(app: &'a mut App, s: usize, id: &str) -> Option<&'a mut Entry> {
    app.software.sources.get_mut(s)?.entries.iter_mut().find(|e| e.id == id)
}

/// Title `id` of the first source of `kind`, where the catalogue has it now.
fn find_title(app: &App, kind: Kind, id: &str) -> Option<(usize, usize)> {
    app.software.sources.iter().enumerate().filter(|(_, s)| s.kind == kind).find_map(|(s, source)| Some((s, source.entries.iter().position(|e| e.id == id)?)))
}

fn source_index(app: &App, kind: Kind) -> Option<usize> {
    app.software.sources.iter().position(|s| s.kind == kind)
}

/// Page `page` of the Internet Archive's CPC library; the next one asked for when it arrives. With
/// no list kept, each page shows as it comes; with one, the new list takes its place once whole
/// (and only when it differs), then is kept.
fn archive_page(cx: &mut Cx, page: usize) {
    cx.fetch_bytes(&remote::archive_search_url(page), move |cx, bytes| {
        when_in_place(cx, move |app: &mut App, cx| {
            let Some(i) = source_index(app, Kind::Archive) else { return };
            let Some((total, entries)) = remote::archive_list(&bytes) else {
                app.software.progress_text.clear();
                if app.software.sources[i].entries.is_empty() {
                    app.software.sources[i].state = State::Failed(tr("no answer from archive.org").into());
                    app.software.generation += 1;
                }
                return;
            };
            app.software.archive_fresh.extend(entries);
            let fetched = app.software.archive_fresh.len();
            let done = fetched >= total || page * remote::ARCHIVE_PAGE >= total;
            let first_time = app.software.sources[i].state == State::Loading;
            if first_time || done {
                let same = !first_time && {
                    let now = &app.software.sources[i].entries;
                    now.len() == fetched && now.iter().zip(&app.software.archive_fresh).all(|(a, b)| a.id == b.id)
                };
                if !same {
                    replace_entries(app, i, app.software.archive_fresh.clone());
                    app.software.generation += 1;
                }
                if first_time && !done {
                    app.software.sources[i].state = State::Loading;
                } else {
                    app.software.sources[i].state = State::Ready;
                }
            }
            app.software.progress_text = if done {
                String::new()
            } else if first_time {
                trf("Loading the Internet Archive's list: {fetched} of {total}…", &[("fetched", &fetched.to_string()), ("total", &total.to_string())])
            } else {
                tr("Updating the Internet Archive's list…").into()
            };
            if done {
                let kept: Vec<(&str, String)> = app.software.archive_fresh.iter().map(|e| (e.id.as_str(), e.full_title.clone())).collect();
                if let Ok(json) = serde_json::to_vec(&kept) {
                    keep_list(list_file(app, ARCHIVE_LIST), &json);
                }
            } else {
                archive_page(cx, page + 1);
            }
        });
    });
}

/// CPC-Power's whole list (its database export, 1.6 MB), kept for the day.
fn cpc_power_list(cx: &mut Cx) {
    cx.fetch_bytes(&remote::via(&remote::cpc_power_export_url()), |cx, bytes| {
        when_in_place(cx, move |app: &mut App, _cx| {
            let Some(i) = source_index(app, Kind::CpcPower) else { return };
            let found = remote::cpc_power_export(&remote::latin1(&bytes));
            if found.is_empty() {
                // No answer: the kept list stays; with none, the source says so.
                if app.software.sources[i].entries.is_empty() {
                    app.software.sources[i].state = State::Failed(tr("no answer from cpc-power.com").into());
                    app.software.generation += 1;
                }
                return;
            }
            let titles: Vec<(u32, &str, Option<u32>, &str, &str)> = found
                .iter()
                .filter_map(|e| match e.remote {
                    Remote::CpcPower(num) => Some((num, e.title.as_str(), e.year, e.author.as_str(), e.kind.as_str())),
                    _ => None,
                })
                .collect();
            if let Ok(json) = serde_json::to_vec(&serde_json::json!({ "day": today(), "titles": titles })) {
                keep_list(list_file(app, CPC_POWER_LIST), &json);
            }
            app.software.cpc_power_day = today();
            replace_entries(app, i, found);
            app.software.sources[i].state = State::Ready;
            app.software.generation += 1;
        });
    });
}


fn source_arrived(app: &mut App, i: usize, url: &str, bytes: Vec<u8>) {
    let file = list_file(app, &source_list(url));
    if app.software.sources.get(i).is_none_or(|s| s.url.as_deref() != Some(url)) {
        return;
    }
    // No answer, or no index: the kept list stays when there is one.
    match serde_json::from_slice::<Index>(&bytes) {
        Ok(index) => {
            replace_entries(app, i, index.entries);
            app.software.sources[i].name = index.name;
            app.software.sources[i].state = State::Ready;
            keep_list(file, &bytes);
        }
        Err(_) if !app.software.sources[i].entries.is_empty() => {}
        Err(_) if bytes.is_empty() => app.software.sources[i].state = State::Failed(tr("no answer from that address").into()),
        Err(error) => app.software.sources[i].state = State::Failed(format!("not a DrawnCPC index ({error})")),
    }
    app.software.generation += 1;
}

/// The routes of the Software screens.
pub fn routes(shell: Build<SkiaShell>) -> Build<SkiaShell> {
    shell
        .titles([("software", tr("Find Software")), ("software-item", tr("Software")), ("play", tr("Software")), ("software-sources", tr("Sources"))])
        .route("software", |app: &mut App, _| list_page(app))
        .route("software-item", |app: &mut App, arguments| {
            let text = |key: &str| arguments.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            let number = |key: &str| text(key).and_then(|v| v.parse::<usize>().ok());
            let title = text("from").and_then(|f| kind_from_slug(&f)).zip(text("id"));
            // An older link: the places in the lists.
            let place = number("source").zip(number("entry"));
            item_route(app, title, place, text("play").as_deref() == Some("1"))
        })
        // A link that starts a title: `play?archive=<id>`.
        .route("play", |app: &mut App, arguments| {
            let title = arguments.first().and_then(|(slug, id)| Some((kind_from_slug(slug)?, id.clone())));
            item_route(app, title, None, true)
        })
        .route("software-sources", |app: &mut App, _| sources_page(app))
}

/// A title's page from a link: the title shows once its source has it; `autoplay` starts it.
fn item_route(app: &mut App, title: Option<(Kind, String)>, place: Option<(usize, usize)>, autoplay: bool) -> Build<SkiaScroll> {
    app.software.linked = None;
    app.software.autoplay = autoplay;
    match title {
        Some((kind, id)) => match find_title(app, kind, &id) {
            Some(found) => app.software.item = Some(found),
            None => {
                app.software.item = None;
                app.software.linked = Some((kind, id));
            }
        },
        None => {
            if place.is_some() {
                app.software.item = place;
            }
        }
    }
    item_page(app)
}

/// File > From Internet: the catalogue, over the screen showing.
pub fn open(app: &mut App, cx: &mut Cx) {
    // Already showing: it stays as it is, no second push.
    if !crate::screen_over(app, cx, "software") {
        return;
    }
    // It slides in: the shell's navigated event (`slide_done`) says when it is in place. A link
    // or the browser's history shows it at once, without a slide.
    app.software.sliding = true;
    cx.go_to(app.shell, "software", true);
    cx.focus(None::<ControlId>);
    load_sources(app, cx);
}

/// Every frame on a Software screen: the grid and the source list follow the sources.
pub fn tick(app: &mut App, cx: &mut Cx) {
    check_tick(app, cx);
    #[cfg(not(target_os = "emscripten"))]
    if let Some(bytes) = app.software.download.as_ref().and_then(|(rx, _, _)| rx.try_recv().ok())
        && let Some((_, entry, cached)) = app.software.download.take()
    {
        downloaded(app, cx, &entry, cached, bytes);
    }
    pouet_arrived(app);
    match app.software.page {
        Some(Page::List) => {
            // Opened from a link, not from the menu: the sources are asked for here (once).
            load_sources(app, cx);
            let key = (app.software.query.clone(), app.software.filter, app.software.letter, app.software.generation);
            let grid = app.software.grid;
            if app.software.grid_shown.as_ref() != Some(&key) {
                // Another search, source or letter: the new list starts at its top. More titles
                // arriving for the same choice keep the place.
                if app.software.grid_shown.as_ref().is_some_and(|(q, f, l, _)| (q, f, l) != (&key.0, &key.1, &key.2)) {
                    cx.scroll_to(app.software.list_scroll, 0.0, 0.0, 0.0);
                }
                app.software.grid_shown = Some(key);
                app.software.groups = visible(app);
                app.software.limit = app.software.limit.max(PAGE_SIZE);
                cx.items_reset(grid);
                let empty = app.software.groups.is_empty();
                if let Some(mut label) = cx.get_mut(app.software.nothing) {
                    label.set_is_visible(empty);
                    label.set_text(if app.software.filter == Some(FAVORITES) && app.software.favorites.is_empty() {
                        tr("No favorites yet: press the heart on a title.")
                    } else {
                        tr("Nothing matches. Try another word, or another source.")
                    });
                }
                let total: usize = app.software.groups.iter().map(Vec::len).sum();
                let titles = app.software.groups.len();
                if let Some(mut label) = cx.get_mut(app.software.count) {
                    label.set_text(if total == 1 {
                        tr("1 title").to_owned()
                    } else if total > titles {
                        trf("{titles} titles ({total} versions)", &[("titles", &titles.to_string()), ("total", &total.to_string())])
                    } else {
                        trf("{titles} titles", &[("titles", &titles.to_string())])
                    });
                }
            }
            let progress = app.software.progress_text.clone();
            if let Some(mut label) = cx.get_mut(app.software.progress)
                && label.p.text != progress
            {
                label.set_text(progress);
            }
            // As many columns of cards as the window's width holds.
            let width = (cx.canvas_size().width - 48.0).min(1100.0 - 48.0);
            let compact = cx.canvas_size().width < crate::cpc_keyboard::COMPACT_BELOW;
            // A phone: two smaller cards a row, so more titles show at once.
            let columns = (((width + CARD_GAP) / (CARD_WIDTH + CARD_GAP)).floor() as i32).max(if compact { 2 } else { 1 });
            if compact != app.software.compact {
                app.software.compact = compact;
                app.software.generation += 1;
            }
            if columns != app.software.columns {
                app.software.columns = columns;
                if let Some(mut layout) = cx.get_mut(grid) {
                    layout.set_split(columns);
                }
            }
            if app.software.filter_shown != Some(app.software.filter) {
                app.software.filter_shown = Some(app.software.filter);
                for (filter, handle) in app.software.filters.clone() {
                    let on = filter == app.software.filter;
                    if let Some(mut b) = cx.get_mut(handle) {
                        b.set_background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }));
                        b.set_stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT });
                        b.set_accessibility_is_pressed(Some(on));
                    }
                }
            }
            if app.software.letter_shown != Some(app.software.letter) {
                app.software.letter_shown = Some(app.software.letter);
                for (letter, handle) in app.software.letter_buttons.clone() {
                    let on = app.software.letter == letter;
                    if let Some(mut b) = cx.get_mut(handle) {
                        b.set_background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }));
                        b.set_stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT });
                        b.set_accessibility_is_pressed(Some(on));
                    }
                }
            }
        }
        Some(Page::Item) if app.software.linked.is_some() => waiting_tick(app, cx),
        Some(Page::Item) => {
            item_tick(app, cx);
            autoplay_tick(app, cx);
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
fn visible(app: &App) -> Vec<Vec<(usize, usize)>> {
    let query = app.software.query.trim().to_lowercase();
    let favorites = app.software.filter == Some(FAVORITES);
    let mut list = Vec::new();
    for (s, source) in app.software.sources.iter().enumerate() {
        if app.software.filter.is_some_and(|f| f != s && f != FAVORITES) {
            continue;
        }
        for (e, entry) in source.entries.iter().enumerate() {
            if app.software.letter.is_some_and(|l| first_letter(&entry.title) != l) {
                continue;
            }
            if favorites && !app.software.favorites.contains(&favorite_key(source, entry)) {
                continue;
            }
            let text = format!("{} {} {} {}", entry.title, entry.author, entry.kind, entry.description).to_lowercase();
            if query.split_whitespace().all(|word| text.contains(word)) {
                list.push((s, e));
            }
        }
    }
    list.sort_by_cached_key(|(s, e)| app.software.sources[*s].entries[*e].title.to_lowercase());
    if app.software.filter.is_some() && !favorites {
        return list.into_iter().map(|x| vec![x]).collect();
    }
    // All sources (and the favorites): one card for a title several of them carry (or one
    // carries in versions), the first source's in front.
    let mut groups: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut by_name: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (s, e) in list {
        let name = same_name(&app.software.sources[s].entries[e].title);
        match by_name.get(&name) {
            Some(&i) => groups[i].push((s, e)),
            None => {
                by_name.insert(name, groups.len());
                groups.push(vec![(s, e)]);
            }
        }
    }
    groups
}

/// The letter a title is listed under: its first character, A to Z (accents dropped), or '0'
/// for one that starts with a digit or a symbol.
pub(crate) fn first_letter(title: &str) -> char {
    let c = title.trim_start().chars().next().unwrap_or('0');
    let base = match c.to_ascii_uppercase() {
        'À'..='Å' | 'à'..='å' => 'A',
        'Ç' | 'ç' => 'C',
        'È'..='Ë' | 'è'..='ë' => 'E',
        'Ì'..='Ï' | 'ì'..='ï' => 'I',
        'Ñ' | 'ñ' => 'N',
        'Ò'..='Ö' | 'ò'..='ö' => 'O',
        'Ù'..='Ü' | 'ù'..='ü' => 'U',
        other => other,
    };
    if base.is_ascii_uppercase() { base } else { '0' }
}

/// A title as it compares with the same title elsewhere: letters and digits only, lower case,
/// a leading or trailing "the" left out.
fn same_name(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let words: Vec<&String> = words.iter().enumerate().filter(|(i, w)| !(w.as_str() == "the" && (*i == 0 || *i + 1 == words.len()))).map(|(_, w)| w).collect();
    words.iter().map(|w| w.as_str()).collect::<Vec<_>>().join("")
}

/// The other versions of the title shown: same name, in any source.
fn versions(app: &App, s: usize, e: usize) -> Vec<(usize, usize)> {
    let name = same_name(&app.software.sources[s].entries[e].title);
    let mut list = Vec::new();
    for (si, source) in app.software.sources.iter().enumerate() {
        for (ei, entry) in source.entries.iter().enumerate() {
            if (si, ei) != (s, e) && same_name(&entry.title) == name {
                list.push((si, ei));
            }
        }
    }
    list
}

/// The picture a card image shows for `source`: its address (the engine downloads it, holds
/// loads back while the list flings and keeps pictures on disk between starts), nothing when it
/// gave no picture this run.
fn bound_picture(app: &App, source: &str, image: Handle<SkiaImage>) -> String {
    app.software.bound.borrow_mut().insert(image.into(), source.to_owned());
    shown_picture(app, source)
}

/// The address a picture is shown from (through the helper in the browser); nothing when it gave
/// no picture this run.
fn shown_picture(app: &App, source: &str) -> String {
    if app.software.missing.contains(source) { String::new() } else { remote::via(source) }
}

/// A card image whose picture cannot be had (none at the address, or not a picture): the address
/// is not asked again this run, and the card shows its title cover while it still shows `url`.
fn picture_failed(app: &mut App, cx: &mut Cx, image: Handle<SkiaImage>) {
    let Some(url) = app.software.bound.borrow().get(&ControlId::from(image)).cloned() else { return };
    app.software.missing.insert(url.clone());
    show_cover_for(app, cx, image, &url);
}

fn show_cover_for(app: &App, cx: &mut Cx, image: Handle<SkiaImage>, url: &str) {
    if app.software.bound.borrow().get(&ControlId::from(image)).is_some_and(|c| c != url) {
        return;
    }
    let Some((cover, label, title)) = app.software.covers.borrow().get(&ControlId::from(image)).cloned() else { return };
    if let Some(mut c) = cx.get_mut(cover) {
        c.set_is_visible(true);
    }
    if let Some(mut l) = cx.get_mut(label) {
        l.set_text(title.to_uppercase());
    }
    if let Some(mut i) = cx.get_mut(image) {
        i.set_source(String::new());
    }
}

fn meta(entry: &Entry) -> String {
    let year = entry.year.map(|y| y.to_string());
    [year.as_deref(), Some(entry.author.as_str()).filter(|a| !a.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// The parts of a card the bind fills.
#[derive(Default)]
struct CardHandles {
    picture: Handle<SkiaLayout>,
    card: Handle<SkiaShape>,
    image: Handle<SkiaImage>,
    kind: Handle<SkiaLabel>,
    kind_chip: Handle<SkiaShape>,
    count: Handle<SkiaLabel>,
    count_chip: Handle<SkiaShape>,
    title: Handle<SkiaLabel>,
    meta: Handle<SkiaLabel>,
    cover: Handle<SkiaShape>,
    cover_title: Handle<SkiaLabel>,
    heart: Handle<SkiaShape>,
    heart_icon: Handle<SkiaSvg>,
}

/// The CPC's own screen colors at power on: yellow on blue.
const COVER_BACK: u32 = 0xFF00_0080;
const COVER_TEXT: u32 = 0xFFFF_FF00;

/// A title with no screenshot shows its name in the CPC's screen colors instead.
fn cover(font_size: f32, title: String, label: &mut Handle<SkiaLabel>) -> Build<SkiaShape> {
    SkiaShape::new()
        .fill()
        .corner_radius(6)
        .background_color(Color::new(COVER_BACK))
        .padding(16)
        .accessibility_role(Aria::PRESENTATION)
        .children(
            SkiaLabel::new(title)
                .font_family(tools::MONO)
                .font_size(font_size)
                .text_color(Color::new(COVER_TEXT))
                .horizontal_text_alignment(TextAlignment::Center)
                .fill_x()
                .vertical_options(LayoutOptions::Center)
                .max_lines(4)
                .assign(label),
        )
}

#[cfg(test)]
thread_local! {
    /// Cards the template made on this thread (a test's headless app).
    static CARDS_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One card of the recycled grid; `bind_card` gives it its title.
fn card_template() -> (Build<SkiaShape>, CardHandles) {
    #[cfg(test)]
    CARDS_MADE.with(|c| c.set(c.get() + 1));
    let mut h = CardHandles::default();
    let badge = |label: &mut Handle<SkiaLabel>, shape: &mut Handle<SkiaShape>| {
        SkiaShape::new()
            .corner_radius(8)
            .background_color(Color::new(CHIP))
            .padding((8, 2))
            .accessibility_role(Aria::PRESENTATION)
            .children(SkiaLabel::new("").font_size(11).text_color(Color::new(TEXT)).assign(label))
            .assign(shape)
    };
    let card = SkiaShape::new()
        .corner_radius(10)
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .fill_x()
        .padding(6)
        .accessibility_role(Aria::BUTTON)
        .accessibility_hint(tr("Shows the title, with Play"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(Color::new(if on { CARD_HOVER } else { CARD })))
        .on_tapped(|me, app: &mut App, cx| {
            if let Some(&(s, e)) = me.base().context_index.and_then(|i| app.software.groups.get(i)).and_then(|g| g.first()) {
                show_item(app, cx, s, e);
            }
        })
        .children(SkiaStack::new().spacing(6).fill_x().children((
            // The kind and the number of versions as badges on the screenshot.
            SkiaLayer::new().fill_x().height_request(CARD_PICTURE).assign(&mut h.picture).children((
                cover(16.0, String::new(), &mut h.cover_title).is_visible(false).assign(&mut h.cover),
                SkiaImage::new(String::new())
                    .fill()
                    .aspect(TransformAspect::AspectFit)
                    .accessibility_role(Aria::PRESENTATION)
                    // In the browser the image loads the address itself: a failure says so here.
                    .on_error(|me, app: &mut App, cx, _source| picture_failed(app, cx, me))
                    .assign(&mut h.image),
                badge(&mut h.kind, &mut h.kind_chip).horizontal_options(LayoutOptions::Start).vertical_options(LayoutOptions::Start).margin(8),
                badge(&mut h.count, &mut h.count_chip).horizontal_options(LayoutOptions::End).vertical_options(LayoutOptions::Start).margin(8),
            )),
            // Title and year, with the heart at their right.
            SkiaLayer::new().fill_x().children((
                SkiaStack::new().spacing(6).fill_x().margin((0, 0, 38, 0)).children((
                    SkiaLabel::new("").font_size(14).text_color(Color::new(TEXT)).max_lines(1).margin((4, 2, 4, 0)).accessibility_role(Aria::PRESENTATION).assign(&mut h.title),
                    SkiaLabel::new("").font_size(12).text_color(Color::new(MUTED)).max_lines(1).margin((4, 0, 4, 4)).accessibility_role(Aria::PRESENTATION).assign(&mut h.meta),
                )),
                heart(false, &mut h.heart_icon, |app, _cx, id| {
                    let Some(group) = app.software.hearts.borrow().get(&id).and_then(|&i| app.software.groups.get(i)).cloned() else { return };
                    toggle_favorite(app, &group);
                })
                .horizontal_options(LayoutOptions::End)
                .vertical_options(LayoutOptions::Center)
                .assign(&mut h.heart),
            )),
        )))
        .assign(&mut h.card);
    (card, h)
}

/// Card `index` of the grid gets its group: the first version, and how many there are.
fn bind_card(h: &CardHandles, app: &App, index: usize, cx: &mut Cx) {
    let picture = if app.software.compact { CARD_PICTURE_COMPACT } else { CARD_PICTURE };
    if let Some(mut layer) = cx.get_mut(h.picture)
        && layer.base().p.height_request != picture
    {
        layer.set_height_request(picture);
    }
    let Some(group) = app.software.groups.get(index) else { return };
    let (s, e) = group[0];
    let source = &app.software.sources[s];
    let entry = &source.entries[e];
    let count = group.len();
    let mut places: Vec<&str> = Vec::new();
    for (gs, _) in group {
        let name = app.software.sources[*gs].name.as_str();
        if !places.contains(&name) {
            places.push(name);
        }
    }
    let versions = if count > 1 { trf(". {count} versions, from {places}", &[("count", &count.to_string()), ("places", &places.join(", "))]) } else { String::new() };
    let address = source.resolve(&entry.screenshot);
    let mut picture = bound_picture(app, &address, h.image);
    app.software.covers.borrow_mut().insert(h.image.into(), (h.cover, h.cover_title, entry.title.clone()));
    // Loaded pictures show with the screen; the others load now and show after the slide.
    if app.software.sliding && !picture.is_empty() {
        let mut held = app.software.held.borrow_mut();
        if held.1.contains(&picture) || cx.images().get(&picture).is_none() {
            cx.preload_images([picture.as_str()]);
            held.0.push(h.image);
            held.1.insert(std::mem::take(&mut picture));
        }
    }
    if let Some(mut image) = cx.get_mut(h.image) {
        image.set_source(picture);
    }
    if let Some(mut card) = cx.get_mut(h.card) {
        card.set_accessibility_label(format!("{}, {}. {}{versions}", entry.title, meta(entry), tr_any(&entry.kind)));
    }
    let text = |cx: &mut Cx, label: Handle<SkiaLabel>, text: String| {
        if let Some(mut l) = cx.get_mut(label) {
            l.set_text(text);
        }
    };
    text(cx, h.title, entry.title.clone());
    text(cx, h.meta, meta(entry));
    let no_picture = entry.screenshot.is_empty() || app.software.missing.contains(&address);
    if let Some(mut c) = cx.get_mut(h.cover) {
        c.set_is_visible(no_picture);
    }
    if no_picture {
        if let Some(mut l) = cx.get_mut(h.cover_title) {
            l.set_text(entry.title.to_uppercase());
        }
    }
    app.software.hearts.borrow_mut().insert(h.heart.into(), index);
    show_heart(cx, h.heart, h.heart_icon, group.iter().any(|&(s, e)| is_favorite(app, s, e)));
    text(cx, h.kind, tr_any(&entry.kind).to_owned());
    text(cx, h.count, format!("×{count}"));
    for (chip, on) in [(h.kind_chip, !entry.kind.is_empty()), (h.count_chip, count > 1)] {
        if let Some(mut c) = cx.get_mut(chip) {
            c.set_is_visible(on);
        }
    }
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

/// A title's page; its link names the source and the title's id, which stay when the lists change.
fn show_item(app: &mut App, cx: &mut Cx, s: usize, e: usize) {
    app.software.item = Some((s, e));
    let Some(source) = app.software.sources.get(s) else { return };
    let Some(entry) = source.entries.get(e) else { return };
    let arguments = vec![("from".into(), kind_slug(source.kind).into()), ("id".into(), entry.id.clone())];
    cx.go_to_with(app.shell, "software-item", true, arguments);
}

fn page(rows: Vec<Detached>) -> Build<SkiaScroll> {
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(tools::PAGE))
        .content(SkiaStack::new().spacing(14).padding((24, 20)).fill_x().maximum_width_request(1100).children(rows))
}

fn list_page(app: &mut App) -> Build<SkiaScroll> {
    app.software.page = Some(Page::List);
    app.software.grid_shown = None;
    app.software.limit = PAGE_SIZE;
    app.software.filter_shown = None;
    app.software.letter_shown = None;
    app.software.letter_buttons = std::iter::once(None).chain(std::iter::once('0').chain('A'..='Z').map(Some)).map(|c| (c, Handle::default())).collect();
    let current_letter = app.software.letter;
    let letter_buttons: Vec<Detached> = app
        .software
        .letter_buttons
        .iter_mut()
        .map(|(letter, handle)| {
            let letter = *letter;
            let on = current_letter == letter;
            let label = match letter {
                None => tr("All").to_owned(),
                Some('0') => tr("Digits and symbols").to_owned(),
                Some(letter) => trf("Starting with {letter}", &[("letter", &letter.to_string())]),
            };
            SkiaButton::new(letter.map_or(tr("All").to_uppercase(), String::from))
                .font_size(13)
                .text_color(Color::new(TEXT))
                .background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }))
                .stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT })
                .stroke_width(1)
                .corner_radius(6)
                // The button's own side padding leaves no room for a letter in 30 px; All is a word.
                .width_request(if letter.is_some() { 30 } else { 52 })
                .height_request(30)
                .padding(0)
                .accessibility_role(Aria::RADIO)
                .accessibility_label(label)
                .accessibility_is_pressed(Some(on))
                .on_hovered(move |me, app: &mut App, _cx, hover| {
                    let on = app.software.letter == letter;
                    me.set_background_color(Color::new(if on { tools::SELECTED } else if hover { crate::menu::BUTTON_HOVER } else { tools::BUTTON }));
                })
                // The letter shown taps off: every title again (as All does).
                .on_tapped(move |_me, app: &mut App, _cx| {
                    app.software.letter = if app.software.letter == letter { None } else { letter };
                    app.software.limit = PAGE_SIZE;
                    if let Some(file) = &app.software.letter_file {
                        if let Some(folder) = file.parent() {
                            let _ = std::fs::create_dir_all(folder);
                        }
                        let _ = std::fs::write(file, app.software.letter.map(String::from).unwrap_or_default());
                    }
                })
                .assign(handle)
                .into()
        })
        .collect();
    let mut filters: Vec<Option<usize>> = vec![None, Some(FAVORITES)];
    filters.extend((0..app.software.sources.len()).map(Some));
    app.software.filters = filters.iter().map(|f| (*f, Handle::default())).collect();
    let names: Vec<String> = app.software.sources.iter().map(|s| s.name.clone()).collect();
    let current = app.software.filter;
    let buttons: Vec<Detached> = app
        .software
        .filters
        .iter_mut()
        .map(|(filter, handle)| {
            let filter = *filter;
            let on = filter == current;
            let name = match filter {
                None => tr("All").to_owned(),
                Some(FAVORITES) => tr("Favorites").to_owned(),
                Some(i) => names[i].clone(),
            };
            SkiaButton::new(name)
                .font_size(13)
                .text_color(Color::new(TEXT))
                .background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }))
                .stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT })
                .stroke_width(1)
                .corner_radius(6)
                .height_request(30)
                .padding((12, 0))
                .accessibility_role(Aria::RADIO)
                .accessibility_is_pressed(Some(on))
                .on_hovered(move |me, app: &mut App, _cx, hover| {
                    let on = app.software.filter == filter;
                    me.set_background_color(Color::new(if on { tools::SELECTED } else if hover { crate::menu::BUTTON_HOVER } else { tools::BUTTON }));
                })
                .on_tapped(move |me, app: &mut App, _cx| {
                    // Out of the tree while its handler runs: the frame restyles the others.
                    me.set_background_color(Color::new(tools::SELECTED));
                    app.software.filter = filter;
                    app.software.limit = PAGE_SIZE;
                })
                .assign(handle)
                .into()
        })
        .collect();
    // The search, the sources and the count stay at the top while the cards scroll under them.
    let bar: Vec<Detached> = vec![
        // Wraps: in a phone-wide window Sources goes under the search.
        SkiaWrap::new()
            .spacing(10)
            .fill_x()
            .children((
                SkiaLayer::new().width_request(320).children((
                    field(app.software.query.clone(), tr("Search the software"), 320.0)
                        .padding((8.0, 6.0, 32.0, 6.0))
                        .assign(&mut app.software.search)
                        .placeholder_text(tr("Search titles, authors, kinds"))
                        .on_text_changed(|_me, app: &mut App, cx, text| {
                            app.software.query = text.to_owned();
                            app.software.limit = PAGE_SIZE;
                            if let Some(mut clear) = cx.get_mut(app.software.search_clear) {
                                clear.set_is_visible(!text.is_empty());
                            }
                        }),
                    SkiaShape::new()
                        .corner_radius(6)
                        .width_request(26)
                        .height_request(26)
                        .margin((0, 0, 2, 0))
                        .horizontal_options(LayoutOptions::End)
                        .vertical_options(LayoutOptions::Center)
                        .is_visible(!app.software.query.is_empty())
                        .accessibility_role(Aria::BUTTON)
                        .accessibility_can_interact(Some(true))
                        .accessibility_label(tr("Clear the search"))
                        .tooltip(tr("Clear"))
                        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(crate::menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
                        .children(SkiaSvg::from_string(crate::settings::CLEAR_ICON).width_request(12).height_request(12).tint_color(Color::new(MUTED)).horizontal_options(LayoutOptions::Center).vertical_options(LayoutOptions::Center))
                        .on_tapped(|me, app: &mut App, cx| {
                            app.software.query.clear();
                            app.software.limit = PAGE_SIZE;
                            me.set_is_visible(false);
                            if let Some(mut search) = cx.get_mut(app.software.search) {
                                search.set_text("");
                            }
                            cx.focus(Some(app.software.search));
                        })
                        .assign(&mut app.software.search_clear),
                )),
                button(tr("Sources…"), tr("The places the list comes from; add your own"), |app: &mut App, cx| cx.go_to(app.shell, "software-sources", true)).horizontal_options(LayoutOptions::End),
            ))
            .into(),
        // One line each, scrolled sideways where the window is too narrow for it.
        SkiaScroll::new()
            .orientation(ScrollOrientation::Horizontal)
            .fill_x()
            .content(SkiaRow::new().spacing(8).accessibility_role(Aria::RADIO_GROUP).accessibility_label(tr("Source")).children(buttons))
            .into(),
        SkiaScroll::new()
            .orientation(ScrollOrientation::Horizontal)
            .fill_x()
            .content(SkiaRow::new().spacing(4).accessibility_role(Aria::RADIO_GROUP).accessibility_label(tr("First letter")).children(letter_buttons))
            .into(),
        SkiaRow::new()
            .spacing(12)
            .children((
                caption("").assign(&mut app.software.count),
                caption("").assign(&mut app.software.progress),
            ))
            .into(),
    ];
    let header = SkiaStack::new()
        .spacing(0)
        .fill_x()
        .background_color(Color::new(tools::PAGE))
        .children((
            SkiaStack::new().spacing(12).padding((24, 16, 24, 12)).fill_x().maximum_width_request(1100).children(bar),
            SkiaShape::new().fill_x().height_request(1).background_color(Color::new(EDGE)).accessibility_role(Aria::PRESENTATION),
        ));
    let rows: Vec<Detached> = vec![
        caption(tr("Nothing matches. Try another word, or another source.")).is_visible(false).assign(&mut app.software.nothing).into(),
        // Cards for the rows on screen only, bound to the titles there as the list scrolls
        // (as the FiltersCamera gallery): uniform cards, every row measured as the first.
        SkiaLayout::new()
            .layout_type(LayoutType::Column)
            .split(app.software.columns.max(1))
            .spacing(CARD_GAP)
            .fill_x()
            .recycling_template(RecyclingTemplate::Enabled)
            .measure_items_strategy(MeasuringStrategy::MeasureFirst)
            .accessibility_role(Aria::LIST)
            .accessibility_label(tr("Software"))
            .assign(&mut app.software.grid)
            .items(|app: &App| app.software.limit.min(app.software.groups.len()), card_template, bind_card)
            .into(),
    ];
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(tools::PAGE))
        // A thin bar that shows while the list moves and fades a second after; the mouse can drag it.
        .scroll_bar(SkiaScrollBar::new().thickness(6).thumb_color(Color::from_argb(0x88, 0x9A, 0xA1, 0xB5)).is_draggable(true))
        .load_more_offset(LOAD_MORE_OFFSET)
        // The next page joins on the frame (`tick`); the scroll asks again once the content grew
        // when the end is still near, so a short list fills the window by itself.
        .on_load_more(|_me, app: &mut App, _cx| {
            if app.software.limit < app.software.groups.len() {
                app.software.limit += PAGE_SIZE;
            }
        })
        .header(header)
        .header_sticky(true)
        .assign(&mut app.software.list_scroll)
        .content(SkiaStack::new().spacing(14).padding((24, 14, 24, 20)).fill_x().maximum_width_request(1100).children(rows))
}

fn item_page(app: &mut App) -> Build<SkiaScroll> {
    app.software.page = Some(Page::Item);
    match item_rows(app) {
        Some(rows) => page(rows),
        // From a link, before the catalogue has the title: its rows come into this place once it does.
        None => {
            let text = if app.software.linked.is_some() { tr("Finding this title in the catalogue…") } else { tr("This title is gone from its source.") };
            page(vec![SkiaStack::new().spacing(14).fill_x().assign(&mut app.software.item_holder).children(caption(text).assign(&mut app.software.description)).into()])
        }
    }
}

/// The rows of the shown title's page; `None` when there is no such title (now).
fn item_rows(app: &mut App) -> Option<Vec<Detached>> {
    let Some((source, entry)) = app.software.item.and_then(|(s, e)| Some((app.software.sources.get(s)?, app.software.sources.get(s)?.entries.get(e)?.clone()))) else {
        return None;
    };
    // The picture its card showed, at the same address: already loaded, there in the first frame.
    let screenshot = shown_picture(app, &source.resolve(&entry.screenshot));
    let source_name = source.name.clone();
    let page_url = entry.page.clone();
    let is_cpc_power = matches!(entry.remote, Remote::CpcPower(_));
    app.software.extra_shown = None;
    app.software.choices.clear();
    app.software.picked.clear();
    // Title, then the buttons at once (they stay put), then what arrives later below them: the
    // status, CPC-Power's disks, the description.
    let mut heart_icon = Handle::default();
    let favorite = app.software.item.is_some_and(|(s, e)| is_favorite(app, s, e));
    let mut details: Vec<Detached> = vec![
        // The title, with its heart at the right.
        SkiaLayer::new()
            .fill_x()
            .children((
                tools::page_text(entry.title.clone()).font_size(22).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING).margin((0, 0, 44, 0)),
                heart(favorite, &mut heart_icon, |app, cx, _id| {
                    let Some(item) = app.software.item else { return };
                    let on = toggle_favorite(app, &[item]);
                    // The heart is out of the tree while its own handler runs: it changes after.
                    cx.postpone_before_draw(move |app: &mut App, cx| {
                        let (shape, icon) = app.software.favorite_heart;
                        show_heart(cx, shape, icon, on);
                    });
                })
                .horizontal_options(LayoutOptions::End)
                .vertical_options(LayoutOptions::Center)
                .assign(&mut app.software.favorite_heart.0),
            ))
            .into(),
        tools::page_text(meta(&entry)).font_size(14).text_color(Color::new(MUTED)).into(),
        chip(tr_any(&entry.kind)).horizontal_options(LayoutOptions::Start).into(),
    ];
    app.software.favorite_heart.1 = heart_icon;
    let mut buttons: Vec<Detached> = Vec::new();
    app.software.download_buttons.clear();
    app.software.downloads_shown_busy = None;
    if !is_cpc_power {
        let (mut play_handle, mut insert_handle) = (Handle::default(), Handle::default());
        buttons.push(button(tr("Play"), tr("Downloads the disk, puts it in drive A and starts it"), |app: &mut App, cx| {
            app.software.insert = false;
            play(app, cx);
        }).width_request(110).assign(&mut play_handle).into());
        buttons.push(button(tr("Insert"), tr("Downloads the disk and puts it in drive A, without starting it"), |app: &mut App, cx| {
            app.software.insert = true;
            play(app, cx);
            // No disk on its way (an error, or a tune player): the next Play starts as usual.
            if !app.software.busy {
                app.software.insert = false;
            }
        }).assign(&mut insert_handle).into());
        app.software.play_button = play_handle;
        app.software.download_buttons.extend([play_handle, insert_handle]);
        buttons.push(button(tr("Save as…"), tr("Downloads the title's file in the browser, as it is published"), |app: &mut App, cx| save_title(app, cx)).into());
    }
    if !page_url.is_empty() {
        let text = if source.url.is_none() && source.kind == Kind::Index { tr("Author's page") } else { tr("Its page") };
        buttons.push(button(text, tr("Opens the title's page in the browser"), move |_app: &mut App, cx| cx.open_url(page_url.clone())).into());
    }
    // A row that wraps: the buttons stay whole in narrow windows and longer languages.
    details.push(SkiaWrap::new().spacing(10).fill_x().margin((0, 6, 0, 0)).children(buttons).into());
    details.push(tools::page_text("").font_size(13).text_color(Color::new(tools::ACCENT)).fill_x().accessibility_live(Aria::LIVE_POLITE).assign(&mut app.software.status).into());
    // CPC-Power: its disks, and the site's download check once one is picked.
    details.push(SkiaStack::new().spacing(8).fill_x().assign(&mut app.software.extra).into());
    details.push(tools::page_text(entry.description.clone()).font_size(14).line_height(1.3).text_color(Color::new(TEXT)).fill_x().assign(&mut app.software.description).into());
    if !entry.license.is_empty() {
        details.push(caption(&trf("License: {license}", &[("license", &entry.license)])).into());
    }
    details.push(caption(&trf("From: {source}", &[("source", &source_name)])).into());
    let (s0, e0) = app.software.item.unwrap_or((0, 0));
    let others = versions(app, s0, e0);
    if !others.is_empty() {
        details.push(tools::page_text(tr("Other versions")).font_size(15).text_color(Color::new(TEXT)).margin((0, 6, 0, 0)).accessibility_role(Aria::HEADING).into());
        for (s, e) in others {
            let source = &app.software.sources[s];
            let entry = &source.entries[e];
            let text = [source.name.clone(), meta(entry)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
            details.push(
                SkiaRow::new()
                    .spacing(8)
                    .fill_x()
                    .children((
                        button(tr("Open"), tr("Shows this version"), move |app: &mut App, cx| show_item(app, cx, s, e)).accessibility_label(trf("Open {name}", &[("name", &text)])),
                        tools::page_text(text).font_size(13).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).fill_x(),
                    ))
                    .into(),
            );
        }
    }
    app.software.shot_source = if entry.screenshot.is_empty() { String::new() } else { screenshot.clone() };
    Some(vec![
        SkiaWrap::new()
            .spacing(24)
            .fill_x()
            .children((
                if entry.screenshot.is_empty() {
                    Detached::from(SkiaLayer::new().width_request(480).height_request(if app.software.compact { 200 } else { 350 }).children(cover(28.0, entry.title.to_uppercase(), &mut Handle::default())))
                } else {
                    SkiaImage::new(screenshot).width_request(480).height_request(if app.software.compact { 200 } else { 350 }).aspect(TransformAspect::AspectFit).accessibility_label(trf("{title} screenshot", &[("title", &entry.title)])).assign(&mut app.software.shot).into()
                },
                SkiaStack::new().spacing(10).width_request(420).children(details),
            ))
            .into(),
    ])
}

/// The details page's title, as the sources hold it now.
fn shown_entry(app: &App) -> Option<(usize, usize, &Entry)> {
    let (s, e) = app.software.item?;
    Some((s, e, app.software.sources.get(s)?.entries.get(e)?))
}

/// Every frame on the details page: a remote title's details asked for, then shown as they come.
/// A title's page opened from a link on a fresh page: the catalogue loads, and the title's page
/// opens once its source has it; when every source has answered without it, it is gone.
fn waiting_tick(app: &mut App, cx: &mut Cx) {
    let Some((kind, id)) = app.software.linked.clone() else { return };
    load_sources(app, cx);
    if let Some(found) = find_title(app, kind, &id) {
        // Filled in where the page stands: no navigation (in the browser a step back is
        // answered later by its history, after a new page would already be on).
        app.software.linked = None;
        app.software.item = Some(found);
        let holder = app.software.item_holder;
        if let Some(rows) = item_rows(app) {
            cx.clear_children(holder);
            for row in rows {
                cx.add_child(holder, row);
            }
        }
        return;
    }
    let done = app.software.sources.iter().filter(|s| s.kind == kind).all(|s| s.state != State::Loading);
    if done {
        app.software.linked = None;
        if let Some(mut label) = cx.get_mut(app.software.description) {
            label.set_text(tr("This title is gone from its source."));
        }
    }
}

/// A link with `play=1`: Play, once the title's disk is known (CPC-Power titles have no Play of
/// their own: the visitor picks a disk there).
fn autoplay_tick(app: &mut App, cx: &mut Cx) {
    if !app.software.autoplay || app.software.busy {
        return;
    }
    let Some((_, _, entry)) = shown_entry(app) else { return };
    if matches!(entry.remote, Remote::CpcPower(_)) {
        app.software.autoplay = false;
        return;
    }
    if entry.download.is_empty() {
        return;
    }
    app.software.autoplay = false;
    app.software.insert = false;
    play(app, cx);
}

/// The address that starts the title the details page shows (File > Copy link to this title).
fn shown_link(app: &App) -> Option<String> {
    let (s, _, entry) = shown_entry(app)?;
    Some(play_link(app.software.sources[s].kind, &entry.id))
}

/// The address that opens title `id` of a `kind` source on the site and starts it:
/// `#/play?archive=<id>`, short enough to stay one clickable line. The id's other characters
/// are encoded twice: the hash's path is decoded once before its query is.
pub(crate) fn play_link(kind: Kind, id: &str) -> String {
    let mut link = format!("https://cpc.drawnui.net/#/play?{}=", kind_slug(kind));
    for b in id.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            link.push(b as char);
        } else {
            link.push_str(&format!("%25{b:02X}"));
        }
    }
    link
}

fn item_tick(app: &mut App, cx: &mut Cx) {
    let Some((s, e, entry)) = shown_entry(app) else { return };
    let remote = entry.remote.clone();
    if entry.details == Details::Wanted {
        let key = entry.id.clone();
        app.software.sources[s].entries[e].details = Details::Loading;
        match remote.clone() {
            Remote::Archive(id) => cx.fetch_bytes(&remote::archive_metadata_url(&id), move |cx, bytes| {
                cx.postpone_before_draw(move |app: &mut App, _cx| {
                    let Some(entry) = entry_mut(app, s, &key) else { return };
                    match remote::archive_details(&id, &bytes) {
                        Some((description, screenshot, disk)) => {
                            entry.description = description;
                            if let Some(shot) = screenshot {
                                entry.screenshot = shot;
                            }
                            entry.download = disk.unwrap_or_default();
                            entry.details = if entry.download.is_empty() { Details::Failed(tr("this item holds no disk image").into()) } else { Details::Ready };
                        }
                        None => entry.details = Details::Failed(tr("no answer from archive.org").into()),
                    }
                })
            }),
            Remote::CpcPower(num) => cx.fetch_bytes(&remote::via(&remote::cpc_power_detail_url(num)), move |cx, page| {
                // Its disks are on its dumps tab: asked for once the page is here.
                cx.fetch_bytes(&remote::via(&remote::cpc_power_dumps_url(num)), move |cx, dumps| {
                    cx.postpone_before_draw(move |app: &mut App, _cx| {
                        let Some(entry) = entry_mut(app, s, &key) else { return };
                        entry.description = remote::cpc_power_description(&remote::latin1(&page));
                        entry.dumps = remote::cpc_power_dumps(num, &remote::latin1(&dumps));
                        entry.details = if page.is_empty() { Details::Failed(tr("no answer from cpc-power.com").into()) } else { Details::Ready };
                    })
                });
            }),
            Remote::None => {}
        }
    }
    let Some((s, e, entry)) = shown_entry(app) else { return };
    let key = format!("{:?}{}{}{:?}{}{}{}", entry.details, entry.description.len(), entry.screenshot, entry.dumps, app.software.pictures.is_some() as u8, app.software.check_round, app.software.choices.len());
    if app.software.extra_shown.as_ref() == Some(&key) {
        show_downloads_busy(app, cx);
        return;
    }
    let (description, screenshot, details, dumps) = (entry.description.clone(), app.software.sources[s].resolve(&entry.screenshot), entry.details.clone(), entry.dumps.clone());
    app.software.extra_shown = Some(key);
    app.software.dump_buttons.clear();
    app.software.downloads_shown_busy = None;
    if let Some(mut label) = cx.get_mut(app.software.description) {
        label.set_text(match &details {
            Details::Loading | Details::Wanted => tr("Reading its details…").to_owned(),
            Details::Failed(why) if description.is_empty() => trf("Its details cannot be read: {why}.", &[("why", why)]),
            _ => description,
        });
    }
    let shot = app.software.shot;
    let shown = shown_picture(app, &screenshot);
    // A new picture (the full screenshot once the details came) replaces the shown one only once
    // it has loaded: the page never goes blank in between.
    if !shown.is_empty() && shown != app.software.shot_source {
        let first = app.software.shot_source.is_empty();
        app.software.shot_source = shown.clone();
        if first {
            if let Some(mut image) = cx.get_mut(shot) {
                image.set_source(shown);
            }
        } else {
            // The engine runs this between a frame's layout and its paint: a source set here
            // has no bitmap for that paint. Set before the next frame's layout, the loaded
            // picture is there for it.
            cx.preload_images_then([shown.clone()], move |_app: &mut App, cx| {
                cx.postpone_before_draw(move |app: &mut App, cx| {
                    if app.software.shot_source == shown
                        && let Some(mut image) = cx.get_mut(app.software.shot)
                    {
                        image.set_source(shown);
                    }
                });
            });
        }
    }
    if !app.software.choices.is_empty() {
        let extra = app.software.extra;
        cx.clear_children(extra);
        cx.add_child(extra, tools::page_text(tr("Disks")).font_size(15).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING));
        for (name, path) in app.software.choices.clone() {
            cx.add_child(
                extra,
                SkiaRow::new().spacing(8).fill_x().children((
                    button(tr("Play"), tr("Puts this disk in drive A and starts it"), {
                        let path = path.clone();
                        move |app: &mut App, cx| play_choice(app, cx, path.clone())
                    })
                    .accessibility_label(trf("Play {name}", &[("name", &name)])),
                    button(tr("Insert"), tr("Puts this disk in drive A, without starting it"), {
                        let path = path.clone();
                        move |app: &mut App, cx| {
                            app.software.insert = true;
                            play_choice(app, cx, path.clone());
                        }
                    })
                    .accessibility_label(trf("Insert {name}", &[("name", &name)])),
                    tools::page_text(dump_label(&name.to_lowercase())).font_size(13).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).fill_x(),
                )),
            );
        }
    }
    if let Remote::CpcPower(num) = remote {
        let extra = app.software.extra;
        cx.clear_children(extra);
        if details == Details::Ready && dumps.is_empty() {
            cx.add_child(extra, caption(tr("CPC-Power has no disk or tape image of this title.")));
        }
        // Disks first (they load in seconds), then tapes, each side its own line.
        for tapes in [false, true] {
            let group: Vec<Dump> = dumps.iter().filter(|d| d.is_tape() == tapes).cloned().collect();
            if group.is_empty() {
                continue;
            }
            let heading = if tapes { tr("Tapes") } else { tr("Disks") };
            cx.add_child(extra, tools::page_text(heading).font_size(15).text_color(Color::new(TEXT)).accessibility_role(Aria::HEADING));
            let hint = if tapes { tr("Downloads this tape through CPC-Power's check and starts it") } else { tr("Downloads this disk through CPC-Power's check and starts it") };
            for dump in group {
                let name = dump.name.clone();
                let (mut play_handle, mut insert_handle) = (Handle::default(), Handle::default());
                cx.add_child(
                    extra,
                    SkiaRow::new().spacing(8).fill_x().children((
                        button("Play", hint, {
                            let dump = dump.clone();
                            move |app: &mut App, cx| {
                                app.software.insert = false;
                                app.software.save = false;
                                start_check(app, cx, num, dump.clone());
                            }
                        })
                        .accessibility_label(trf("Play {name}", &[("name", &name)]))
                        .assign(&mut play_handle),
                        button(tr("Insert"), if tapes { tr("Downloads this tape through CPC-Power's check and puts it in the deck, without starting it") } else { tr("Downloads this disk through CPC-Power's check and puts it in drive A, without starting it") }, {
                            let dump = dump.clone();
                            move |app: &mut App, cx| {
                                app.software.insert = true;
                                app.software.save = false;
                                start_check(app, cx, num, dump.clone());
                            }
                        })
                        .accessibility_label(trf("Insert {name}", &[("name", &name)]))
                        .assign(&mut insert_handle),
                        button(tr("Save as…"), if tapes { tr("Downloads this tape through CPC-Power's check and saves it as a file") } else { tr("Downloads this disk through CPC-Power's check and saves it as a file") }, {
                            let dump = dump.clone();
                            move |app: &mut App, cx| {
                                app.software.save = true;
                                start_check(app, cx, num, dump.clone());
                            }
                        })
                        .accessibility_label(trf("Save {name} as a file", &[("name", &name)])),
                        tools::page_text(dump_label(&name)).font_size(13).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).fill_x(),
                    )),
                );
                app.software.dump_buttons.extend([play_handle, insert_handle]);
            }
        }
        if let Some((letters, order)) = app.software.pictures.clone() {
            cx.add_child(extra, check_panel(app, letters, order));
        }
        let _ = (s, e);
    }
}

fn dump_label(name: &str) -> String {
    name.trim_end_matches(".dsk").trim_end_matches(".cdt").to_owned()
}

/// The name a file from CPC-Power's check is saved under: the disk's, or .zip when it came zipped.
fn save_name(name: &str, bytes: &[u8]) -> String {
    if bytes.starts_with(b"PK") { format!("{}.zip", dump_label(name)) } else { name.to_owned() }
}

/// CPC-Power's download check for disk `dump` of title `num` (desktop: its two pictures shown).
fn start_check(app: &mut App, cx: &mut Cx, num: u32, dump: Dump) {
    let cached = dump_file(app, num, &dump);
    app.software.dump = Some(dump.clone());
    if let Some(image) = cached.as_ref().and_then(|p| std::fs::read(p).ok()) {
        if std::mem::take(&mut app.software.save) {
            crate::save_file(dump.name.clone(), image);
        } else if dump.is_tape() {
            start_tape(app, cx, image, cached.unwrap());
        } else {
            start(app, cx, image, cached.unwrap());
        }
        return;
    }
    app.software.pictures = None;
    app.software.letters.clear();
    let asking = if dump.is_tape() { tr("Asking CPC-Power for the tape…") } else { tr("Asking CPC-Power for the disk…") };
    status(app, cx, asking);
    // The helper's store first: a disk kept there needs no check.
    let id = format!("cpc-power-{num}-{}-{}", dump.slot, dump.rank);
    cx.fetch_bytes(&remote::stored_url(&id), move |cx, bytes| {
        cx.postpone_before_draw(move |app: &mut App, cx| {
            if !bytes.is_empty() && !bytes.trim_ascii_start().starts_with(b"<") {
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = tx.send(remote::Check::Disk(bytes));
                app.software.check = Some(rx);
            } else {
                app.software.check = Some(remote::check_start(cx, num, &dump));
            }
        });
    });
}

/// The check's answers: its pictures to show, the disk, or wrong letters (a new check then).
fn check_tick(app: &mut App, cx: &mut Cx) {
    let Some(answer) = app.software.check.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
    app.software.check = None;
    match answer {
        remote::Check::Pictures { cookie, letters, order } => {
            app.software.cookie = cookie;
            app.software.pictures = Some((letters, order));
            app.software.letters.clear();
            app.software.check_round += 1;
            app.software.check_sending = false;
            status(app, cx, tr("CPC-Power asks for its letters before the download."));
        }
        remote::Check::Disk(bytes) => {
            app.software.pictures = None;
            app.software.check_sending = false;
            let Some((_, _, entry)) = shown_entry(app) else { return };
            let num = match entry.remote {
                Remote::CpcPower(n) => n,
                _ => return,
            };
            let Some(dump) = app.software.dump.clone() else { return };
            if std::mem::take(&mut app.software.save) {
                crate::save_file(save_name(&dump.name, &bytes), bytes);
                status(app, cx, "");
                return;
            }
            if dump.is_tape() {
                match tape_from(&bytes) {
                    Ok(image) => {
                        let path = dump_file(app, num, &dump);
                        if let Some(path) = &path {
                            if let Some(folder) = path.parent() {
                                let _ = std::fs::create_dir_all(folder);
                            }
                            let _ = std::fs::write(path, &image);
                        }
                        let path = path.unwrap_or_else(|| PathBuf::from(&dump.name));
                        start_tape(app, cx, image, path);
                    }
                    Err(why) => status(app, cx, &trf("Downloaded, but {why}.", &[("why", tr(why))])),
                }
                return;
            }
            // CPC-Power gives one disk at a time.
            match disks_from(&bytes, None) {
                Ok(mut disks) => {
                    let image = disks.remove(0).1;
                    let path = dump_file(app, num, &dump);
                    if let Some(path) = &path {
                        if let Some(folder) = path.parent() {
                            let _ = std::fs::create_dir_all(folder);
                        }
                        let _ = std::fs::write(path, &image);
                    }
                    let path = path.unwrap_or_else(|| PathBuf::from(&dump.name));
                    start(app, cx, image, path);
                }
                Err(why) => status(app, cx, &trf("Downloaded, but {why}.", &[("why", tr(why))])),
            }
        }
        remote::Check::Wrong => {
            status(app, cx, tr("Those letters were not right: here is a new check."));
            if let (Some((_, _, entry)), Some(dump)) = (shown_entry(app), app.software.dump.clone())
                && let Remote::CpcPower(num) = entry.remote
            {
                app.software.check = Some(remote::check_start(cx, num, &dump));
            }
        }
        remote::Check::Failed(why) => {
            app.software.pictures = None;
            set_check_sending(app, cx, false);
            status(app, cx, &trf("CPC-Power's download did not work: {why}.", &[("why", &why)]));
        }
    }
}

/// CPC-Power's check: its letters, the order to type them in, the field and Send.
fn check_panel(app: &mut App, letters: Vec<u8>, order: Vec<u8>) -> Build<SkiaShape> {
    let mut check_send = Handle::default();
    let panel = SkiaShape::new()
        .corner_radius(8)
        .background_color(Color::new(CARD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .padding((14, 12))
        .fill_x()
        .accessibility_role(Aria::GROUP)
        .accessibility_label(tr("CPC-Power's download check"))
        .children(SkiaStack::new().spacing(8).fill_x().children((
            caption(tr("Type the letters of the first picture in the order the second one gives.")),
            picture(&letters, 200.0, 70.0),
            picture(&order, 200.0, 70.0),
            SkiaRow::new().spacing(8).children((
                field(app.software.letters.clone(), tr("The letters, in the order asked"), 120.0)
                    .on_text_changed(|_me, app: &mut App, _cx, text| app.software.letters = text.to_owned())
                    .on_text_submitted(|_me, app: &mut App, cx, _| send_check(app, cx))
                    .assign(&mut app.software.check_field),
                button(tr("Send"), tr("Sends the letters; the disk downloads when they are right"), send_check).assign(&mut check_send),
            )),
            tools::page_text(app.software.status_text.clone())
                .font_size(13)
                .text_color(Color::new(tools::ACCENT))
                .fill_x()
                .accessibility_live(Aria::LIVE_POLITE)
                .assign(&mut app.software.check_status),
        )));
    app.software.check_send = check_send;
    panel
}

fn send_check(app: &mut App, cx: &mut Cx) {
    let letters = app.software.letters.trim().to_owned();
    if letters.is_empty() || app.software.check_sending {
        return;
    }
    set_check_sending(app, cx, true);
    // The letters are sent: the field lets the keyboard go (a phone's keyboard closes).
    cx.focus(None::<ControlId>);
    let card = match (shown_entry(app), &app.software.dump) {
        (Some((s, _, entry)), Some(dump)) => match entry.remote {
            Remote::CpcPower(num) => card(app, s, entry, &format!("cpc-power-{num}-{}-{}", dump.slot, dump.rank)),
            _ => String::new(),
        },
        _ => String::new(),
    };
    app.software.check = Some(remote::check_answer(cx, app.software.cookie.clone(), letters, card));
    status(app, cx, tr("Checking the letters; the download starts a few seconds after…"));
}

/// Send while CPC-Power checks the letters: off, back on when it answers (right letters, a new
/// check after wrong ones, or a failure).
fn set_check_sending(app: &mut App, cx: &mut Cx, sending: bool) {
    app.software.check_sending = sending;
    // After the handler that called this: Send's own tap handler runs with Send out of the tree.
    let send = app.software.check_send;
    cx.postpone_before_draw(move |_app: &mut App, cx| {
        if let Some(mut send) = cx.get_mut(send) {
            send.set_responds_to_gestures(!sending);
            send.set_opacity(if sending { 0.5 } else { 1.0 });
        }
    });
}

/// The buttons that download, off while a download or a check runs.
fn show_downloads_busy(app: &mut App, cx: &mut Cx) {
    let busy = app.software.busy || app.software.check.is_some() || app.software.check_sending;
    if app.software.downloads_shown_busy == Some(busy) {
        return;
    }
    app.software.downloads_shown_busy = Some(busy);
    for button in app.software.download_buttons.iter().chain(app.software.dump_buttons.iter()) {
        if let Some(mut button) = cx.get_mut(*button) {
            button.set_responds_to_gestures(!busy);
            button.set_opacity(if busy { 0.5 } else { 1.0 });
        }
    }
}

/// A picture from its file bytes (PNG, GIF, JPEG).
pub struct Picture {
    image: Option<drawnui::skia::Image>,
}

fn picture(bytes: &[u8], width: f32, height: f32) -> Build<Picture> {
    let image = drawnui::skia::Image::from_encoded(drawnui::skia::Data::new_copy(bytes));
    Build::new(Picture { image }).width_request(width).height_request(height)
}

impl Control for Picture {
    fn paint(&self, cx: &mut PaintCx) {
        let Some(image) = &self.image else { return };
        let r = cx.rect;
        let k = (r.width() / image.width() as f32).min(r.height() / image.height() as f32);
        let (w, h) = (image.width() as f32 * k, image.height() as f32 * k);
        let dst = Rect::from_xywh(r.left, r.top + (r.height() - h) / 2.0, w, h);
        cx.canvas.draw_image_rect(image, None, dst, &drawnui::skia::Paint::default());
    }

    fn accessibility_role(&self) -> Option<&'static str> {
        Some(Aria::IMG)
    }
}

fn status(app: &mut App, cx: &mut Cx, text: &str) {
    app.software.status_text = text.to_owned();
    for handle in [app.software.status, app.software.check_status] {
        if let Some(mut label) = cx.get_mut(handle) {
            label.set_text(text.to_owned());
        }
    }
}

/// Play: the disk from the cache, or downloaded from its author; then into drive A and started,
/// or only put in when `insert` is set (Insert).
/// Titles kept on DrawnCPC's own site, as their name compares (`same_name`) and year, and the
/// file's name there: a few favourites whose files may be gone from the sites that had them.
const KEPT: &[(&str, u32, &str)] = &[("202122", 1999, "20-21-22.zip")];
const KEPT_SITE: &str = "https://cpc.drawnui.net/kept/";

fn kept_copy(entry: &Entry) -> Option<String> {
    let name = same_name(&entry.title);
    KEPT.iter().find(|(n, y, _)| *n == name && entry.year == Some(*y)).map(|(_, _, file)| format!("{KEPT_SITE}{file}"))
}

/// Where Play looks for a title's file, in order: our kept copy, the title's own address (and its
/// mirrors), its other versions in the catalog, then the Internet Archive's latest copy of its
/// address. A gone file or a page instead of the file moves on to the next.
fn play_addresses(app: &App, s: usize, e: usize, entry: &Entry) -> Vec<String> {
    let own = app.software.sources[s].resolve(&entry.download);
    let mut list: Vec<String> = kept_copy(entry).into_iter().collect();
    list.push(remote::stored_url(&entry.id));
    if !own.is_empty() {
        list.extend(remote::download_addresses(&own));
    }
    for (si, ei) in versions(app, s, e) {
        let other = &app.software.sources[si].entries[ei];
        let url = app.software.sources[si].resolve(&other.download);
        if !url.is_empty() && !list.contains(&url) {
            list.extend(remote::download_addresses(&url));
        }
    }
    if own.starts_with("http") {
        list.push(format!("https://web.archive.org/web/3000id_/{own}"));
    }
    list
}

/// What the helper keeps with a title's file in its store (`id`: the file's name there).
fn card(app: &App, s: usize, entry: &Entry, id: &str) -> String {
    let source = &app.software.sources[s];
    serde_json::json!({
        "id": id,
        "title": entry.title,
        "year": entry.year,
        "author": entry.author,
        "kind": entry.kind,
        "description": entry.description.chars().take(1500).collect::<String>(),
        "screenshot": source.resolve(&entry.screenshot),
        "page": entry.page,
        "from": source.name,
    })
    .to_string()
}

fn play(app: &mut App, cx: &mut Cx) {
    let Some((s, e)) = app.software.item else { return };
    let Some(entry) = app.software.sources.get(s).and_then(|x| x.entries.get(e)).cloned() else { return };
    if app.software.busy {
        return;
    }
    if entry.download.is_empty() && kept_copy(&entry).is_none() {
        status(app, cx, tr("Its disk is not known yet: wait for the details, or open its page."));
        return;
    }
    let cached = app.software.cache.as_ref().map(|c| c.join(format!("{}.dsk", safe_name(&entry.id))));
    if let Some(image) = cached.as_ref().and_then(|p| std::fs::read(p).ok()) {
        start(app, cx, image, cached.unwrap());
        return;
    }
    let tunes_zip = app.software.cache.as_ref().map(|c| c.join(format!("{}.tunes.zip", safe_name(&entry.id))));
    if let Some(tunes) = tunes_zip.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|z| crate::music::tunes_in(&z)) {
        crate::music::open(app, cx, &entry.title, tunes);
        return;
    }
    let kept = disks_folder(app, &entry).map(|f| kept_choices(&f)).unwrap_or_default();
    if kept.len() > 1 {
        offer_disks(app, cx, kept);
        return;
    }
    let addresses = play_addresses(app, s, e, &entry);
    app.software.busy = true;
    status(app, cx, tr("Downloading…"));
    // The tests serve the download through the engine's fetch.
    #[cfg(any(target_os = "emscripten", test))]
    fetch_download(cx, addresses, card(app, s, &entry, &entry.id), entry, cached);
    #[cfg(not(any(target_os = "emscripten", test)))]
    {
        app.software.download = Some((remote::download_start(addresses), entry, cached));
    }
}

/// The download from the first address that answers (the browser: a large ZIP is cut down to its
/// CPC files by the helper).
#[cfg(any(target_os = "emscripten", test))]
fn fetch_download(cx: &mut Cx, mut addresses: Vec<String>, card: String, entry: Entry, cached: Option<PathBuf>) {
    let url = addresses.remove(0);
    cx.fetch_bytes(&remote::with_card(&remote::via_file(&url), &card), move |cx, bytes| {
        // A web page in place of the file (a site's "gone" page answered as 200) is no file.
        if (bytes.is_empty() || bytes.trim_ascii_start().starts_with(b"<")) && !addresses.is_empty() {
            fetch_download(cx, addresses, card, entry, cached);
            return;
        }
        cx.postpone_before_draw(move |app: &mut App, cx| downloaded(app, cx, &entry, cached, bytes));
    });
}

fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

const NO_CPC_FILE: &str = "the ZIP file holds no CPC file";

/// The disks in `bytes`, with their names: a DSK, or the DSKs of a ZIP (the one `file` names).
pub fn disks_from(bytes: &[u8], file: Option<&str>) -> Result<Vec<(String, Vec<u8>)>, &'static str> {
    let readable = |image: Vec<u8>| match drawncpc_core::system::bus::fdc::dsk_file::Disk::load(image.clone(), PathBuf::new()) {
        Ok(disk) if !disk.tracks.is_empty() => Ok(image),
        _ => Err(n_("it is not a disk image DrawnCPC can read")),
    };
    if bytes.starts_with(b"Rar!") || bytes.starts_with(b"7z\xbc\xaf") {
        return Err(n_("it is a RAR or 7-Zip archive, which DrawnCPC cannot unpack yet"));
    }
    if !bytes.starts_with(b"PK") {
        return Ok(vec![(String::new(), readable(bytes.to_vec())?)]);
    }
    let names = zip::names(bytes).ok_or(n_("the ZIP file cannot be read"))?;
    let mut disks: Vec<String> = match file {
        Some(f) => vec![names.iter().find(|n| *n == f).cloned().ok_or(n_("the ZIP file does not hold the disk the source names"))?],
        None => names.iter().filter(|n| n.to_lowercase().ends_with(".dsk")).cloned().collect(),
    };
    if disks.is_empty() && file.is_none() {
        // ZIPs in the ZIP (a program in its versions): the disks inside them.
        let inner: Vec<(String, Vec<u8>)> = names
            .iter()
            .filter(|n| n.to_lowercase().ends_with(".zip"))
            .filter_map(|n| disks_from(&zip::read(bytes, n)?, None).ok())
            .flatten()
            .collect();
        if !inner.is_empty() {
            return Ok(inner);
        }
    }
    if disks.is_empty() {
        // Loose CPC files: onto a data disk, as their author had them. CPC files carry an AMSDOS
        // header; with none, they are files for a PC (.YM tunes for STSound and the like).
        let files: Vec<(String, Vec<u8>)> = names
            .iter()
            .filter(|n| !n.ends_with('/') && !n.to_lowercase().ends_with(".diz"))
            .map(|n| Some((n.rsplit('/').next().unwrap_or(n).to_owned(), zip::read(bytes, n)?)))
            .collect::<Option<_>>()
            .ok_or(n_("a file in the ZIP cannot be unpacked"))?;
        if files.is_empty() {
            return Err(NO_CPC_FILE);
        }
        if !files.iter().any(|(_, bytes)| amsdos_header(bytes)) {
            return Err(n_("its files are not CPC files but files for a PC program (such as .YM tunes for STSound)"));
        }
        // More than a disk holds (178 KB): made for a hard disk or an M4 card.
        let image = crate::disk_start::data_disk(&files).ok_or(n_("this release needs a hard disk or an M4 card (and often a RAM expansion), which DrawnCPC does not support for now"))?;
        return Ok(vec![("files.dsk".into(), image)]);
    }
    disks.sort();
    disks
        .into_iter()
        .map(|name| {
            let image = zip::read(bytes, &name).ok_or(n_("the disk in the ZIP file cannot be unpacked (an old packing method)"))?;
            Ok((name, readable(image)?))
        })
        .collect()
}

/// `bytes` start with an AMSDOS header: its checksum (the sum of its first 67 bytes) matches.
fn amsdos_header(bytes: &[u8]) -> bool {
    bytes.len() >= 128 && bytes[..67].iter().map(|b| *b as u16).fold(0u16, u16::wrapping_add) == u16::from_le_bytes([bytes[67], bytes[68]])
}

/// Where the disks of a title whose ZIP holds several are kept: a folder of its own.
fn disks_folder(app: &App, entry: &Entry) -> Option<PathBuf> {
    app.software.cache.as_ref().map(|c| c.join(safe_name(&entry.id)))
}

/// The title's disks to pick from, as kept: none when it has one disk or none is kept.
fn kept_choices(folder: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut list: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dsk")))
        .map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p))
        .collect();
    list.sort();
    list
}

fn downloaded(app: &mut App, cx: &mut Cx, entry: &Entry, cached: Option<PathBuf>, bytes: Vec<u8>) {
    app.software.busy = false;
    if bytes.is_empty() {
        let why = if cfg!(target_os = "emscripten") {
            tr("None of the sites that had it sent the file. Open its page, download it there, then File > Insert disk or tape.")
        } else {
            tr("No answer from the site that has it. Check the connection, or open its page.")
        };
        status(app, cx, why);
        return;
    }
    // Tunes for ST-Sound (.YM), no disk: the tune player.
    if let Some(tunes) = crate::music::tunes_in(&bytes) {
        if let Some(path) = app.software.cache.as_ref().map(|c| c.join(format!("{}.tunes.zip", safe_name(&entry.id)))) {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(path, &bytes);
        }
        status(app, cx, "");
        crate::music::open(app, cx, &entry.title, tunes);
        return;
    }
    match disks_from(&bytes, entry.file.as_deref()) {
        Ok(disks) if disks.len() > 1 => {
            // Kept in a folder of the title's own; the choice is the user's.
            let folder = disks_folder(app, entry);
            let mut choices = Vec::new();
            for (name, image) in disks {
                let path = match &folder {
                    Some(folder) => {
                        let _ = std::fs::create_dir_all(folder);
                        let path = folder.join(&name);
                        let _ = std::fs::write(&path, &image);
                        path
                    }
                    None => PathBuf::from(&name),
                };
                app.software.picked.insert(path.clone(), image);
                choices.push((name, path));
            }
            offer_disks(app, cx, choices);
        }
        Ok(mut disks) => {
            let image = disks.remove(0).1;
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
        Err(NO_CPC_FILE) => status(app, cx, tr("Nothing to start: this title's download holds no disk or tape. Save as… gets the file.")),
        Err(why) => status(app, cx, &trf("Downloaded, but {why}.", &[("why", tr(why))])),
    }
}

/// Save as… of a title: its file from where it is published, downloaded by the browser as usual.
fn save_title(app: &mut App, cx: &mut Cx) {
    let Some((s, _, entry)) = shown_entry(app) else { return };
    if entry.download.is_empty() {
        status(app, cx, tr("Its file is not known yet: wait for the details, or open its page."));
        return;
    }
    let url = app.software.sources[s].resolve(&entry.download);
    if let Some(first) = remote::download_addresses(&url).into_iter().next() {
        cx.open_url(first);
    }
}

/// The title's disks, each with a Play, under the buttons.
fn offer_disks(app: &mut App, cx: &mut Cx, choices: Vec<(String, PathBuf)>) {
    status(app, cx, &trf("It holds {count} disks: pick the one to start.", &[("count", &choices.len().to_string())]));
    app.software.choices = choices;
    app.software.extra_shown = None;
}

/// Disk `path` of the choices into drive A, and started.
fn play_choice(app: &mut App, cx: &mut Cx, path: PathBuf) {
    let image = app.software.picked.get(&path).cloned().or_else(|| std::fs::read(&path).ok());
    match image {
        Some(image) => start(app, cx, image, path),
        None => status(app, cx, tr("That disk is gone from the disk folder: press Play again.")),
    }
}

/// The disk into drive A and started; the CPC shows again.
/// A tape image from a download: the file itself, or the first .cdt / .tzx in a ZIP.
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
pub fn tape_from(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    let image = if bytes.starts_with(b"PK") {
        let names = zip::names(bytes).ok_or(n_("the ZIP file cannot be read"))?;
        let name = names
            .iter()
            .find(|n| {
                let n = n.to_lowercase();
                n.ends_with(".cdt") || n.ends_with(".tzx")
            })
            .ok_or(n_("the ZIP file holds no tape image"))?;
        zip::read(bytes, name).ok_or(n_("the ZIP file cannot be read"))?
    } else {
        bytes.to_vec()
    };
    if !image.starts_with(b"ZXTape!") {
        return Err(n_("it is not a tape image DrawnCPC can read"));
    }
    Ok(image)
}

/// The name File > Recent shows: the CPC-Power side or disk picked, else the title.
fn recent_name(app: &App) -> Option<String> {
    let (_, _, entry) = shown_entry(app)?;
    match (&entry.remote, &app.software.dump) {
        (Remote::CpcPower(_), Some(dump)) => Some(dump_label(&dump.name)),
        _ => Some(entry.title.clone()),
    }
}

#[cfg_attr(target_os = "emscripten", allow(dead_code))]
fn start_tape(app: &mut App, cx: &mut Cx, image: Vec<u8>, path: PathBuf) {
    app.next_name = recent_name(app);
    app.next_link = shown_link(app);
    if std::mem::take(&mut app.software.insert) {
        crate::insert_in_deck(app, cx, Disk { image, path });
        cx.pop_to_root(app.shell);
        cx.show_toast(app.shell, tr("The tape is in the deck: type |TAPE then RUN\", or press Play."), 6000.0);
        return;
    }
    crate::put_in_deck(app, cx, Disk { image, path });
    cx.pop_to_root(app.shell);
}

fn start(app: &mut App, cx: &mut Cx, image: Vec<u8>, path: PathBuf) {
    // A music title with no program of its own starts the program that plays it (Start disk).
    app.next_disk_music = shown_entry(app).is_some_and(|(_, _, e)| e.kind.to_lowercase().contains("music"));
    app.next_name = recent_name(app);
    app.next_link = shown_link(app);
    if std::mem::take(&mut app.software.insert) {
        crate::insert_in_drive(app, cx, Disk { image, path });
        cx.pop_to_root(app.shell);
        cx.show_toast(app.shell, tr("The disk is in drive A: type CAT to see it, or press Play."), 6000.0);
        return;
    }
    crate::put_in_drive(app, cx, Disk { image, path });
    cx.pop_to_root(app.shell);
}

fn state_text(source: &Source) -> String {
    match &source.state {
        State::Loading => tr("loading…").into(),
        State::Ready => trf("{titles} titles", &[("titles", &source.entries.len().to_string())]),
        State::Failed(why) => trf("cannot be read: {why}", &[("why", why)]),
    }
}

fn source_row(app: &App, i: usize) -> Build<SkiaShape> {
    let source = &app.software.sources[i];
    let title = match source.kind {
        Kind::Archive => trf("{name} (built in: archive.org, its CPC software library)", &[("name", &source.name)]),
        Kind::CpcPower => trf("{name} (built in: cpc-power.com, its database of 20,000 programs)", &[("name", &source.name)]),
        Kind::Pouet => trf("{name} (built in: pouet.net, the demoscene's prods for the CPC: demos, intros, diskmags, music disks)", &[("name", &source.name)]),
        Kind::Genesis => trf("{name} (built in: genesis8bit.fr: free and ex-commercial games, demos, disk zines, music, utilities)", &[("name", &source.name)]),
        _ => source.name.clone(),
    };
    let mut text: Vec<Detached> = vec![
        tools::page_text(title).font_size(14).text_color(Color::new(TEXT)).into(),
        caption(&state_text(source)).into(),
    ];
    if let Some(url) = &source.url {
        text.push(tools::page_text(url.clone()).font_family(tools::MONO).font_size(12).text_color(Color::new(MUTED)).into());
    }
    let mut row: Vec<Detached> = vec![SkiaStack::new().spacing(4).vertical_options(LayoutOptions::Center).children(text).into()];
    if source.url.is_some() {
        row.push(
            button(tr("Remove"), tr("Removes this source"), move |app: &mut App, _cx| {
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
    app.software.page = Some(Page::Sources);
    app.software.list_shown = None;
    page(vec![
        caption(tr("A source is a DrawnCPC index file on the web: its name and a list of titles, each with its screenshot, text and disk address.")).fill_x().into(),
        SkiaStack::new().spacing(8).fill_x().accessibility_role(Aria::LIST).accessibility_label(tr("Sources")).assign(&mut app.software.list).into(),
        SkiaRow::new()
            .spacing(8)
            .children((
                caption(tr("Add")),
                field(app.software.new_source.clone(), tr("Address of a source's index file"), 420.0)
                    .placeholder_text("https://example.org/cpc/index.json")
                    .on_text_changed(|_me, app: &mut App, _cx, text| app.software.new_source = text.to_owned()),
                button(tr("Add"), tr("Adds the source and loads its list"), add_source),
            ))
            .into(),
        tools::page_text("").font_size(13).text_color(Color::new(tools::ACCENT)).fill_x().is_visible(false).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.tools.note).into(),
    ])
}

fn add_source(app: &mut App, cx: &mut Cx) {
    let url = app.software.new_source.trim().to_owned();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        set_note(app, cx, "Type the full address of the index file, starting with https://.");
        return;
    }
    if app.software.sources.iter().any(|s| s.url.as_deref() == Some(url.as_str())) {
        set_note(app, cx, tr("That source is in the list already."));
        return;
    }
    app.software.sources.push(Source { kind: Kind::Index, url: Some(url.clone()), name: url, entries: Vec::new(), state: State::Loading });
    app.software.save();
    load_sources(app, cx);
    set_note(app, cx, tr("Added. Its titles show in the list once it has loaded."));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tape_comes_as_a_file_or_in_a_zip() {
        let tape = b"ZXTape!\x1a\x01\x14\x12\x07\x00\x02\x00".to_vec();
        assert_eq!(super::tape_from(&tape).unwrap(), tape);
        let zip = crate::zip::stored(&[("readme.txt", b"hi"), ("Side A.CDT", &tape)]);
        assert_eq!(super::tape_from(&zip).unwrap(), tape);
        assert!(super::tape_from(b"EXTENDED CPC DSK File").is_err());
    }

    use super::*;
    use crate::tests::{click, host, run_ms, shot};
    use drawnui::App as _;

    /// DrawnUI numbers the asset loads from 2^20 on, in the order they are asked for: the
    /// Internet Archive's list is the first when the screen opens, Genesis8bit's first page the
    /// second; what a test asks for after comes from `FIRST_LOAD + 4` on.
    const FIRST_LOAD: u32 = 1 << 20;
    const GENESIS_LOAD: u32 = FIRST_LOAD + 1;

    /// How many titles the recycled grid is laid out for.
    fn items(h: &drawnui::testing::Headless<App>) -> usize {
        h.ui.tree.find::<SkiaLayout>(h.ui.state.software.grid).map_or(0, |l| l.items_count())
    }

    fn open_software(h: &mut drawnui::testing::Headless<App>) {
        click(h, h.ui.state.menu.titles[0]);
        click(h, h.ui.state.menu.items[0]);
        run_ms(h, 500.0);
    }

    /// The Internet Archive's answer for these (identifier, title) pairs, all on one page.
    fn archive_page(docs: &[(&str, &str)]) -> Vec<u8> {
        let docs: Vec<String> = docs.iter().map(|(id, title)| format!(r#"{{"identifier":"{id}","title":"{title}"}}"#)).collect();
        format!(r#"{{"response":{{"numFound":{},"docs":[{}]}}}}"#, docs.len(), docs.join(",")).into_bytes()
    }

    const THREE: [(&str, &str); 3] = [
        ("Boulder_Dash_III_1986_Prism_Leisure", "Boulder Dash III (1986)(Prism Leisure)"),
        ("Ramdos_1988_KDS", "Ramdos (1988)(KDS Electronics)"),
        ("Gryzor_1987_Ocean", "Gryzor (1987)(Ocean)"),
    ];

    #[test]
    fn the_title_page_opens_with_the_cards_picture_and_keeps_it_until_a_new_one_loaded() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 200.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        h.frame();
        let (s, e) = h.ui.state.software.item.unwrap();
        let card_picture = h.ui.state.software.sources[s].resolve(&h.ui.state.software.sources[s].entries[e].screenshot);
        assert!(h.ui.state.software.bound.borrow().values().any(|v| *v == card_picture), "its card did not show this picture");
        let shown = |h: &drawnui::testing::Headless<App>| h.ui.tree.find::<SkiaImage>(h.ui.state.software.shot).map(|i| i.p.source.clone()).unwrap_or_default();
        assert!(!shown(&h).is_empty(), "the title's page opened with no picture");
        assert_eq!(shown(&h), remote::via(&card_picture), "the page shows another picture than its card");
        // The details bring a bigger screenshot: the card's picture stays until it has loaded.
        h.ui.state.software.sources[s].entries[e].screenshot = "https://example.org/big.png".into();
        h.ui.state.software.sources[s].entries[e].description = "x".into();
        run_ms(&mut h, 200.0);
        assert_eq!(shown(&h), remote::via(&card_picture), "the page dropped its picture before the new one loaded");
    }

    /// The CPC stands still behind the Software screens and runs again on the home screen.
    #[test]
    fn the_cpc_waits_behind_the_software_screen() {
        let clock = |h: &mut drawnui::testing::Headless<App>| format!("{:?}", h.ui.state.driver.debug_view().master_clock);
        let mut h = host(1100, 820);
        open_software(&mut h);
        assert_eq!(h.ui.state.software.page, Some(Page::List));
        let at = clock(&mut h);
        run_ms(&mut h, 300.0);
        assert_eq!(clock(&mut h), at, "the CPC ran behind the Software screen");
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 600.0);
        assert!(h.ui.state.tools.route.is_empty(), "Escape did not go back to the CPC");
        assert_ne!(clock(&mut h), at, "the CPC did not run again on the home screen");
    }

    /// A PNG of one color.
    fn png(color: drawnui::skia::Color) -> Vec<u8> {
        let mut surface = drawnui::skia::surfaces::raster_n32_premul((64, 48)).unwrap();
        surface.canvas().clear(color);
        surface.image_snapshot().encode(None, drawnui::skia::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec()
    }

    /// The title's page shows a picture in every frame from the one it opens in: the card's,
    /// then the bigger one the details bring. Pictures arrive a frame after they are asked for.
    #[test]
    fn the_title_pages_picture_never_goes_blank() {
        use drawnui::skia::Color as C;
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        let bytes = |source: &str| Some(png(if source.contains("big.png") { C::GREEN } else { C::RED }));
        for _ in 0..20 {
            h.frame_after(20.0);
            h.deliver_images(bytes);
        }
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        let r = h.rect(card);
        let t = h.time_ms();
        h.ui.pointer(drawnui::PointerKind::Down, r.center_x(), r.center_y(), t);
        h.ui.pointer(drawnui::PointerKind::Up, r.center_x(), r.center_y(), t + 50.0);
        let mut log = Vec::new();
        let mut step = |h: &mut drawnui::testing::Headless<App>, log: &mut Vec<String>| {
            h.frame_after(20.0);
            let shot = h.rect(h.ui.state.software.shot);
            if !shot.is_empty() {
                let c = h.pixel(shot.center_x() as i32, shot.center_y() as i32);
                log.push(if c == C::RED { "red".into() } else if c == C::GREEN { "green".into() } else { format!("{c:?}") });
            }
            let asked: Vec<String> = h.deliver_images(bytes).iter().map(|q| format!("{} {}x{}", q.source, q.width, q.height)).collect();
            if !asked.is_empty() {
                log.push(format!("asked {asked:?}"));
            }
        };
        for _ in 0..40 {
            step(&mut h, &mut log);
        }
        let (s, e) = h.ui.state.software.item.unwrap();
        h.ui.state.software.sources[s].entries[e].screenshot = "https://example.org/big.png".into();
        h.ui.state.software.sources[s].entries[e].description = "x".into();
        for _ in 0..40 {
            step(&mut h, &mut log);
        }
        let colors: Vec<&String> = log.iter().filter(|l| !l.starts_with("asked")).collect();
        assert!(!colors.is_empty() && colors.iter().all(|c| *c == "red" || *c == "green"), "the picture went blank: {log:#?}");
        assert_eq!(colors.last().unwrap().as_str(), "green", "the bigger picture never showed: {log:#?}");
    }

    #[test]
    fn send_is_off_while_the_letters_are_checked() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 200.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 500.0);
        // A CPC-Power title, its details read; CPC-Power's check shows its pictures.
        let (s, e) = h.ui.state.software.item.unwrap();
        let entry = &mut h.ui.state.software.sources[s].entries[e];
        entry.remote = Remote::CpcPower(1);
        entry.details = Details::Ready;
        let png = std::fs::read("assets/app-icon.png").unwrap();
        h.ui.state.software.pictures = Some((png.clone(), png));
        h.ui.state.software.check_round += 1;
        run_ms(&mut h, 200.0);
        let send = h.ui.state.software.check_send;
        let takes = |h: &drawnui::testing::Headless<App>| h.ui.tree.find::<SkiaButton>(send).map(|b| b.p.responds_to_gestures);
        assert_eq!(takes(&h), Some(true), "no Send on the check");
        let field = h.ui.state.software.check_field;
        click(&mut h, field);
        run_ms(&mut h, 50.0);
        assert_eq!(h.ui.focused(), Some(field.into()), "the field took no keyboard");
        h.ui.state.software.letters = "abc".into();
        click(&mut h, send);
        run_ms(&mut h, 100.0);
        assert!(h.ui.state.software.check.is_some(), "Send sent nothing");
        assert_ne!(h.ui.focused(), Some(field.into()), "the field keeps the keyboard after Send");
        assert_eq!(takes(&h), Some(false), "Send stays on while the letters are checked");
    }

    #[test]
    fn a_letter_shows_its_titles_and_taps_off() {
        let mut h = drawnui::testing::Headless::new(crate::ui(None, None, None), 1100, 820, 1.0);
        h.ui.set_history_enabled(true);
        drawnui::App::location(&mut h.ui, "#/software", None);
        h.frame();
        h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
        h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
        run_ms(&mut h, 500.0);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 300.0);
        // All, 0, then A to Z: G is the ninth.
        assert_eq!(h.ui.state.software.letter_buttons[0].0, None, "All comes first");
        let (all, g) = (h.ui.state.software.letter_buttons[0].1, h.ui.state.software.letter_buttons[8].1);
        click(&mut h, g);
        run_ms(&mut h, 200.0);
        assert_eq!(h.ui.state.software.letter, Some('G'));
        assert_eq!(h.ui.state.software.groups.len(), 1, "Gryzor only");
        click(&mut h, g);
        run_ms(&mut h, 200.0);
        assert_eq!(h.ui.state.software.letter, None, "the chosen letter taps off");
        assert_eq!(h.ui.state.software.groups.len(), 3);
        assert_eq!(h.ui.tree.base(all).unwrap().p.accessibility_is_pressed, Some(true), "All is not shown as chosen");
        crate::tests::shot(&mut h, "software_letters");
        click(&mut h, g);
        run_ms(&mut h, 200.0);
        click(&mut h, all);
        run_ms(&mut h, 200.0);
        assert_eq!(h.ui.state.software.letter, None, "All did not show every title");
        assert_eq!(h.ui.state.software.groups.len(), 3);
    }

    #[test]
    fn a_link_to_the_catalogue_loads_it() {
        let mut h = drawnui::testing::Headless::new(crate::ui(None, None, None), 1100, 820, 1.0);
        h.ui.set_history_enabled(true);
        drawnui::App::location(&mut h.ui, "#/software", None);
        h.frame();
        h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
        h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
        run_ms(&mut h, 500.0);
        assert_eq!(h.ui.state.software.page, Some(Page::List));
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 300.0);
        assert_eq!(items(&h), 3, "the catalogue opened from a link stays empty");
    }

    #[test]
    fn a_link_to_a_title_opens_it_once_the_catalogue_has_loaded() {
        // A fresh page opened at a title's link: the catalogue is not there yet.
        let mut h = drawnui::testing::Headless::new(crate::ui(None, None, None), 1100, 820, 1.0);
        h.ui.set_history_enabled(true);
        drawnui::App::location(&mut h.ui, "#/software/software-item%3Ffrom%3Darchive%26id%3DGryzor_1987_Ocean", None);
        h.frame();
        h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
        h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
        run_ms(&mut h, 500.0);
        assert_eq!(h.ui.state.software.page, Some(Page::Item), "the link did not open the title's page");
        assert!(h.ui.state.software.linked.is_some() && h.ui.state.software.item.is_none(), "it should wait for the catalogue");
        // The Internet Archive's list arrives: the title's page shows it.
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 800.0);
        let (s, e) = h.ui.state.software.item.expect("the title did not open once its list came");
        assert_eq!(h.ui.state.software.sources[s].entries[e].id, "Gryzor_1987_Ocean");
        assert!(h.ui.state.software.linked.is_none());
        assert_eq!(h.ui.state.software.page, Some(Page::Item));
        // Its rows came in where the page stood: its Play button is there.
        assert!(!h.rect(h.ui.state.software.play_button).is_empty(), "the title's page did not fill in");
    }

    #[test]
    fn a_play_link_starts_the_title_and_file_copies_that_link() {
        let link = play_link(Kind::Archive, "Gryzor_1987_Ocean");
        assert_eq!(link, "https://cpc.drawnui.net/#/play?archive=Gryzor_1987_Ocean");
        // Other characters of an id come back as they were.
        let odd = play_link(Kind::Archive, "a&b=c/d e");
        // The shell decodes the hash's path once, then the query.
        let path = &odd["https://cpc.drawnui.net/#/".len()..];
        let mut once = Vec::new();
        let mut i = 0;
        while i < path.len() {
            if path.as_bytes()[i] == b'%' {
                once.push(u8::from_str_radix(&path[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                once.push(path.as_bytes()[i]);
                i += 1;
            }
        }
        let route = String::from_utf8(once).unwrap();
        assert_eq!(split_route(&route).1, vec![("archive".to_owned(), "a&b=c/d e".to_owned())]);
        // The title's disk is in the cache: no download to serve.
        let cache = std::env::temp_dir().join(format!("drawncpc-playlink-{}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        let mut image = b"MV - CPCEMU Disk-File             ".to_vec();
        image.resize(0x30, 0);
        image.extend([1, 1, 0x00, 0x03]);
        image.resize(0x100, 0);
        image.extend(b"Track-Info\r\n");
        image.resize(0x100 + 0x14, 0);
        image.extend([2, 1, 0x4e, 0xe5]);
        image.extend([0, 0, 0xc1, 2, 0, 0, 0, 0]);
        image.resize(0x400, 0xe5);
        std::fs::write(cache.join("Gryzor_1987_Ocean.dsk"), &image).unwrap();
        let mut h = drawnui::testing::Headless::new(crate::ui(None, None, None), 1100, 820, 1.0);
        h.ui.set_history_enabled(true);
        h.ui.state.software.cache = Some(cache.clone());
        drawnui::App::location(&mut h.ui, &link["https://cpc.drawnui.net/".len()..], None);
        h.frame();
        h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
        h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
        run_ms(&mut h, 500.0);
        assert!(h.ui.state.software.autoplay, "the link's play=1 was not read");
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 300.0);
        h.ui.asset(FIRST_LOAD + 4, br#"{"metadata":{},"files":[{"name":"gryzor.dsk"}]}"#.to_vec());
        run_ms(&mut h, 500.0);
        let _ = std::fs::remove_dir_all(&cache);
        assert!(h.ui.state.disk.is_some(), "the link did not start the title");
        assert!(h.ui.state.software.page.is_none(), "the CPC shows again");
        assert!(!h.ui.state.software.autoplay);
        // File > Copy link to this title gives the same address.
        crate::tests::menu_line(&mut h, crate::menu::FILE_MENU, "Copy link to this title");
        assert_eq!(h.take_clipboard().as_deref(), Some(link.as_str()));
        // File > Recent keeps it with the disk.
        let path = h.ui.state.disk.as_ref().unwrap().path.clone();
        assert_eq!(h.ui.state.recent_media.link(&path).as_deref(), Some(link.as_str()));
    }

    /// A list that comes again (page by page, or a fresher one) keeps the details already read
    /// and the shown title: its page no longer flips back to "Reading its details…".
    #[test]
    fn a_new_list_keeps_read_details_and_the_shown_title() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 200.0);
        let app = &mut h.ui.state;
        let s = source_index(app, Kind::Archive).unwrap();
        let e = app.software.sources[s].entries.iter().position(|x| x.id == "Gryzor_1987_Ocean").unwrap();
        app.software.item = Some((s, e));
        let entry = &mut app.software.sources[s].entries[e];
        entry.description = "Run and gun".into();
        entry.download = "gryzor.dsk".into();
        entry.details = Details::Ready;
        // The new list has one more title before it.
        let mut fresh = remote::archive_list(&archive_page(&[("Abu_Simbel", "Abu Simbel (1985)(Gremlin)")])).unwrap().1;
        fresh.extend(remote::archive_list(&archive_page(&THREE)).unwrap().1);
        replace_entries(app, s, fresh);
        let (_, _, shown) = shown_entry(app).expect("the shown title was lost");
        assert_eq!(shown.id, "Gryzor_1987_Ocean");
        assert_eq!(shown.details, Details::Ready);
        assert_eq!(shown.download, "gryzor.dsk");
        assert_eq!(shown.description, "Run and gun");
    }

    #[test]
    fn another_filter_starts_the_list_at_its_top() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        let ids: Vec<(String, String)> = (0..60).map(|i| (format!("Game_{i}"), format!("Game {i} (1986)(Ocean)"))).collect();
        let docs: Vec<(&str, &str)> = ids.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        h.ui.asset(FIRST_LOAD, archive_page(&docs));
        run_ms(&mut h, 200.0);
        let scroll = h.ui.state.software.list_scroll;
        let offset = |h: &drawnui::testing::Headless<App>| h.ui.tree.find::<SkiaScroll>(scroll).unwrap().viewport_offset_y();
        for _ in 0..20 {
            h.wheel(550.0, 600.0, -10.0);
            run_ms(&mut h, 30.0);
        }
        run_ms(&mut h, 1500.0);
        assert!(offset(&h) < -100.0, "the list did not scroll: {}", offset(&h));
        h.ui.state.software.query = "game 1".into();
        run_ms(&mut h, 100.0);
        assert_eq!(offset(&h), 0.0, "a new search starts at the top");
    }

    /// A list and pictures that arrive while the list's screen slides in wait for its end (one
    /// going on the screen mid-slide stopped it for a moment); pictures loaded before show with
    /// the screen.
    #[test]
    fn pictures_wait_for_the_slide_and_loaded_ones_come_with_it() {
        use drawnui::skia::Color as C;
        let mut h = host(1100, 820);
        let ids: Vec<(String, String)> = (0..12).map(|i| (format!("Game_{i}"), format!("Game {i} (1986)(Ocean)"))).collect();
        let docs: Vec<(&str, &str)> = ids.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let shown = |h: &drawnui::testing::Headless<App>| -> usize {
            let bound: Vec<ControlId> = h.ui.state.software.bound.borrow().keys().copied().collect();
            bound.into_iter().filter(|k| h.ui.tree.find::<SkiaImage>(*k).is_some_and(|i| !i.p.source.is_empty())).count()
        };
        let t0 = h.ui.state.menu.titles[0];
        click(&mut h, t0);
        let i0 = h.ui.state.menu.items[0];
        click(&mut h, i0);
        h.ui.asset(FIRST_LOAD, archive_page(&docs));
        let mut during = 0;
        while h.ui.state.software.sliding {
            h.frame_after(16.7);
            h.deliver_images(|_| Some(png(C::RED)));
            if h.ui.state.software.sliding {
                during = during.max(shown(&h));
            }
            assert!(h.time_ms() < 60_000.0, "the slide never ended");
        }
        assert_eq!(during, 0, "a picture went on the screen mid-slide");
        for _ in 0..10 {
            h.frame_after(16.7);
            h.deliver_images(|_| Some(png(C::RED)));
        }
        assert!(shown(&h) > 0, "no picture after the slide");
        // Back to the CPC and in again: the loaded pictures come with the screen.
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 800.0);
        let t0 = h.ui.state.menu.titles[0];
        click(&mut h, t0);
        let i0 = h.ui.state.menu.items[0];
        click(&mut h, i0);
        assert!(h.ui.state.software.sliding, "the slide is already over: the test checks nothing");
        assert!(shown(&h) > 0, "loaded pictures waited for the slide");
    }

    #[test]
    fn opening_the_software_screen_again_keeps_it_as_it_is() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        let ids: Vec<(String, String)> = (0..60).map(|i| (format!("Game_{i}"), format!("Game {i} (1986)(Ocean)"))).collect();
        let docs: Vec<(&str, &str)> = ids.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        h.ui.asset(FIRST_LOAD, archive_page(&docs));
        run_ms(&mut h, 200.0);
        for _ in 0..20 {
            h.wheel(550.0, 600.0, -10.0);
            run_ms(&mut h, 30.0);
        }
        run_ms(&mut h, 1500.0);
        let scroll = h.ui.state.software.list_scroll;
        let offset = |h: &drawnui::testing::Headless<App>| h.ui.tree.find::<SkiaScroll>(scroll).map(|s| s.viewport_offset_y());
        let before = offset(&h);
        assert!(before.is_some_and(|o| o < -100.0), "the list did not scroll: {before:?}");
        open_software(&mut h);
        assert_eq!(ControlId::from(h.ui.state.software.list_scroll), ControlId::from(scroll), "the screen was pushed again");
        assert_eq!(offset(&h), before, "the list moved");
    }

    #[test]
    fn there_is_no_built_in_list_only_the_internet_sources() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        assert_eq!(h.ui.state.software.page, Some(Page::List));
        assert_eq!(items(&h), 0, "nothing until a source answers");
        assert!(h.ui.state.software.sources.iter().all(|s| s.kind != Kind::Index), "no list of the app's own");
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 200.0);
        assert_eq!(items(&h), 3);
        // A card's heart: in the favorites and out again, without leaving the list.
        // (The grid binds its cards again after a change: the first card's heart is looked up each time.)
        let heart = |h: &drawnui::testing::Headless<App>| *h.ui.state.software.hearts.borrow().iter().find(|(_, i)| **i == 0).unwrap().0;
        let first = heart(&h);
        click(&mut h, first);
        run_ms(&mut h, 100.0);
        assert_eq!((h.ui.state.software.page, h.ui.state.software.favorites.len()), (Some(Page::List), 1), "the heart opened the title or kept nothing");
        shot(&mut h, "software_list");
        run_ms(&mut h, 600.0);
        let first = heart(&h);
        click(&mut h, first);
        run_ms(&mut h, 100.0);
        assert!(h.ui.state.software.favorites.is_empty(), "the heart did not take it out");
        h.ui.state.software.query = "boulder".into();
        run_ms(&mut h, 100.0);
        assert_eq!(items(&h), 1, "the search finds Boulder Dash III only");
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 500.0);
        assert_eq!(h.ui.state.software.page, Some(Page::Item));
        let (s, e) = h.ui.state.software.item.unwrap();
        assert_eq!(h.ui.state.software.sources[s].entries[e].title, "Boulder Dash III");
        shot(&mut h, "software_item");
        // Add to favorites: kept, and the button says so.
        let favorite = h.ui.state.software.favorite_heart.0;
        click(&mut h, favorite);
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.software.favorites.len(), 1, "the title did not go in the favorites");
        assert_eq!(h.ui.tree.find::<SkiaSvg>(h.ui.state.software.favorite_heart.1).unwrap().p.svg_string, HEART, "the heart shows it");
        // While a download runs, Play and Insert take no taps; after it, they do again.
        let takes = |h: &drawnui::testing::Headless<App>| h.ui.state.software.download_buttons.iter().map(|b| h.ui.tree.find::<SkiaButton>(*b).is_some_and(|b| b.p.responds_to_gestures)).collect::<Vec<_>>();
        assert_eq!(takes(&h), [true, true]);
        h.ui.state.software.busy = true;
        run_ms(&mut h, 60.0);
        assert_eq!(takes(&h), [false, false], "Play and Insert stay on during a download");
        h.ui.state.software.busy = false;
        run_ms(&mut h, 60.0);
        assert_eq!(takes(&h), [true, true], "Play and Insert stay off after the download");
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert_eq!(h.ui.state.software.page, Some(Page::List), "Escape goes back one screen");
    }

    #[test]
    fn the_internet_archive_reads_a_title_when_opened() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE[..2]));
        run_ms(&mut h, 100.0);
        let archive = h.ui.state.software.filters.iter().find(|(f, _)| *f == Some(0)).map(|(_, b)| *b).unwrap();
        click(&mut h, archive);
        run_ms(&mut h, 100.0);
        assert_eq!(items(&h), 2, "the Internet Archive's");
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 300.0);
        let (s, e) = h.ui.state.software.item.unwrap();
        assert_eq!(h.ui.state.software.sources[s].entries[e].title, "Boulder Dash III");
        assert_eq!(h.ui.state.software.sources[s].entries[e].details, Details::Loading, "its details asked for");
        let meta = br#"{"metadata":{"description":"<p>Rockford digs for diamonds.</p>"},"files":[{"name":"Boulder_Dash_III_1986_Prism_Leisure.dsk"},{"name":"Boulder_Dash_III_1986_Prism_Leisure_screenshot.png"}]}"#;
        h.ui.asset(FIRST_LOAD + 4, meta.to_vec());
        run_ms(&mut h, 100.0);
        let entry = &h.ui.state.software.sources[s].entries[e];
        assert_eq!(entry.details, Details::Ready);
        assert_eq!(entry.download, "https://archive.org/download/Boulder_Dash_III_1986_Prism_Leisure/Boulder_Dash_III_1986_Prism_Leisure.dsk");
        let description = h.ui.state.software.description;
        assert_eq!(h.ui.tree.find::<SkiaLabel>(description).unwrap().p.text, "Rockford digs for diamonds.");
    }

    #[test]
    fn fetched_lists_are_kept_and_shown_at_once_next_time() {
        let data = std::env::temp_dir().join(format!("drawncpc-lists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        // First time: the list comes from the network, and is kept.
        let mut h = host(1100, 820);
        h.ui.state.software = Software::load(Some(data.clone()));
        open_software(&mut h);
        assert_eq!(items(&h), 0);
        h.ui.asset(FIRST_LOAD, archive_page(&THREE));
        run_ms(&mut h, 100.0);
        assert_eq!(items(&h), 3);
        assert!(data.join("lists").join(ARCHIVE_LIST).is_file(), "the list is kept");
        // Next time: the kept list shows before the network answers; the new one replaces it.
        let mut h = host(1100, 820);
        h.ui.state.software = Software::load(Some(data.clone()));
        open_software(&mut h);
        assert_eq!(items(&h), 3, "the kept list, at once");
        let (s, e) = (0, 0);
        assert_eq!(h.ui.state.software.sources[s].entries[e].remote, Remote::Archive("Boulder_Dash_III_1986_Prism_Leisure".into()));
        assert_eq!(h.ui.state.software.sources[s].entries[e].year, Some(1986));
        h.ui.asset(FIRST_LOAD, archive_page(&THREE[..2]));
        run_ms(&mut h, 100.0);
        assert_eq!(items(&h), 2, "the new list takes its place");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn favorites_show_once_and_are_kept() {
        let data = std::env::temp_dir().join(format!("drawncpc-favorites-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&[("a", "Alpha (1986)(X)"), ("v0", "3D Voicechess (1985)(Rainbird)"), ("v1", "3D Voicechess (1985)(Rainbird)[a]")]));
        run_ms(&mut h, 200.0);
        // Both versions in the favorites: one card, under Favorites and under All alike.
        let sw = &mut h.ui.state.software;
        let source = &sw.sources[0];
        let keys: Vec<String> = source.entries.iter().filter(|e| e.title.contains("Voicechess")).map(|e| favorite_key(source, e)).collect();
        sw.favorites.extend(keys.iter().cloned());
        sw.filter = Some(FAVORITES);
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.software.groups.len(), 1, "favorites: one card for the title");
        assert_eq!(items(&h), 1);
        h.ui.state.software.filter = None;
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.software.groups.len(), 2, "All shows each title once");
        // Kept in the data folder: the next run has them.
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("favorites.txt"), keys.join("\n")).unwrap();
        assert_eq!(Software::load(None).with_favorites(Some(&data)).favorites.len(), 2);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_list_groups_versions_and_loads_more_near_its_end() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        // 130 titles, "3D Voicechess" three times (versions of one game).
        let mut docs: Vec<(String, String)> = (0..127).map(|i| (format!("g{i:03}"), format!("Game {i:03} (1986)(Someone)"))).collect();
        for (i, flags) in ["", "[a]", "[cr X]"].iter().enumerate() {
            docs.push((format!("v{i}"), format!("3D Voicechess (1985)(Rainbird){flags}")));
        }
        let docs: Vec<(&str, &str)> = docs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        h.ui.asset(FIRST_LOAD, archive_page(&docs));
        run_ms(&mut h, 200.0);
        let grid = h.ui.state.software.grid;
        // 127 + 1 group: 128 titles; a page of 60 first.
        assert_eq!(h.ui.state.software.groups.len(), 128);
        assert_eq!(items(&h), 60);
        let made = CARDS_MADE.with(|c| c.get());
        assert!(made < 60, "cards for the rows on screen only, not one per title: {made}");
        let chess = h.ui.state.software.groups.iter().find(|g| g.len() > 1).unwrap();
        assert_eq!(chess.len(), 3, "the three versions are one card");
        // Scrolled to its end: the next pages join.
        let _ = grid;
        for _ in 0..40 {
            h.wheel(550.0, 500.0, -10.0);
            run_ms(&mut h, 50.0);
        }
        assert!(items(&h) > 60, "more titles near the end: {}", items(&h));
        // Scrolled far down, the search is still at the top, where it was.
        let search = h.ui.state.software.search;
        let at = h.rect(search);
        assert!(at.top < 200.0 && !at.is_empty(), "the search bar stays at the top: {at:?}");
        let after = CARDS_MADE.with(|c| c.get());
        assert!(after < items(&h), "the cards are recycled: {after} made for {} titles", items(&h));
        // One source alone shows every version.
        h.ui.state.software.filter = Some(0);
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.software.groups.len(), 130);
        shot(&mut h, "software_more");
    }

    /// DRAWNCPC_SOFTWARE_ZIP=<a ZIP holding one DSK, e.g. Traxtor's as its author serves it>: Play
    /// downloads the title's disk, unpacks it, puts it in drive A and the game starts.
    #[test]
    fn play_unpacks_the_download_and_starts_the_game() {
        let Ok(path) = std::env::var("DRAWNCPC_SOFTWARE_ZIP") else { return };
        let mut h = host(1100, 820);
        open_software(&mut h);
        h.ui.asset(FIRST_LOAD, archive_page(&[("traxtor", "The Return of Traxtor (2016)(usebox)")]));
        run_ms(&mut h, 100.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 300.0);
        h.ui.asset(FIRST_LOAD + 4, br#"{"metadata":{},"files":[{"name":"traxtor2-cpc.zip"}]}"#.to_vec());
        run_ms(&mut h, 100.0);
        h.ui.state.software.cache = None;
        let play = h.ui.state.software.play_button;
        click(&mut h, play);
        assert!(h.ui.state.software.busy, "Play did not ask for the download");
        h.ui.asset(FIRST_LOAD + 5, std::fs::read(path).unwrap());
        run_ms(&mut h, 15000.0);
        assert!(!h.ui.state.software.busy);
        assert_eq!(h.ui.state.disk.as_ref().map(|d| d.path.to_string_lossy().into_owned()), Some("traxtor.dsk".into()));
        assert!(h.ui.state.software.page.is_none(), "the CPC shows again");
        shot(&mut h, "software_played");
    }

    /// A disk image with spaces after "Track-Info" (as the Internet Archive's Ikari Warriors has)
    /// reads. DRAWNCPC_DSK=<a real image> checks that one too.
    #[test]
    fn a_disk_with_spaces_in_its_track_headers_reads() {
        let mut image = b"MV - CPCEMU Disk-File             ".to_vec();
        image.resize(0x30, 0);
        image.extend([1, 1, 0x00, 0x03]); // 1 track, 1 side, 0x300 bytes a track
        image.resize(0x100, 0);
        image.extend(b"Track-Info   ");
        image.resize(0x100 + 0x14, 0);
        image.extend([2, 1, 0x4e, 0xe5]); // 512-byte sectors, 1 sector
        image.extend([0, 0, 0xc1, 2, 0, 0, 0, 0]); // C H R N, status
        image.resize(0x400, 0xe5);
        assert!(disks_from(&image, None).is_ok());
        if let Ok(path) = std::env::var("DRAWNCPC_DSK") {
            assert!(disks_from(&std::fs::read(path).unwrap(), None).is_ok());
        }
    }

    #[test]
    fn genesis8bit_lists_its_files_and_a_zip_of_two_disks_offers_both() {
        let mut h = host(1100, 820);
        h.ui.state.software.cache = None;
        open_software(&mut h);
        let page = r#"<table><tr><th>Name</th></tr><tr><td><a href="/frontend/gamecal/16301.zip">16301.zip</a></td><td><p lang="en">The Radical Collection volume 1, ex-commercial games by Rob Buckley, 2 .DSK</p></td></tr><tr><td><a href="/frontend/gamecal/files.zip">files.zip</a></td><td><p lang="en">Loose Files, a BASIC game by Someone</p></td></tr></table>"#;
        h.ui.asset(GENESIS_LOAD, page.as_bytes().to_vec());
        run_ms(&mut h, 100.0);
        let genesis = h.ui.state.software.sources.iter().position(|s| s.kind == Kind::Genesis).unwrap();
        assert_eq!(h.ui.state.software.sources[genesis].entries.len(), 2);
        // The next page is asked for, one at a time.
        assert!(h.ui.state.software.sources[genesis].state == State::Loading);
        let filter = h.ui.state.software.filters.iter().find(|(f, _)| *f == Some(genesis)).map(|(_, b)| *b).unwrap();
        click(&mut h, filter);
        run_ms(&mut h, 300.0);
        shot(&mut h, "software_genesis");
        h.ui.state.software.query = "radical".into();
        run_ms(&mut h, 100.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 300.0);
        let play = h.ui.state.software.play_button;
        click(&mut h, play);
        assert!(h.ui.state.software.busy, "Play did not ask for the ZIP");
        // The second page of the list is the next load; the ZIP the one after.
        h.ui.asset(GENESIS_LOAD + 4, include_bytes!("../tests/fixtures/two-disks.zip").to_vec());
        run_ms(&mut h, 300.0);
        let names: Vec<&str> = h.ui.state.software.choices.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["DISKA.DSK", "DISKB.DSK"], "both disks offered, in order");
        let extra = h.ui.state.software.extra;
        let rows = h.ui.tree.children(extra).to_vec();
        assert_eq!(rows.len(), 3, "a heading and a row per disk");
        shot(&mut h, "software_disks");
        let second = h.ui.tree.children(rows[2])[0];
        click(&mut h, second);
        run_ms(&mut h, 300.0);
        assert_eq!(h.ui.state.disk.as_ref().map(|d| d.path.to_string_lossy().into_owned()), Some("DISKB.DSK".into()));
        assert!(h.ui.state.software.page.is_none(), "the CPC shows again");
    }

    #[test]
    fn the_disks_of_zips_inside_a_zip_are_offered() {
        let outer = zip::stored(&[("INNER.ZIP", include_bytes!("../tests/fixtures/two-disks.zip"))]);
        let names: Vec<String> = disks_from(&outer, None).unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["DISKA.DSK", "DISKB.DSK"]);
    }

    #[test]
    fn a_title_of_ym_tunes_opens_the_tune_player() {
        let mut h = host(1100, 820);
        h.ui.state.software.cache = None;
        open_software(&mut h);
        let page = r#"<table><tr><td><a href="/frontend/music/cpctune.zip">cpctune.zip</a></td><td><p lang="en">26 Amstrad CPC musics (.YM) to listen to with STSound</p></td></tr></table>"#;
        h.ui.asset(GENESIS_LOAD, page.as_bytes().to_vec());
        run_ms(&mut h, 100.0);
        h.ui.state.software.query = "musics".into();
        run_ms(&mut h, 100.0);
        let card = h.ui.tree.children(h.ui.state.software.grid)[0];
        click(&mut h, card);
        run_ms(&mut h, 300.0);
        let play = h.ui.state.software.play_button;
        click(&mut h, play);
        let tune = include_bytes!("../tests/fixtures/ancool1.ym");
        let names: Vec<String> = (0..28).map(|i| format!("Z{i:02}.YM")).collect();
        let mut files: Vec<(&str, &[u8])> = vec![("B_SIDE.YM", tune), ("A_SIDE.YM", tune), ("FILE_ID.DIZ", b"x")];
        files.extend(names.iter().map(|n| (n.as_str(), &tune[..])));
        h.ui.asset(GENESIS_LOAD + 4, zip::stored(&files));
        run_ms(&mut h, 500.0);
        assert_eq!(h.ui.state.tools.route, "music");
        let (name, current, playing, count) = crate::music::now(&h.ui.state);
        assert_eq!((name.as_str(), current, playing, count), ("A SIDE", Some(0), true, 30), "sorted by name; the file's name when the tune has none");
        shot(&mut h, "music_player");
        let second = crate::music::row(&h.ui.state, 1);
        click(&mut h, second);
        assert_eq!(crate::music::now(&h.ui.state).1, Some(1));
        // The tunes scroll under the controls, which stay at the top.
        let play = crate::music::play_icon(&h.ui.state);
        let top = h.rect(play).top;
        for _ in 0..30 {
            h.wheel(550.0, 600.0, -10.0);
            run_ms(&mut h, 30.0);
        }
        assert!((h.rect(play).top - top).abs() < 1.0, "the controls scrolled away: {} then {}", top, h.rect(play).top);
        shot(&mut h, "music_scrolled");
        // Leaving the screen stops the tune.
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert!(!crate::music::now(&h.ui.state).2);
        // Back on the title's page: the download is over, its status line says nothing more.
        let status = h.ui.state.software.status;
        assert_eq!(h.ui.tree.find::<SkiaLabel>(status).map(|l| l.p.text.clone()).unwrap_or_default(), "", "the status still says the tunes are downloading");
        assert!(crate::music::tunes_in(&zip::stored(&[("GAME.DSK", b"x"), ("T.YM", tune)])).is_none(), "a disk image is started, not played");
    }

    #[test]
    fn pouet_lists_the_cpc_prods_of_our_short_list() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        let pouet = h.ui.state.software.sources.iter().position(|s| s.kind == Kind::Pouet).unwrap();
        h.ui.asset(FIRST_LOAD + 2, br#"{"dump_date":"20261209","prods":[{"id":"555","name":"What A Cool Week-End!","type":"demo","platforms":{"78":{"name":"Amstrad CPC"}},"groups":[{"name":"benediction"}]}]}"#.to_vec());
        for _ in 0..50 {
            run_ms(&mut h, 20.0);
            if !h.ui.state.software.sources[pouet].entries.is_empty() {
                break;
            }
        }
        let source = &h.ui.state.software.sources[pouet];
        assert_eq!(source.entries.len(), 1);
        assert_eq!(source.entries[0].title, "What A Cool Week-End!");
        assert!(source.state == State::Ready);
        assert_eq!(h.ui.state.software.pouet_date, "20261209");
    }

    #[test]
    fn pouet_lists_the_cpc_prods_of_its_newest_dump() {
        let mut h = host(1100, 820);
        open_software(&mut h);
        let pouet = h.ui.state.software.sources.iter().position(|s| s.kind == Kind::Pouet).unwrap();
        // Our helper's short list does not answer: pouet.net's own dump is read.
        h.ui.asset(FIRST_LOAD + 2, b"pouet.net did not answer".to_vec());
        run_ms(&mut h, 100.0);
        h.ui.asset(FIRST_LOAD + 4, br#"{"dumps":{"20261118":{"prods":{"url":"https://data.pouet.net/d.json.gz"}}}}"#.to_vec());
        run_ms(&mut h, 100.0);
        let json = br#"{"prods":[{"id":"555","name":"What A Cool Week-End!","type":"demo","platforms":{"78":{"name":"Amstrad CPC"}},"groups":[{"name":"benediction"}]},{"id":"10","name":"C64 thing","type":"intro","platforms":{"1":{"name":"Commodore 64"}}}]}"#;
        let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        gz.extend(miniz_oxide::deflate::compress_to_vec(json, 6));
        gz.extend([0u8; 8]);
        h.ui.asset(FIRST_LOAD + 5, gz);
        for _ in 0..50 {
            run_ms(&mut h, 20.0);
            if !h.ui.state.software.sources[pouet].entries.is_empty() {
                break;
            }
        }
        let source = &h.ui.state.software.sources[pouet];
        assert_eq!(source.entries.len(), 1, "the CPC's prod, read off the frame's thread");
        assert_eq!(source.entries[0].title, "What A Cool Week-End!");
        assert!(source.state == State::Ready);
        assert_eq!(h.ui.state.software.pouet_date, "20261118");
    }

    #[test]
    fn a_zip_of_loose_files_becomes_a_disk() {
        let zip = include_bytes!("../tests/fixtures/loose-files.zip");
        let disks = disks_from(zip, None).unwrap();
        assert_eq!(disks.len(), 1, "its files go on one disk");
        // Files without an AMSDOS header are a PC's (.YM tunes): no disk is made of them.
        assert!(disks_from(include_bytes!("../tests/fixtures/pc-tunes.zip"), None).is_err_and(|why| why.contains("not CPC files")));
        assert_eq!(crate::disk_start::start_line(&disks[0].1).as_deref(), Some("run\"GAME.BAS"));
        assert_eq!(disks_from(include_bytes!("../tests/fixtures/two-disks.zip"), None).map(|d| d.len()), Ok(2));
        // GENESIS_ZIPS=<folder of ZIPs from genesis8bit.fr>: what each gives.
        if let Ok(dir) = std::env::var("GENESIS_ZIPS") {
            for file in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "zip")) {
                let disks = disks_from(&std::fs::read(file.path()).unwrap(), None);
                // GENESIS_DISKS=<folder>: the disks written there, to start them.
                if let (Ok(out), Ok(disks)) = (std::env::var("GENESIS_DISKS"), &disks) {
                    for (name, image) in disks {
                        std::fs::write(format!("{out}/{}-{name}", file.path().file_stem().unwrap().to_string_lossy()), image).unwrap();
                    }
                }
                let got = disks.map(|d| d.into_iter().map(|(n, i)| (n, i.len())).collect::<Vec<_>>());
                eprintln!("ZIP {:?}: {got:?}", file.file_name());
            }
        }
    }

    #[test]
    fn a_zip_gives_its_disk_and_relative_paths_follow_the_index() {
        let zip = include_bytes!("../tests/fixtures/sample.zip");
        assert!(disks_from(zip, Some("missing.dsk")).is_err());
        // The fixture's DSK is a header only: unpacked, then refused as unreadable.
        assert!(matches!(disks_from(zip, None), Err("it is not a disk image DrawnCPC can read")));
        let source = Source { kind: Kind::Index, url: Some("https://example.org/cpc/index.json".into()), name: String::new(), entries: Vec::new(), state: State::Ready };
        assert_eq!(source.resolve("shots/a.png"), "https://example.org/cpc/shots/a.png");
        assert_eq!(source.resolve("https://x.org/b.png"), "https://x.org/b.png");
    }
}
