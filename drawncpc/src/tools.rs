//! The Tools menu, a monitor as on a Multiface: Freeze stops the CPC where it is, the hex editor
//! shows the memory and changes it in place, Disassemble shows the Z80 code, Listing the BASIC
//! program in memory, a protected one too. Each tool is a screen of the app's shell, under the top bar: it
//! stays while the window is in the background, and the menus keep working over it.

use crate::i18n::{n_, tr, trf};
use drawnui::Detached;
use drawnui::prelude::*;

use crate::App;
use crate::basic::{self, Keywords};
use crate::hexedit::HexGrid;
use crate::memmap::{self, MapPanel};
use drawncpc_core::debug::memory_map;
use crate::menu::BUTTON_HOVER;

/// The tool screens and their nav bar.
pub const PAGE: u32 = 0xFF20242F;
pub const NAV: u32 = 0xFF1A1D27;
const EDGE: u32 = 0xFF3B4256;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
pub(crate) const ACCENT: u32 = 0xFF6EA8FE;
pub(crate) const SELECTED: u32 = 0xFF1E3A66;
const HOVER_ROW: u32 = 0xFF2B3042;
pub(crate) const BUTTON: u32 = 0xFF2B3042;
const FIELD: u32 = 0xFF1A1D27;
const BADGE: u32 = 0xE61E3A66;
pub const MONO: &str = "Mono";

/// Lines of code a screen shows.
const CODE_LINES: usize = 20;

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    /// The debugger: registers, stepping, breakpoints.
    Cpu,
    Memory,
    /// Which RAM the program uses.
    Map,
    Code,
    Listing,
    Crtc,
    GateArray,
    Fdc,
}

/// Each tool's screen: its route and title.
const ROUTES: [(View, &str, &str); 8] = [
    (View::Cpu, "debugger", n_("Debugger")),
    (View::Memory, "hex", n_("Hex editor")),
    (View::Map, "memory-map", n_("Memory map")),
    (View::Code, "code", n_("Disassembly")),
    (View::Listing, "listing", n_("BASIC listing")),
    (View::Crtc, "crtc", n_("CRTC")),
    (View::GateArray, "gate-array", n_("Gate Array")),
    (View::Fdc, "fdc", n_("Disk controller")),
];

/// The Debug tools' shell routes.
pub(crate) fn route_names() -> impl Iterator<Item = &'static str> {
    ROUTES.iter().map(|(_, route, _)| *route)
}

/// What the hex editor shows: RAM (which it edits), memory as the CPU reads it (ROMs over RAM),
/// the 6128's extra 64 KB, or one ROM.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Source {
    #[default]
    Ram,
    Cpu,
    Extended,
    LowerRom,
    UpperRom(u8),
}

fn source_name(source: Source) -> String {
    match source {
        Source::Ram => "RAM".into(),
        Source::Cpu => tr("As the CPU reads it").into(),
        Source::Extended => tr("Extra 64K").into(),
        Source::LowerRom => tr("Lower ROM").into(),
        Source::UpperRom(0) => tr("BASIC ROM").into(),
        Source::UpperRom(7) => tr("AMSDOS ROM").into(),
        Source::UpperRom(n) => trf("ROM {n}", &[("n", &n.to_string())]),
    }
}

#[derive(Default)]
pub struct Tools {
    pub frozen: bool,
    /// The tool screen showing; `None` while the CPC or a Software screen shows.
    pub view: Option<View>,
    /// The shell's route now: "" while the CPC shows.
    pub route: String,
    /// Where an open tool docks beside the CPC's screen (desktop) or above it (phones).
    dock_side: Handle<SkiaLayout>,
    dock_top: Handle<SkiaLayout>,
    /// The window is too narrow for a tool beside the CPC's screen: it docks above it.
    pub(crate) dock_above: bool,
    /// Where the open tool was put, to move it when the window crosses that width.
    docked_above: bool,
    /// The tools opened before the one showing, for Escape (Back) inside the panel.
    history: Vec<View>,
    /// The panel's scrollbar: lit while it scrolls or the mouse is on it, button-coloured at rest.
    bar: Handle<SkiaScrollBar>,
    bar_hovered: bool,
    dock_top_height: f32,
    /// Frames the bar stays lit after the last scroll.
    bar_lit_frames: u32,
    bar_lit: bool,
    /// The open tool moves to the other dock: no Back step for it.
    moving: bool,
    address_field: Handle<SkiaEditor>,
    pub(crate) freeze_button: Handle<SkiaButton>,
    /// The Freeze button's state shown: set from the frame, as the button's own tap cannot reach
    /// it (a control is out of the tree while its handler runs).
    freeze_shown: Option<bool>,
    /// Where the memory or code view starts.
    address: u16,
    body: Handle<SkiaLabel>,
    /// The body's text now, to set it only when it changes.
    shown: String,
    pub(crate) grid: Handle<HexGrid>,
    pub source: Source,
    pub(crate) sources: Vec<(Source, Handle<SkiaButton>)>,
    paging: Handle<SkiaLabel>,
    paging_shown: String,
    /// The disassembly's lines: their labels, and the address and text each shows.
    code_rows: Vec<Handle<SkiaLabel>>,
    code_lines: Vec<(u16, String)>,
    badge_label: Handle<SkiaLabel>,
    /// Where the hex editor's view started last frame: it scrolled when that changes.
    grid_start: u16,
    pub(crate) note: Handle<SkiaLabel>,
    pub badge: Handle<SkiaShape>,
    keywords: Option<Keywords>,
    /// The memory map's panels (main 64 KB, the 6128's extra 64 KB), its lines and its buttons.
    map_panels: Vec<Handle<MapPanel>>,
    map_summary: Handle<SkiaLabel>,
    map_info: Handle<SkiaLabel>,
    map_record: Handle<SkiaButton>,
    map_shown: (String, String, Option<bool>),
}

impl Tools {
    /// The window was built again: every part is shown anew.
    pub fn forget_shown(&mut self) {
        self.freeze_shown = None;
    }
}

/// A hex number as people type it on a CPC or a PC: &C000, #C000, $C000, 0xC000 or C000.
pub(crate) fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text
        .strip_prefix('&')
        .or_else(|| text.strip_prefix('#'))
        .or_else(|| text.strip_prefix('$'))
        .or_else(|| text.strip_prefix("0x"))
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u32::from_str_radix(digits, 16).ok()
}

/// Columns: a label folds runs of spaces into one, no-break spaces keep them.
pub(crate) const GAP: char = '\u{A0}';

/// An instruction as CPC assemblers write it: upper case, hex as &, the operands in a column.
fn assembler(instruction: &str) -> String {
    let text = instruction.replace("0x", "&").to_uppercase();
    match text.split_once(' ') {
        Some((mnemonic, operands)) => format!("{mnemonic:<5}{GAP}{operands}").replace(' ', &GAP.to_string()),
        None => text,
    }
}

pub(crate) fn program_counter(app: &mut App) -> u16 {
    app.driver.debug_view().cpu.register_pc
}

/// The disassembly's lines: ● a breakpoint, ▶ where the CPC stands while frozen.
fn code_lines(app: &mut App) -> Vec<(u16, String)> {
    let pc = app.tools.frozen.then(|| program_counter(app));
    let breakpoints = crate::debugger::pc_breakpoints(app);
    let mut code = app.driver.disassemble(app.tools.address, CODE_LINES);
    // The core puts the instruction run last before the ones asked for.
    let extra = code.len().saturating_sub(CODE_LINES);
    code.drain(..extra);
    code.iter()
        .map(|i| {
            let stop = if breakpoints.contains(&i.address) { '●' } else { GAP };
            let mark = if Some(i.address) == pc { '▶' } else { GAP };
            (i.address, format!("{stop}{mark}{GAP}{:04X}{GAP}{GAP}{}", i.address, assembler(&i.instruction.to_string())))
        })
        .collect()
}

/// The disassembly follows the CPC: each line set when its text changes.
fn code_tick(app: &mut App, cx: &mut Cx) {
    let lines = code_lines(app);
    for (i, line) in lines.iter().enumerate() {
        if app.tools.code_lines.get(i) != Some(line)
            && let Some(mut label) = app.tools.code_rows.get(i).and_then(|h| cx.get_mut(*h))
        {
            label.set_text(line.1.clone());
        }
    }
    app.tools.shown = lines.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("\n");
    app.tools.code_lines = lines;
}

pub(crate) fn listing_text(app: &mut App) -> String {
    // The keywords of the BASIC ROM of the CPC model in use.
    let keywords = app.tools.keywords.get_or_insert_with(|| Keywords::from_rom(crate::typing::model().roms().1).expect("the BASIC ROM's keyword tables"));
    let driver = &app.driver;
    let text = basic::list(keywords, |a| driver.peek(a));
    if text.is_empty() { tr("No BASIC program in memory.").into() } else { text }
}

/// The body's text as the CPC is now; the listing only when asked (`Refresh`).
fn body_text(_app: &mut App) -> Option<String> {
    None
}

fn set_body(app: &mut App, cx: &mut Cx, text: String) {
    if text != app.tools.shown
        && let Some(mut body) = cx.get_mut(app.tools.body)
    {
        body.set_text(text.clone());
        app.tools.shown = text;
    }
}

pub(crate) fn set_note(app: &App, cx: &mut Cx, text: &str) {
    if let Some(mut note) = cx.get_mut(app.tools.note) {
        note.set_text(text.to_owned());
        note.set_is_visible(true);
    }
}

/// Every frame: the open view follows the CPC (memory and code change as it runs).
pub fn tick(app: &mut App, cx: &mut Cx) {
    app.tools.bar_lit_frames = app.tools.bar_lit_frames.saturating_sub(1);
    let lit = app.tools.bar_hovered || app.tools.bar_lit_frames > 0;
    if lit != app.tools.bar_lit
        && let Some(mut bar) = cx.get_mut(app.tools.bar)
    {
        bar.set_thumb_color(if lit { Color::from_argb(0x88, 0x9A, 0xA1, 0xB5) } else { Color::new(BUTTON) });
        app.tools.bar_lit = lit;
    }
    // The window crossed the width where the dock moves: the open tool moves with it.
    if let Some(view) = app.tools.view
        && app.tools.dock_above != app.tools.docked_above
    {
        app.tools.view = None;
        app.tools.moving = true;
        open(app, cx, view);
        app.tools.moving = false;
    }
    if app.tools.view.is_some()
        && app.tools.freeze_shown != Some(app.tools.frozen)
        && let Some(mut button) = cx.get_mut(app.tools.freeze_button)
    {
        button.set_text(freeze_text(app.tools.frozen));
        app.tools.freeze_shown = Some(app.tools.frozen);
    }
    match app.tools.view {
        Some(View::Memory) => hex_tick(app, cx),
        Some(View::Map) => map_tick(app, cx),
        Some(View::Code) => code_tick(app, cx),
        Some(View::Listing) | None => {}
        Some(view) => crate::debugger::tick(app, cx, view),
    }
}

/// The hex editor's bytes typed go into RAM; it shows RAM as it is now, and its address field
/// follows where it scrolled.
fn hex_tick(app: &mut App, cx: &mut Cx) {
    let Some(mut grid) = cx.get_mut(app.tools.grid) else { return };
    let g = grid.control_mut();
    for (address, value) in std::mem::take(&mut g.writes) {
        app.driver.poke(address, value);
    }
    let start = g.start;
    let count = crate::hexedit::ROWS * 16;
    let (bytes, rom, paging): (Vec<u8>, Vec<bool>, String) = match app.tools.source {
        Source::Ram => ((0..count).map(|i| app.driver.peek(start.wrapping_add(i))).collect(), vec![false; count as usize], paging_text(app)),
        source => {
            let paging = paging_text(app);
            let m = &app.driver.debug_view().memory;
            let empty = Vec::new();
            let data = match source {
                Source::Cpu => &m.composite_rom_ram,
                Source::Extended => &m.extended_ram,
                Source::LowerRom => &m.lower_rom,
                Source::UpperRom(n) => m.upper_roms.get(&n).unwrap_or(&empty),
                Source::Ram => unreachable!(),
            };
            let at = |a: u16| if data.is_empty() { 0 } else { data[a as usize % data.len()] };
            let from_rom = |a: u16| match source {
                Source::Cpu => (a < 0x4000 && m.lower_rom_enabled) || (a >= 0xC000 && m.upper_rom_enabled),
                _ => source != Source::Extended,
            };
            let addresses: Vec<u16> = (0..count).map(|i| start.wrapping_add(i)).collect();
            (addresses.iter().map(|a| at(*a)).collect(), addresses.iter().map(|a| from_rom(*a)).collect(), paging)
        }
    };
    let changed = bytes != g.bytes || rom != g.rom;
    if changed {
        g.bytes = bytes;
        g.rom = rom;
    }
    let description = g.describe();
    if changed {
        grid.mark(Dirty::DRAW);
    }
    grid.set_accessibility_label(description);
    drop(grid);
    if paging != app.tools.paging_shown
        && let Some(mut label) = cx.get_mut(app.tools.paging)
    {
        label.set_text(paging.clone());
        app.tools.paging_shown = paging;
    }
    if start != app.tools.grid_start {
        app.tools.grid_start = start;
        app.tools.address = start;
        if let Some(mut field) = cx.get_mut(app.tools.address_field) {
            field.set_text(format!("&{start:04X}"));
        }
    }
}

/// Which ROMs and RAM banks the CPU sees now.
fn paging_text(app: &mut App) -> String {
    let m = &app.driver.debug_view().memory;
    let upper = if m.upper_rom_enabled { trf("ROM {n} on", &[("n", &m.selected_upper_rom.to_string())]) } else { tr("off").into() };
    trf(
        "Now: lower ROM {lower}, upper {upper}, RAM configuration {config} (bank {bank}). ROM bytes show in amber.",
        &[
            ("lower", if m.lower_rom_enabled { tr("on") } else { tr("off") }),
            ("upper", &upper),
            ("config", &m.extended_ram_config.to_string()),
            ("bank", &m.extended_ram_bank.to_string()),
        ],
    )
}

/// The hex editor shows `source`; only RAM can be typed into.
fn set_source(app: &mut App, cx: &mut Cx, source: Source) {
    app.tools.source = source;
    if let Some(mut grid) = cx.get_mut(app.tools.grid) {
        grid.control_mut().read_only = source != Source::Ram;
        grid.mark(Dirty::DRAW);
    }
    for (s, handle) in app.tools.sources.clone() {
        if let Some(mut b) = cx.get_mut(handle) {
            b.set_background_color(Color::new(if s == source { SELECTED } else { BUTTON }));
            b.set_stroke_color(if s == source { Color::new(ACCENT) } else { Color::TRANSPARENT });
            b.set_accessibility_is_pressed(Some(s == source));
        }
    }
    tick(app, cx);
}

/// The source buttons over the hex editor, the one shown lit.
fn source_row(app: &mut App) -> Build<SkiaLayout> {
    let mut sources = vec![Source::Ram, Source::Cpu, Source::Extended, Source::LowerRom];
    let mut uppers: Vec<u8> = app.driver.debug_view().memory.upper_roms.keys().copied().collect();
    uppers.sort();
    sources.extend(uppers.into_iter().map(Source::UpperRom));
    let current = app.tools.source;
    app.tools.sources = sources.iter().map(|s| (*s, Handle::default())).collect();
    let buttons: Vec<Detached> = app
        .tools
        .sources
        .iter_mut()
        .map(|(source, handle)| {
            let source = *source;
            let on = source == current;
            SkiaButton::new(source_name(source))
                .font_size(13)
                .text_color(Color::new(TEXT))
                .background_color(Color::new(if on { SELECTED } else { BUTTON }))
                .stroke_color(if on { Color::new(ACCENT) } else { Color::TRANSPARENT })
                .stroke_width(1)
                .corner_radius(6)
                .height_request(30)
                .padding((12, 0))
                .accessibility_role(Aria::RADIO)
                .accessibility_is_pressed(Some(on))
                .on_hovered(move |me, app: &mut App, _cx, hover| {
                    let on = app.tools.source == source;
                    me.set_background_color(Color::new(if on { SELECTED } else if hover { BUTTON_HOVER } else { BUTTON }));
                })
                // The tapped button is out of the tree while its handler runs: it takes its look
                // through `me`, the others through their handles.
                .on_tapped(move |me, app: &mut App, cx| {
                    me.set_background_color(Color::new(SELECTED));
                    me.set_stroke_color(Color::new(ACCENT));
                    me.set_accessibility_is_pressed(Some(true));
                    set_source(app, cx, source);
                })
                .assign(handle)
                .into()
        })
        .collect();
    SkiaWrap::new().spacing(8).fill_x().accessibility_role(Aria::RADIO_GROUP).accessibility_label(tr("Memory to show")).children(buttons)
}

/// The badge over the CPC screen: frozen, or where a breakpoint stopped it.
pub fn badge_text(app: &mut App, cx: &mut Cx) {
    let text = match &app.debugger.stopped {
        Some(_) => trf("Stopped at {address} · Debug > Hard Pause resumes", &[("address", &format!("&{:04X}", program_counter(app)))]),
        None => tr("Paused · Debug > Hard Pause resumes").to_owned(),
    };
    if let Some(mut label) = cx.get_mut(app.tools.badge_label) {
        label.set_text(text);
    }
}

/// Freeze on or off: the CPC stops where it is, the sound with it; keys held let go.
pub fn set_frozen(app: &mut App, cx: &mut Cx, frozen: bool) {
    app.release_all();
    app.tools.frozen = frozen;
    if !frozen {
        app.debugger.stopped = None;
    }
    app.pending_us = 0.0;
    app.drift_us = 0.0;
    app.apply_paused();
    if let Some(mut badge) = cx.get_mut(app.tools.badge) {
        badge.set_is_visible(frozen);
    }
    // The code view goes to where the CPC stopped.
    if frozen && app.tools.view == Some(View::Code) {
        let pc = program_counter(app);
        show_address(app, cx, pc);
    }
    badge_text(app, cx);
}

fn freeze_text(frozen: bool) -> &'static str {
    if frozen { tr("Resume") } else { tr("Hard Pause") }
}

/// The memory or code view moves to `address`, its field with it.
fn show_address(app: &mut App, cx: &mut Cx, address: u16) {
    app.tools.address = address;
    if let Some(mut field) = cx.get_mut(app.tools.address_field) {
        field.set_text(format!("&{address:04X}"));
    }
    app.tools.grid_start = address;
    if let Some(mut grid) = cx.get_mut(app.tools.grid) {
        grid.control_mut().go_to(address);
        grid.mark(Dirty::DRAW);
    }
    tick(app, cx);
}

/// The badge over the CPC screen while it is frozen.
pub fn badge(app: &mut App) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(14)
        .background_color(Color::new(BADGE))
        .stroke_color(Color::new(ACCENT))
        .stroke_width(1)
        .padding((14, 6))
        .horizontal_options(LayoutOptions::Center)
        .vertical_options(LayoutOptions::Start)
        .is_visible(false)
        .accessibility_live(Aria::LIVE_POLITE)
        .children(SkiaLabel::new(tr("Paused · Debug > Hard Pause resumes")).font_size(13).text_color(Color::new(TEXT)).assign(&mut app.tools.badge_label))
        .assign(&mut app.tools.badge)
}

pub(crate) fn button(text: &str, hint: &str, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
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

pub(crate) fn field(text: String, label: &str, width: f32) -> Build<SkiaEditor> {
    SkiaEditor::new()
        .text(text)
        .accessibility_label(label)
        .width_request(width)
        .height_request(30)
        .padding((8.0, 6.0))
        .font_size(13)
        .font_family(MONO)
        .text_color(Color::new(TEXT))
        .background_color(Color::new(FIELD))
        .stroke_color(Color::new(EDGE))
        .stroke_width(1)
        .corner_radius(6)
}

pub(crate) fn caption(text: &str) -> Build<SkiaLabel> {
    page_text(text).font_size(13).text_color(Color::new(MUTED)).vertical_options(LayoutOptions::Center)
}

/// Text of a page: read by screen readers and selectable with the mouse (drag, double click,
/// Ctrl+A, Ctrl+C) or a long press; a right click or the Menu key on selected text opens Copy.
/// A table that keeps its lines whole: wider than a narrow panel, it scrolls sideways.
pub(crate) fn sideways<T: Control>(content: Build<T>) -> Build<SkiaScroll> {
    SkiaScroll::new().orientation(ScrollOrientation::Horizontal).fill_x().content(content)
}

pub(crate) fn page_text(text: impl Into<String>) -> Build<SkiaLabel> {
    // Symbols the default font lacks (● ▶) come from the monospace one.
    SkiaLabel::new(text).font_family_fallback(MONO).accessibility_text_selectable(true).on_context_menu(|me, app: &mut App, cx, menu| {
        // Nothing selected: no menu.
        if me.selected_text().is_empty() && cx.selected_text().is_empty() {
            return false;
        }
        crate::menu::open_copy_menu(app, cx, menu, me.id());
        true
    })
}

/// The address field of the memory and code views: the view follows what is typed.
fn address_row(app: &mut App, extra: Option<Build<SkiaButton>>) -> Build<SkiaLayout> {
    let mut row: Vec<Detached> = vec![
        Detached::from(caption(tr("Address"))),
        Detached::from(field(format!("&{:04X}", app.tools.address), tr("Address, in hex"), 90.0).on_text_changed(|_me, app: &mut App, cx, text| {
            // The field set to where the view scrolled says the same address: nothing to do.
            if let Some(address) = parse_hex(text).filter(|a| *a <= 0xFFFF && *a as u16 != app.tools.address) {
                show_address(app, cx, address as u16);
            }
        })
        .assign(&mut app.tools.address_field)),
    ];
    if let Some(extra) = extra {
        row.push(Detached::from(extra));
    }
    SkiaRow::new().spacing(8).children(row)
}

/// The tool screens, as routes of the shell.
pub fn routes(shell: Build<SkiaShell>) -> Build<SkiaShell> {
    let mut shell = shell.titles(ROUTES.iter().map(|(_, route, title)| (*route, tr(title))));
    for (view, route, _) in ROUTES {
        shell = shell.route(route, move |app: &mut App, _| page(app, view));
    }
    shell
}

/// `route` is a Debug screen's (with or without arguments).
pub(crate) fn is_tool_route(route: &str) -> bool {
    let name = route.split(['?', '/']).next().unwrap_or(route);
    ROUTES.iter().any(|(_, r, _)| *r == name)
}

/// Shows the screen of `view` over the screen showing (Back returns to it).
pub fn open(app: &mut App, cx: &mut Cx, view: View) {
    let address = if view == View::Code { program_counter(app) } else { app.tools.address };
    if app.tools.view == Some(view) {
        show_address(app, cx, address);
        return;
    }
    app.tools.address = address;
    if view == View::Map && !memory_map::on() {
        memory_map::record(true);
    }
    if let Some(shown) = app.tools.view
        && !app.tools.moving
    {
        app.tools.history.push(shown);
    }
    // A tool docks beside the CPC's screen (above it on a phone) and the CPC runs and takes its
    // keys as usual; a Software or Settings screen over the CPC closes first.
    if !app.tools.route.is_empty() {
        cx.pop_to_root(app.shell);
    }
    app.tools.docked_above = app.tools.dock_above;
    let (host, other) = if app.tools.dock_above { (app.tools.dock_top, app.tools.dock_side) } else { (app.tools.dock_side, app.tools.dock_top) };
    cx.clear_children(other);
    cx.clear_children(host);
    if let Some(mut side) = cx.get_mut(app.tools.dock_side) {
        side.set_width_request(dock_width(view));
    }
    let content = docked(app, view);
    cx.add_child(host, content);
    if view == View::Memory {
        cx.postpone_before_draw(|app: &mut App, cx| cx.focus(Some(app.tools.grid)));
    }
}

/// The shell's route changed: back on the CPC, it takes the keyboard again.
pub fn route_changed(app: &mut App, cx: &mut Cx, route: &str) {
    if app.tools.route == "music" && route != "music" {
        crate::music::stop(app);
    }
    app.tools.route = route.to_owned();
    crate::software::route_changed(app, route);
    // The tool on top, if the top screen is one (Back from a screen over it shows it again).
    if route.is_empty() {
        app.software.page = None;
        cx.focus(Some(app.screen));
    }
}

/// The docked tool closes; the CPC takes the whole room again.
pub fn close(app: &mut App, cx: &mut Cx) {
    app.tools.view = None;
    app.tools.history.clear();
    cx.clear_children(app.tools.dock_side);
    cx.clear_children(app.tools.dock_top);
    cx.focus(Some(app.screen));
}

/// Desktop: the dock beside the CPC's screen; it takes its width only while a tool is open.
pub fn dock_side(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new()
        .fill_y()
        .width_request(DOCK_WIDTH)
        .observe(|me, app: &App| me.set_is_visible(app.tools.view.is_some() && !app.tools.docked_above))
        .assign(&mut app.tools.dock_side)
}

/// Phones: the dock above the CPC's screen.
pub fn dock_top(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new()
        .fill_x()
        .height_request(DOCK_HEIGHT)
        .observe(|me, app: &App| me.set_is_visible(app.tools.view.is_some() && app.tools.docked_above))
        .assign(&mut app.tools.dock_top)
}

const DOCK_WIDTH: f32 = 560.0;
/// About a second at 60 frames a second.
const BAR_LIT_FRAMES: u32 = 60;
/// The page's side padding, both sides.
const PAGE_PADDING: f32 = 48.0;

/// The panel's width beside the CPC's screen: what the tool's widest part needs, no more.
fn dock_width(view: View) -> f32 {
    match view {
        View::Map => memmap::PANEL_WIDTH + PAGE_PADDING,
        View::Memory => crate::hexedit::WIDTH + PAGE_PADDING,
        View::Code => 440.0,
        _ => DOCK_WIDTH,
    }
}
/// Narrower windows dock a tool above the CPC's screen: beside it the screen would be too small.
pub const DOCK_ABOVE_BELOW: f32 = 1000.0;

/// The panel above the screen takes the height the screen does not need (about 3:4 of the width).
pub(crate) fn fit_dock_top(app: &mut App, cx: &mut Cx, room: f32, width: f32) {
    // The menu bar, and the CPC's screen at its natural size.
    let height = (room - 48.0 - width * 0.75).max(DOCK_HEIGHT).round();
    if height != app.tools.dock_top_height
        && let Some(mut top) = cx.get_mut(app.tools.dock_top)
    {
        top.set_height_request(height);
        app.tools.dock_top_height = height;
    }
}
const DOCK_HEIGHT: f32 = 340.0;

/// A tool in the dock: its title and a close button over its screen, which scrolls.
fn docked(app: &mut App, view: View) -> Detached {
    let title = ROUTES.iter().find(|(v, ..)| *v == view).map_or("", |(_, _, title)| tr(title));
    SkiaGrid::new()
        .fill()
        .row_definitions("Auto, *")
        .row_spacing(0)
        .background_color(Color::new(PAGE))
        .children((
            SkiaGrid::new().fill_x().column_definitions("*, Auto").padding((16, 6, 8, 6)).background_color(Color::new(NAV)).row(0).children((
                page_text(title).font_size(15).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::HEADING).column(0),
                button(tr("Close"), tr("Closes the debugger panel"), |app: &mut App, cx| close(app, cx)).column(1),
            )),
            page(app, view).row(1),
        ))
        .into()
}

/// Escape that nothing else took, on a tool screen: back to the CPC.
/// With the keyboard in the docked tool, it goes back to the tool before, then closes the panel;
/// on the CPC's screen Escape stays the CPC's ESC key.
pub fn escape(app: &mut App, event: &KeyEvent, cx: &mut Cx) -> bool {
    let down = event.kind == KeyKind::Down && event.key == "Escape" && !event.handled;
    if down && !app.tools.route.is_empty() {
        cx.go_back(app.shell, true);
        return true;
    }
    if !down || app.tools.view.is_none() || cx.focused() == Some(ControlId::from(app.screen)) {
        return false;
    }
    match app.tools.history.pop() {
        Some(before) => {
            app.tools.view = None;
            app.tools.moving = true;
            open(app, cx, before);
            app.tools.moving = false;
        }
        None => close(app, cx),
    }
    true
}

/// The screen of `view`, built by the shell when it is navigated to.
fn page(app: &mut App, view: View) -> Build<SkiaScroll> {
    app.tools.view = Some(view);
    // A new bar starts at rest.
    app.tools.bar_lit = false;
    app.tools.freeze_shown = Some(app.tools.frozen);
    let title = ROUTES.iter().find(|(v, ..)| *v == view).map_or("", |(_, _, title)| tr(title));
    let hint = match view {
        View::Memory => tr("Click a byte or use the arrows, then type hex digits to change it; Tab switches to the text. Changed bytes show in blue."),
        View::Map => tr("Each square is 256 bytes of RAM, coloured by what the CPU did there. Clear, then run your program."),
        View::Code => tr("Click a line to set or clear a breakpoint (●). ▶ marks where the CPC stands while frozen. The mouse wheel scrolls."),
        View::Listing => tr("The program in memory, protected or not."),
        View::Cpu => tr("The Z80's registers: set any, click a flag to switch it. Step while frozen; the CPC stops by itself at a breakpoint."),
        View::Crtc => tr("The video chip: its 18 registers, where it is in the frame, its signals."),
        View::GateArray => tr("Screen mode, the inks and the interrupts the Gate Array makes."),
        View::Fdc => tr("The disk controller: its phase, the command it runs and its bytes."),
    };
    let text = match view {
        View::Listing => listing_text(app),
        _ => body_text(app).unwrap_or_default(),
    };
    app.tools.shown = text.clone();
    let body = page_text(text)
        .font_family(MONO)
        .font_size(14)
        .line_height(1.25)
        .text_color(Color::new(TEXT))
        .fill_x()
        .accessibility_label(title)
        .assign(&mut app.tools.body);
    // The hint wraps in the room the Freeze button leaves (the dock is narrow).
    let mut rows: Vec<Detached> = vec![Detached::from(SkiaGrid::new().column_definitions("*, Auto").column_spacing(12).fill_x().children((
        page_text(hint).font_size(13).text_color(Color::new(MUTED)).fill_x().vertical_options(LayoutOptions::Center).column(0),
        button(freeze_text(app.tools.frozen), tr("Stops the CPC where it is, or lets it go on"), |app: &mut App, cx| {
            let frozen = !app.tools.frozen;
            set_frozen(app, cx, frozen);
        })
        .horizontal_options(LayoutOptions::End)
        .vertical_options(LayoutOptions::Center)
        .column(1)
        .assign(&mut app.tools.freeze_button),
    )))];
    match view {
        View::Memory => {
            rows.push(Detached::from(source_row(app)));
            app.tools.paging_shown = paging_text(app);
            rows.push(Detached::from(caption(&app.tools.paging_shown.clone()).fill_x().assign(&mut app.tools.paging)));
            rows.push(Detached::from(address_row(app, None)));
            app.tools.grid_start = app.tools.address;
            let read_only = app.tools.source != Source::Ram;
            rows.push(Detached::from(sideways(HexGrid::new(app.tools.address, read_only).assign(&mut app.tools.grid))));
        }
        View::Code => {
            rows.push(Detached::from(address_row(
                app,
                Some(button(tr("PC"), tr("Shows the code where the CPC stands"), |app: &mut App, cx| {
                    let pc = program_counter(app);
                    show_address(app, cx, pc);
                })),
            )));
            app.tools.code_lines = code_lines(app);
            app.tools.code_rows = vec![Handle::default(); CODE_LINES];
            let lines: Vec<Detached> = app
                .tools
                .code_rows
                .iter_mut()
                .enumerate()
                .map(|(i, handle)| {
                    let text = app.tools.code_lines.get(i).map(|(_, t)| t.clone()).unwrap_or_default();
                    page_text(text)
                        .font_family(MONO)
                        .font_size(14)
                        .padding((4, 2))
                        .text_color(Color::new(TEXT))
                        .fill_x()
                        .accessibility_role(Aria::BUTTON)
                        .accessibility_hint(tr("Sets or clears a breakpoint on this instruction"))
                        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(HOVER_ROW) } else { Color::TRANSPARENT }))
                        .on_tapped(move |_me, app: &mut App, cx| {
                            if let Some((address, _)) = app.tools.code_lines.get(i).cloned() {
                                crate::debugger::toggle_pc_breakpoint(app, address);
                                code_tick(app, cx);
                            }
                        })
                        .assign(handle)
                        .into()
                })
                .collect();
            rows.push(Detached::from(SkiaStack::new().spacing(0).fill_x().children(lines).consume_gestures(|_me, app: &mut App, cx, g| scroll(app, cx, g))));
        }
        View::Map => rows.extend(map_rows(app)),
        view @ (View::Cpu | View::Crtc | View::GateArray | View::Fdc) => rows.extend(crate::debugger::rows(app, view)),
        View::Listing => {
            rows.push(Detached::from(SkiaRow::new().spacing(8).children((
                button(tr("Copy"), tr("Puts the listing on the clipboard"), |app: &mut App, cx| {
                    cx.set_clipboard(app.tools.shown.clone());
                    set_note(app, cx, tr("Copied."));
                }),
                button(tr("Refresh"), tr("Reads the program again"), |app: &mut App, cx| {
                    let text = listing_text(app);
                    set_body(app, cx, text);
                }),
            ))));
            rows.push(Detached::from(body));
        }
    }
    rows.push(Detached::from(page_text("").font_size(13).text_color(Color::new(ACCENT)).fill_x().is_visible(false).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.tools.note)));
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(PAGE))
        .scroll_bar(
            SkiaScrollBar::new()
                .thickness(6)
                .thumb_color(Color::new(BUTTON))
                .is_draggable(true)
                .on_hovered(|_me, app: &mut App, _cx, on| app.tools.bar_hovered = on)
                .assign(&mut app.tools.bar),
        )
        // Shown while the tool is taller than the panel, so people see there is more below.
        .keep_scroll_bars_visible(true)
        .on_scrolled(|_me, app: &mut App, _cx, _offset| app.tools.bar_lit_frames = BAR_LIT_FRAMES)
        .content(SkiaStack::new().spacing(14).padding((24, 20)).fill_x().maximum_width_request(820).children(rows))
}

/// The names of the main 64 KB's four parts; the one the CRTC shows says so.
fn map_parts(screen: usize) -> [String; 4] {
    std::array::from_fn(|part| {
        let range = format!("&{:04X}–&{:04X}", part * 0x4000, part * 0x4000 + 0x3FFF);
        if part == screen { format!("{range}\n{}", tr("screen")) } else { range }
    })
}

/// The extra 64 KB's parts, by the block numbers the RAM configurations use.
fn extra_parts() -> [String; 4] {
    std::array::from_fn(|part| trf("Block {n}", &[("n", &(part + 4).to_string())]))
}

/// The 16 KB part of the main 64 KB the CRTC shows (register 12's bits 4 and 5).
fn screen_part(app: &mut App) -> usize {
    ((app.driver.debug_view().crtc.registers[12] >> 4) & 3) as usize
}

fn record_text() -> &'static str {
    if memory_map::on() { tr("Pause recording") } else { tr("Record") }
}

/// A colour and its meaning, under the map.
fn swatch(color: u32, text: &str, frame: bool) -> Detached {
    let square = SkiaShape::new().width_request(12).height_request(12).corner_radius(2).vertical_options(LayoutOptions::Center);
    let square = if frame { square.stroke_color(Color::new(0xFFE0B060)).stroke_width(1.5) } else { square.background_color(Color::new(color)) };
    SkiaRow::new().spacing(6).children((square, caption(text))).into()
}

/// The memory map's screen: its buttons, the panels, what the colours mean, the summary.
fn map_rows(app: &mut App) -> Vec<Detached> {
    let screen = screen_part(app);
    let extended = !app.driver.debug_view().memory.extended_ram.is_empty();
    app.tools.map_shown = (String::new(), String::new(), Some(memory_map::on()));
    app.tools.map_panels = vec![Handle::default(); if extended { 2 } else { 1 }];
    let panels: Vec<Detached> = app
        .tools
        .map_panels
        .iter_mut()
        .enumerate()
        .map(|(n, handle)| {
            let (title, parts) = if n == 0 { (tr("Main 64K"), map_parts(screen)) } else { (tr("Extra 64K"), extra_parts()) };
            MapPanel::new(n * memmap::PANEL_BLOCKS, title.to_owned(), parts).accessibility_label(title).assign(handle).into()
        })
        .collect();
    vec![
        Detached::from(SkiaRow::new().spacing(8).children((
            button(record_text(), tr("Starts or pauses the recording; it goes on while you use the CPC"), |_app: &mut App, _cx| memory_map::record(!memory_map::on())).assign(&mut app.tools.map_record),
            button(tr("Clear"), tr("Forgets what was recorded and starts again"), |_app: &mut App, _cx| memory_map::clear()),
        ))),
        Detached::from(SkiaWrap::new().spacing(28).fill_x().children(panels)),
        Detached::from(SkiaWrap::new().spacing(16).fill_x().children(vec![
            swatch(memmap::CODE_COLOR, tr("Code run"), false),
            swatch(memmap::WRITTEN_COLOR, tr("Written"), false),
            swatch(memmap::READ_COLOR, tr("Read only"), false),
            swatch(memmap::UNUSED_COLOR, tr("Not used"), false),
            swatch(0, tr("Seen by the CPU now"), true),
        ])),
        Detached::from(caption(tr("Point at a block to see its addresses; click it to open it.")).font_family(MONO).fill_x().assign(&mut app.tools.map_info)),
        Detached::from(page_text("").font_family(MONO).font_size(14).line_height(1.4).text_color(Color::new(TEXT)).fill_x().accessibility_live(Aria::LIVE_POLITE).assign(&mut app.tools.map_summary)),
    ]
}

/// Every frame: the panels take the blocks recorded so far, the lines follow.
fn map_tick(app: &mut App, cx: &mut Cx) {
    let blocks = memory_map::blocks();
    let config = app.driver.debug_view().memory.extended_ram_config;
    let screen = screen_part(app);
    let seen = memmap::seen_blocks(config);
    let mut info = None;
    let mut opened = None;
    for (n, handle) in app.tools.map_panels.clone().into_iter().enumerate() {
        let Some(mut panel) = cx.get_mut(handle) else { continue };
        let p = panel.control_mut();
        let first = n * memmap::PANEL_BLOCKS;
        let parts: [bool; 4] = std::array::from_fn(|part| seen.contains(&(n * 4 + part)));
        let names = if n == 0 { map_parts(screen) } else { p.parts.clone() };
        let changed = p.blocks[..] != blocks[first..first + memmap::PANEL_BLOCKS] || p.seen != parts || p.parts != names;
        if changed {
            p.blocks.copy_from_slice(&blocks[first..first + memmap::PANEL_BLOCKS]);
            (p.seen, p.parts) = (parts, names);
        }
        if let Some(i) = p.hover {
            info = Some(p.describe(i));
        }
        opened = opened.or(p.opened.take());
        let description = p.describe(p.cursor);
        if changed {
            panel.mark(Dirty::DRAW);
        }
        panel.set_accessibility_label(description);
    }
    let info = info.unwrap_or_else(|| tr("Point at a block to see its addresses; click it to open it.").to_owned());
    let summary = memmap::summary(&blocks, app.tools.map_panels.len() > 1);
    let recording = memory_map::on();
    if info != app.tools.map_shown.0
        && let Some(mut label) = cx.get_mut(app.tools.map_info)
    {
        label.set_text(info.clone());
        app.tools.map_shown.0 = info;
    }
    if summary != app.tools.map_shown.1
        && let Some(mut label) = cx.get_mut(app.tools.map_summary)
    {
        label.set_text(summary.clone());
        app.tools.map_shown.1 = summary;
    }
    if Some(recording) != app.tools.map_shown.2
        && let Some(mut button) = cx.get_mut(app.tools.map_record)
    {
        button.set_text(record_text());
        app.tools.map_shown.2 = Some(recording);
    }
    if let Some(block) = opened {
        open_block(app, cx, block, blocks[block]);
    }
}

/// A block picked on the map: its code in the disassembly, else its bytes in the hex editor,
/// over the map (Back returns to it).
fn open_block(app: &mut App, cx: &mut Cx, block: usize, kind: u8) {
    let address = ((block % memmap::PANEL_BLOCKS) * 256) as u16;
    if block < memmap::PANEL_BLOCKS && kind & memory_map::CODE != 0 {
        open(app, cx, View::Code);
        show_address(app, cx, address);
        return;
    }
    app.tools.source = if block < memmap::PANEL_BLOCKS { Source::Ram } else { Source::Extended };
    app.tools.address = address;
    open(app, cx, View::Memory);
}

/// The wheel over the code: one instruction a notch.
fn scroll(app: &mut App, cx: &mut Cx, g: &Gesture) -> bool {
    if g.kind != GestureKind::Wheel || g.wheel_horizontal {
        return false;
    }
    let notches = (-g.wheel).round() as i32 * 3;
    let address = app.tools.address;
    let to = if notches > 0 {
        // Down: the code from the instruction `notches` on.
        let code = app.driver.disassemble(address, notches as usize + 1);
        code.last().map_or(address, |i| i.address)
    } else {
        // Up: instructions have no fixed length; 2 bytes a step lands close enough.
        address.wrapping_sub((-notches * 2) as u16)
    };
    show_address(app, cx, to);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{click, host, run_ms, shot, shown};

    /// Types `lines` into BASIC and waits until they are in.
    fn type_lines(h: &mut drawnui::testing::Headless<App>, lines: &[&str]) {
        for line in lines {
            h.ui.state.typer.type_line(line);
        }
        while !h.ui.state.typer.is_idle() {
            run_ms(h, 200.0);
        }
        run_ms(h, 500.0);
    }

    /// A right click as the desktop sends it, without waiting for the CPC to stop (it never does).
    fn right_click_at(h: &mut drawnui::testing::Headless<App>, x: f32, y: f32) -> bool {
        let t = h.time_ms();
        h.ui.pointer_button(drawnui::PointerKind::Down, drawnui::MouseButton::Right, x, y, t);
        h.frame();
        h.ui.pointer_button(drawnui::PointerKind::Up, drawnui::MouseButton::Right, x, y, t + 50.0);
        let taken = h.ui.context_menu(x, y, drawnui::ContextMenuSource::Mouse, t + 50.0);
        run_ms(h, 50.0);
        taken
    }

    fn click_at(h: &mut drawnui::testing::Headless<App>, x: f32, y: f32) {
        let t = h.time_ms();
        h.ui.pointer(drawnui::PointerKind::Down, x, y, t);
        h.ui.pointer(drawnui::PointerKind::Up, x, y, t + 50.0);
        run_ms(h, 40.0);
    }

    /// Runs line `item` of the Debug menu: 0 Freeze, 5 Hex editor, 6 Memory map, 7 Disassemble, 8 Listing.
    fn act(h: &mut drawnui::testing::Headless<App>, item: usize) {
        click(h, h.ui.state.menu.titles[crate::menu::DEBUG_MENU]);
        click(h, h.ui.state.menu.items[item]);
        run_ms(h, 400.0);
    }

    #[test]
    fn listing_reads_the_program_back_as_list_shows_it() {
        let mut h = host(900, 700);
        run_ms(&mut h, 1500.0);
        let program = [
            "10 REM Listing test",
            "20 a%=&FF+3.5*x:b$=\"HI\":PRINT a%;b$;PEEK(&4000)",
            "30 IF a%>0 THEN GOTO 40 ELSE 50",
            "40 DATA 1,2,\"x:y\"",
            "50 ' comment",
            "60 GOTO 70",
            "70 END",
        ];
        type_lines(&mut h, &program);
        let expected = program.iter().map(|l| format!("{l}
")).collect::<String>();
        assert_eq!(listing_text(&mut h.ui.state), expected);
        // RUN turns the GOTO targets into line addresses: still listed as numbers.
        type_lines(&mut h, &["run"]);
        assert_eq!(listing_text(&mut h.ui.state), expected);
        act(&mut h, 8);
        shot(&mut h, "tools_listing");
        // A word selected with a double click; a right click on it opens Copy, which copies it.
        let body = h.ui.state.tools.body;
        let at = h.rect(body);
        let (x, y) = (at.left + 40.0, at.top + 8.0);
        h.ui.state.menu.text_popup = None;
        assert!(!right_click_at(&mut h, x, y) || h.ui.state.menu.text_popup.is_none(), "a menu with nothing selected");
        click_at(&mut h, x, y);
        click_at(&mut h, x, y);
        run_ms(&mut h, 50.0);
        let word = h.ui.tree.find::<SkiaLabel>(body).unwrap().selected_text();
        assert!(!word.is_empty(), "the double click selected nothing");
        right_click_at(&mut h, x, y);
        run_ms(&mut h, 50.0);
        assert!(h.ui.state.menu.text_popup.is_some(), "no Copy menu on selected text");
        shot(&mut h, "tools_copy_menu");
        let copy = h.ui.state.menu.text_copy;
        click(&mut h, copy);
        run_ms(&mut h, 50.0);
        assert_eq!(h.take_clipboard().as_deref(), Some(word.as_str()));
        assert!(h.ui.state.menu.text_popup.is_none(), "the menu stays open after Copy");
    }

    #[test]
    fn freeze_stops_the_cpc_and_the_hex_editor_writes_memory() {
        let mut h = host(900, 700);
        act(&mut h, 0);
        assert!(shown(&h, h.ui.state.tools.badge));
        let clock = format!("{:?}", h.ui.state.driver.debug_view().master_clock);
        run_ms(&mut h, 500.0);
        assert_eq!(format!("{:?}", h.ui.state.driver.debug_view().master_clock), clock);

        h.ui.state.tools.address = 0x4000;
        act(&mut h, 5);
        let grid = h.ui.state.tools.grid;
        assert_eq!(h.ui.focused(), Some(ControlId::from(grid)), "the hex editor did not take the keyboard");
        // Two digits a byte, the cursor moving on; Tab, then text.
        h.type_text("3E2AC9");
        crate::tests::key(&mut h, "Tab");
        h.type_text("HI");
        run_ms(&mut h, 100.0);
        assert_eq!((0..5).map(|i| h.ui.state.driver.peek(0x4000 + i)).collect::<Vec<_>>(), [0x3E, 0x2A, 0xC9, b'H', b'I']);
        // Arrows move the cursor; a digit then changes the high half of the byte.
        crate::tests::key(&mut h, "Tab");
        crate::tests::key(&mut h, "ArrowLeft");
        h.type_text("5");
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.driver.peek(0x4004), 0x59);
        shot(&mut h, "tools_memory");

        // Another tool from the menu goes over it.
        act(&mut h, 7);
        assert!(h.ui.state.tools.view == Some(View::Code));
        assert!(h.ui.state.tools.shown.lines().next().is_some_and(|l| l.contains('▶')), "{}", h.ui.state.tools.shown);
        shot(&mut h, "tools_code");
        // Its lines are selectable text, and a click on one still sets a breakpoint there.
        let row = h.ui.state.tools.code_rows[0];
        assert!(h.ui.tree.base(row).unwrap().p.accessibility_text_selectable);
        click(&mut h, row);
        run_ms(&mut h, 100.0);
        assert_eq!(crate::debugger::pc_breakpoints(&mut h.ui.state).len(), 1, "a click on a line did not set a breakpoint");
        run_ms(&mut h, 600.0);
        click(&mut h, row);
        run_ms(&mut h, 100.0);
        assert!(crate::debugger::pc_breakpoints(&mut h.ui.state).is_empty(), "a second click did not clear it");

        act(&mut h, 0);
        assert!(!shown(&h, h.ui.state.tools.badge));
        // The CPC runs on under a tool screen.
        run_ms(&mut h, 200.0);
        assert_ne!(format!("{:?}", h.ui.state.driver.debug_view().master_clock), clock);
        // Escape in the panel: back to the hex editor, then to the CPC, which has the keyboard
        // again.
        h.ui.focus(Some(ControlId::from(h.ui.state.tools.grid)));
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert!(h.ui.state.tools.view == Some(View::Memory), "Escape did not go back to the hex editor");
        h.ui.focus(Some(ControlId::from(h.ui.state.tools.grid)));
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert!(h.ui.state.tools.view.is_none(), "Escape did not go back to the CPC");
        assert_eq!(h.ui.focused(), Some(ControlId::from(h.ui.state.screen)));
    }

    #[test]
    fn the_memory_map_shows_what_a_program_writes_and_which_extra_block() {
        let mut h = host(1000, 900);
        run_ms(&mut h, 1500.0);
        act(&mut h, 6);
        assert!(h.ui.state.tools.view == Some(View::Map));
        assert!(memory_map::on(), "opening the map did not start the recording");
        memory_map::clear();
        // A loop writing &4000-&40FF, then one byte in the extra 64K's block 4 (configuration 4
        // puts it at &4000).
        type_lines(&mut h, &["10 FOR i=&4000 TO &40FF:POKE i,1:NEXT", "20 OUT &7F00,&C4:POKE &4000,2:OUT &7F00,&C0", "run"]);
        let blocks = memory_map::blocks();
        assert!(blocks[0x40] & memory_map::WRITTEN != 0, "&4000 not written on the map");
        assert!(blocks[256] & memory_map::WRITTEN != 0, "block 4 not written on the map");
        assert!(blocks[257..].iter().all(|b| *b == 0), "other extra blocks marked");
        run_ms(&mut h, 100.0);
        let summary = h.ui.state.tools.map_shown.1.clone();
        assert!(summary.contains("block 4 used (1 of 4)"), "{summary}");
        shot(&mut h, "tools_memory_map");
        // A click on a written block opens its bytes.
        let panel = h.ui.state.tools.map_panels[0];
        let r = h.rect(panel);
        let s = r.width() / (104.0 + 16.0 * 16.0);
        let (x, y) = (r.left + (104.0 + 7.0) * s, r.top + (26.0 + 4.0 * 16.0 + 10.0 + 7.0) * s);
        click_at(&mut h, x, y);
        run_ms(&mut h, 400.0);
        assert!(h.ui.state.tools.view == Some(View::Memory), "the click did not open the hex editor");
        assert_eq!(h.ui.state.tools.address, 0x4000);
        memory_map::record(false);
        // A click on a byte puts the cursor on it: row 2, byte 3 (14 px JetBrains Mono, 0.6 em
        // a character, 1.5 lines).
        let r = h.rect(h.ui.state.tools.grid);
        click_at(&mut h, r.left + 12.5 * 8.4, r.top + 1.5 * 21.0);
        assert_eq!(h.ui.tree.find::<HexGrid>(h.ui.state.tools.grid).unwrap().cursor, 0x4012, "the click did not reach the byte");
        // Back (Escape) returns to the map, then to the CPC.
        h.press_key("Escape");
        run_ms(&mut h, 600.0);
        assert!(h.ui.state.tools.view == Some(View::Map), "Back did not return to the map");
        // The map's panel has the keyboard after a click on it; Escape closes the dock.
        let panel = h.ui.state.tools.map_panels[0];
        h.ui.focus(Some(ControlId::from(panel)));
        h.press_key("Escape");
        run_ms(&mut h, 600.0);
        assert!(h.ui.state.tools.route.is_empty() && h.ui.state.tools.view.is_none());
    }

    #[test]
    fn hex_reads_as_people_type_it() {
        for text in ["&C000", "#C000", "$c000", "0xC000", "C000", " c000 "] {
            assert_eq!(parse_hex(text), Some(0xC000), "{text}");
        }
        assert_eq!(assembler("call 0x1E9D").replace(GAP, " "), "CALL  &1E9D");
        assert_eq!(assembler("jr nc,0x1D22").replace(GAP, " "), "JR    NC,&1D22");
        assert_eq!(assembler("ret"), "RET");
    }
}
