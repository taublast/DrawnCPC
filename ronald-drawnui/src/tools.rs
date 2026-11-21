//! The Tools menu, a monitor as on a Multiface: Freeze stops the CPC where it is, the hex editor
//! shows the memory and changes it in place, Disassemble shows the Z80 code, Listing the BASIC
//! program in memory, a protected one too. Each tool is a screen of the app's shell, under the top bar: it
//! stays while the window is in the background, and the menus keep working over it.

use drawnui::Detached;
use drawnui::prelude::*;

use crate::App;
use crate::basic::{self, Keywords};
use crate::hexedit::HexGrid;
use crate::menu::BUTTON_HOVER;

/// The tool screens and their nav bar.
pub const PAGE: u32 = 0xFF20242F;
pub const NAV: u32 = 0xFF1A1D27;
const EDGE: u32 = 0xFF3B4256;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const ACCENT: u32 = 0xFF6EA8FE;
const BUTTON: u32 = 0xFF2B3042;
const FIELD: u32 = 0xFF1A1D27;
const BADGE: u32 = 0xE61E3A66;
pub const MONO: &str = "Mono";

/// Lines of code a screen shows.
const CODE_LINES: usize = 20;

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Memory,
    Code,
    Listing,
}

/// Each tool's screen: its route and title.
const ROUTES: [(View, &str, &str); 3] = [(View::Memory, "hex", "Hex editor"), (View::Code, "code", "Disassembly"), (View::Listing, "listing", "BASIC listing")];

#[derive(Default)]
pub struct Tools {
    pub frozen: bool,
    /// The tool screen showing; `None` while the CPC shows.
    pub view: Option<View>,
    address_field: Handle<SkiaEditor>,
    freeze_button: Handle<SkiaButton>,
    /// Where the memory or code view starts.
    address: u16,
    body: Handle<SkiaLabel>,
    /// The body's text now, to set it only when it changes.
    shown: String,
    grid: Handle<HexGrid>,
    /// Where the hex editor's view started last frame: it scrolled when that changes.
    grid_start: u16,
    note: Handle<SkiaLabel>,
    pub badge: Handle<SkiaShape>,
    keywords: Option<Keywords>,
}

/// A hex number as people type it on a CPC or a PC: &C000, #C000, $C000, 0xC000 or C000.
fn parse_hex(text: &str) -> Option<u32> {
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
const GAP: char = '\u{A0}';

/// An instruction as CPC assemblers write it: upper case, hex as &, the operands in a column.
fn assembler(instruction: &str) -> String {
    let text = instruction.replace("0x", "&").to_uppercase();
    match text.split_once(' ') {
        Some((mnemonic, operands)) => format!("{mnemonic:<5}{GAP}{operands}").replace(' ', &GAP.to_string()),
        None => text,
    }
}

fn program_counter(app: &mut App) -> u16 {
    app.driver.debug_view().cpu.register_pc
}

fn code_text(app: &mut App) -> String {
    let pc = app.tools.frozen.then(|| program_counter(app));
    let mut code = app.driver.disassemble(app.tools.address, CODE_LINES);
    // The core puts the instruction run last before the ones asked for.
    let extra = code.len().saturating_sub(CODE_LINES);
    code.drain(..extra);
    code.iter()
        .map(|i| {
            let mark = if Some(i.address) == pc { '>' } else { GAP };
            format!("{mark}{GAP}{:04X}{GAP}{GAP}{}", i.address, assembler(&i.instruction.to_string()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn listing_text(app: &mut App) -> String {
    let keywords = app.tools.keywords.get_or_insert_with(|| Keywords::from_rom(crate::BASIC_ROM).expect("the BASIC ROM's keyword tables"));
    let driver = &app.driver;
    let text = basic::list(keywords, |a| driver.peek(a));
    if text.is_empty() { "No BASIC program in memory.".into() } else { text }
}

/// The body's text as the CPC is now; the listing only when asked (`Refresh`).
fn body_text(app: &mut App) -> Option<String> {
    match app.tools.view? {
        View::Code => Some(code_text(app)),
        View::Memory | View::Listing => None,
    }
}

fn set_body(app: &mut App, cx: &mut Cx, text: String) {
    if text != app.tools.shown
        && let Some(mut body) = cx.get_mut(app.tools.body)
    {
        body.set_text(text.clone());
        app.tools.shown = text;
    }
}

fn set_note(app: &App, cx: &mut Cx, text: &str) {
    if let Some(mut note) = cx.get_mut(app.tools.note) {
        note.set_text(text.to_owned());
        note.set_is_visible(true);
    }
}

/// Every frame: the open view follows the CPC (memory and code change as it runs).
pub fn tick(app: &mut App, cx: &mut Cx) {
    if app.tools.view == Some(View::Memory) {
        hex_tick(app, cx);
    } else if let Some(text) = body_text(app) {
        set_body(app, cx, text);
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
    let bytes: Vec<u8> = (0..crate::hexedit::ROWS * 16).map(|i| app.driver.peek(start.wrapping_add(i))).collect();
    let changed = bytes != g.bytes;
    if changed {
        g.bytes = bytes;
    }
    let description = g.describe();
    if changed {
        grid.mark(Dirty::DRAW);
    }
    grid.set_accessibility_label(description);
    drop(grid);
    if start != app.tools.grid_start {
        app.tools.grid_start = start;
        app.tools.address = start;
        if let Some(mut field) = cx.get_mut(app.tools.address_field) {
            field.set_text(format!("&{start:04X}"));
        }
    }
}

/// Freeze on or off: the CPC stops where it is, the sound with it; keys held let go.
pub fn set_frozen(app: &mut App, cx: &mut Cx, frozen: bool) {
    app.release_all();
    app.tools.frozen = frozen;
    app.pending_us = 0.0;
    app.apply_paused();
    if let Some(mut badge) = cx.get_mut(app.tools.badge) {
        badge.set_is_visible(frozen);
    }
    if let Some(mut button) = cx.get_mut(app.tools.freeze_button) {
        button.set_text(freeze_text(frozen));
    }
    // The code view goes to where the CPC stopped.
    if frozen && app.tools.view == Some(View::Code) {
        let pc = program_counter(app);
        show_address(app, cx, pc);
    }
}

fn freeze_text(frozen: bool) -> &'static str {
    if frozen { "Resume (F8)" } else { "Freeze (F8)" }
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
        .children(SkiaLabel::new("Frozen · F8 resumes").font_size(13).text_color(Color::new(TEXT)))
        .assign(&mut app.tools.badge)
}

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

fn field(text: String, label: &str, width: f32) -> Build<SkiaEditor> {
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

fn caption(text: &str) -> Build<SkiaLabel> {
    SkiaLabel::new(text).font_size(13).text_color(Color::new(MUTED)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION)
}

/// The address field of the memory and code views: the view follows what is typed.
fn address_row(app: &mut App, extra: Option<Build<SkiaButton>>) -> Build<SkiaLayout> {
    let mut row: Vec<Detached> = vec![
        Detached::from(caption("Address")),
        Detached::from(field(format!("&{:04X}", app.tools.address), "Address, in hex", 90.0).on_text_changed(|_me, app: &mut App, cx, text| {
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
    let mut shell = shell.titles(ROUTES.iter().map(|(_, route, title)| (*route, *title)));
    for (view, route, _) in ROUTES {
        shell = shell.route(route, move |app: &mut App, _| page(app, view));
    }
    shell
}

/// Shows the screen of `view`, in place of another tool's.
pub fn open(app: &mut App, cx: &mut Cx, view: View) {
    let address = if view == View::Code { program_counter(app) } else { app.tools.address };
    if app.tools.view == Some(view) {
        show_address(app, cx, address);
        return;
    }
    app.tools.address = address;
    if app.tools.view.is_some() {
        cx.pop_to_root(app.shell);
    }
    let route = ROUTES.iter().find(|(v, ..)| *v == view).map_or("", |(_, route, _)| route);
    cx.go_to(app.shell, route, true);
    // The keyboard leaves the CPC while a tool shows (Escape goes back, not the CPC's ESC); the
    // hex editor takes it, to type at once.
    cx.focus(None::<ControlId>);
    if view == View::Memory {
        cx.postpone_before_draw(|app: &mut App, cx| cx.focus(Some(app.tools.grid)));
    }
}

/// The shell's route changed: back on the CPC, it takes the keyboard again.
pub fn route_changed(app: &mut App, cx: &mut Cx, route: &str) {
    if route.is_empty() {
        app.tools.view = None;
        cx.focus(Some(app.screen));
    }
}

/// Escape that nothing else took, on a tool screen: back to the CPC.
pub fn escape(app: &mut App, event: &KeyEvent, cx: &mut Cx) -> bool {
    let back = event.kind == KeyKind::Down && event.key == "Escape" && !event.handled && app.tools.view.is_some();
    if back {
        cx.go_back(app.shell, true);
    }
    back
}

/// The screen of `view`, built by the shell when it is navigated to.
fn page(app: &mut App, view: View) -> Build<SkiaScroll> {
    app.tools.view = Some(view);
    let title = ROUTES.iter().find(|(v, ..)| *v == view).map_or("", |(_, _, title)| title);
    let hint = match view {
        View::Memory => "Click a byte or use the arrows, then type hex digits to change it; Tab switches to the text. Changed bytes show in blue.",
        View::Code => "Z80 code from the address. > marks where the CPC stands while frozen. The mouse wheel scrolls.",
        View::Listing => "The program in memory, protected or not.",
    };
    let text = match view {
        View::Listing => listing_text(app),
        _ => body_text(app).unwrap_or_default(),
    };
    app.tools.shown = text.clone();
    let body = SkiaLabel::new(text)
        .font_family(MONO)
        .font_size(14)
        .line_height(1.25)
        .text_color(Color::new(TEXT))
        .fill_x()
        .accessibility_label(title)
        .assign(&mut app.tools.body);
    let mut rows: Vec<Detached> = vec![Detached::from(SkiaRow::new().spacing(12).fill_x().children((
        SkiaLabel::new(hint).font_size(13).text_color(Color::new(MUTED)).vertical_options(LayoutOptions::Center),
        button(freeze_text(app.tools.frozen), "Stops the CPC where it is, or lets it go on", |app: &mut App, cx| {
            let frozen = !app.tools.frozen;
            set_frozen(app, cx, frozen);
        })
        .horizontal_options(LayoutOptions::End)
        .assign(&mut app.tools.freeze_button),
    )))];
    match view {
        View::Memory => {
            rows.push(Detached::from(address_row(app, None)));
            app.tools.grid_start = app.tools.address;
            rows.push(Detached::from(HexGrid::new(app.tools.address).assign(&mut app.tools.grid)));
        }
        View::Code => {
            rows.push(Detached::from(address_row(
                app,
                Some(button("PC", "Shows the code where the CPC stands", |app: &mut App, cx| {
                    let pc = program_counter(app);
                    show_address(app, cx, pc);
                })),
            )));
            rows.push(Detached::from(body.consume_gestures(|_me, app: &mut App, cx, g| scroll(app, cx, g))));
        }
        View::Listing => {
            rows.push(Detached::from(SkiaRow::new().spacing(8).children((
                button("Copy", "Puts the listing on the clipboard", |app: &mut App, cx| {
                    cx.set_clipboard(app.tools.shown.clone());
                    set_note(app, cx, "Copied.");
                }),
                button("Refresh", "Reads the program again", |app: &mut App, cx| {
                    let text = listing_text(app);
                    set_body(app, cx, text);
                }),
            ))));
            rows.push(Detached::from(body));
        }
    }
    rows.push(Detached::from(SkiaLabel::new("").font_size(13).text_color(Color::new(ACCENT)).fill_x().is_visible(false).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.tools.note)));
    SkiaScroll::new()
        .fill()
        .background_color(Color::new(PAGE))
        .content(SkiaStack::new().spacing(14).padding((24, 20)).fill_x().maximum_width_request(820).children(rows))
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

    /// Runs line `item` of the Tools menu: 0 Freeze, 1 Hex editor, 2 Disassemble, 3 Listing.
    fn act(h: &mut drawnui::testing::Headless<App>, item: usize) {
        click(h, h.ui.state.menu.titles[crate::menu::TOOLS_MENU]);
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
        act(&mut h, 3);
        shot(&mut h, "tools_listing");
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
        act(&mut h, 1);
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

        // Another tool from the menu takes the screen's place.
        act(&mut h, 2);
        assert!(h.ui.state.tools.view == Some(View::Code));
        assert!(h.ui.state.tools.shown.starts_with('>'), "{}", h.ui.state.tools.shown);
        shot(&mut h, "tools_code");

        act(&mut h, 0);
        assert!(!shown(&h, h.ui.state.tools.badge));
        // The CPC runs on under a tool screen.
        run_ms(&mut h, 200.0);
        assert_ne!(format!("{:?}", h.ui.state.driver.debug_view().master_clock), clock);
        // Escape: back to the CPC, which has the keyboard again.
        crate::tests::key(&mut h, "Escape");
        run_ms(&mut h, 400.0);
        assert!(h.ui.state.tools.view.is_none(), "Escape did not go back to the CPC");
        assert_eq!(h.ui.focused(), Some(ControlId::from(h.ui.state.screen)));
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
