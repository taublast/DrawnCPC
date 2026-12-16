//! The debugger screens of the Tools menu: the CPU (registers, flags, stepping and the list of
//! every breakpoint) and the chips around it (the CRTC, the Gate Array with its palette, the disk
//! controller), each with the breakpoints of its own kind. They read drawncpc-core's debug views; a
//! breakpoint that hits freezes the CPC where it stopped.

use crate::i18n::{n_, tr, trf};
use std::collections::HashMap;

use drawnui::Detached;
use drawnui::prelude::*;
use drawncpc_core::constants::HARDWARE_COLORS;
use drawncpc_core::debug::breakpoint::{AnyBreakpoint, Breakpoint, BreakpointId};
use drawncpc_core::debug::view::{CpuDebugView, CrtcDebugView, FdcDebugView, GateArrayDebugView};
use drawncpc_core::system::bus::crtc::Register as CrtcRegister;
use drawncpc_core::system::bus::fdc::{Phase as FdcPhase, Register as FdcRegister};
use drawncpc_core::system::cpu::{Register8, Register16};
use drawncpc_core::system::instruction::InterruptMode;

use crate::App;
use crate::tools::{self, GAP, MONO, View, button, caption, field, parse_hex, set_note};

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const EDGE: u32 = 0xFF3B4256;

/// The CRTC's registers by number, as its data sheet names them.
const CRTC_NAMES: [&str; 18] = [
    "Horizontal total",
    "Horizontal displayed",
    "Horizontal sync position",
    "Sync widths",
    "Vertical total",
    "Vertical total adjust",
    "Vertical displayed",
    "Vertical sync position",
    "Interlace and skew",
    "Maximum raster address",
    "Cursor start raster",
    "Cursor end raster",
    "Display start high",
    "Display start low",
    "Cursor address high",
    "Cursor address low",
    "Light pen high",
    "Light pen low",
];

#[derive(Default)]
pub struct Debugger {
    /// The screen's values (registers, counters, state).
    values: Handle<SkiaLabel>,
    values_shown: String,
    status: Handle<SkiaLabel>,
    status_shown: String,
    /// The breakpoint list, and what it shows now (rebuilt when that changes).
    list: Handle<SkiaLayout>,
    list_shown: Option<String>,
    /// The Gate Array's palette swatches and the hardware colors they show.
    swatches: Vec<Handle<SkiaShape>>,
    swatches_shown: Vec<u8>,
    /// What the form fields hold, by field.
    inputs: HashMap<&'static str, String>,
    /// What stopped the CPC last, until it runs again.
    pub stopped: Option<String>,
    /// The flag buttons and the F they show.
    flags: Vec<Handle<SkiaButton>>,
    flags_shown: Option<u8>,
}

impl Debugger {
    /// The window was built again: every part is shown anew.
    pub fn forget_shown(&mut self) {
        self.list_shown = None;
        self.flags_shown = None;
    }
}

/// Which breakpoints a screen lists: the debugger all of them, a chip screen its own.
fn belongs(view: View, breakpoint: &AnyBreakpoint) -> bool {
    use AnyBreakpoint::*;
    match view {
        View::Cpu => true,
        View::Crtc => matches!(breakpoint, CrtcRegisterWrite(_) | CrtcCounters(_) | CrtcAddress(_) | CrtcHorizontalSync(_) | CrtcVerticalSync(_) | CrtcDisplayEnable(_)),
        View::GateArray => matches!(breakpoint, GateArrayScreenMode(_) | GateArrayPenColor(_) | GateArrayInterrupt(_)),
        View::Fdc => matches!(breakpoint, FdcRegister(_) | FdcPhase(_)),
        _ => false,
    }
}

/// A breakpoint as people read it: CPC hex (&) in place of 0x.
fn describe(breakpoint: &AnyBreakpoint) -> String {
    breakpoint.to_string().replace("0x", "&")
}

/// The breakpoints the user set (the one-shot ones of a step left out), oldest first.
fn user_breakpoints(app: &mut App, view: View) -> Vec<(BreakpointId, String, bool)> {
    let mut list: Vec<(BreakpointId, String, bool)> = app
        .driver
        .breakpoint_manager()
        .breakpoints_iter()
        .filter(|(_, b)| !b.one_shot() && belongs(view, b))
        .map(|(id, b)| (*id, describe(b), b.enabled()))
        .collect();
    let order = |id: &BreakpointId| {
        let text = format!("{id:?}");
        (text.len(), text)
    };
    list.sort_by_key(|(id, ..)| order(id));
    list
}

fn yes(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Spaces that hold in a label (it folds runs of plain spaces).
fn columns(text: String) -> String {
    text.replace(' ', &GAP.to_string())
}

fn cpu_text(v: &CpuDebugView) -> String {
    let pair = |h: u8, l: u8| u16::from_be_bytes([h, l]);
    let mode = match v.interrupt_mode {
        InterruptMode::Mode0 => 0,
        InterruptMode::Mode1 => 1,
        InterruptMode::Mode2 => 2,
    };
    columns(format!(
        "AF  {:04X}    AF' {:04X}    IX  {:04X}    SP  {:04X}\n\
         BC  {:04X}    BC' {:04X}    IY  {:04X}    PC  {:04X}\n\
         DE  {:04X}    DE' {:04X}    I   {:02X}      IM  {mode}\n\
         HL  {:04X}    HL' {:04X}    R   {:02X}      IFF {}/{}\n\
         \n\
         Halted {}    Interrupt asked {}",
        pair(v.register_a, v.register_f),
        pair(v.shadow_register_a, v.shadow_register_f),
        pair(v.register_ixh, v.register_ixl),
        v.register_sp,
        pair(v.register_b, v.register_c),
        pair(v.shadow_register_b, v.shadow_register_c),
        pair(v.register_iyh, v.register_iyl),
        v.register_pc,
        pair(v.register_d, v.register_e),
        pair(v.shadow_register_d, v.shadow_register_e),
        v.register_i,
        pair(v.register_h, v.register_l),
        pair(v.shadow_register_h, v.shadow_register_l),
        v.register_r,
        yes(v.iff1),
        yes(v.iff2),
        if v.halted { "yes" } else { "no" },
        if v.irq_received { "yes" } else { "no" },
    ))
}

fn crtc_text(v: &CrtcDebugView) -> String {
    let mut text: Vec<String> = CRTC_NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| format!("R{i:<2} {name:<25} &{:02X}  {:>3}", v.registers[i], v.registers[i]))
        .collect();
    text.push(String::new());
    text.push(format!("Selected  R{}", usize::from(v.selected_register)));
    text.push(format!("Counters  horizontal {}  character row {}  scan line {}", v.horizontal_counter, v.character_row_counter, v.scan_line_counter));
    text.push(format!("Screen    starts at &{:04X}, now at &{:04X}", v.display_start_address, v.current_address));
    text.push(format!("Signals   HSYNC {}  VSYNC {}  display {}", yes(v.hsync_active), yes(v.vsync_active), yes(v.display_enabled)));
    columns(text.join("\n"))
}

fn gate_array_text(v: &GateArrayDebugView) -> String {
    let requested = v.requested_screen_mode.map_or(String::new(), |m| format!(", mode {m} next frame"));
    columns(format!(
        "Screen mode  {}{requested}\nSignals      HSYNC {}  VSYNC {}  HSYNCs since VSYNC {}\nInterrupts   counter {}  held {}\nSelected pen {}",
        v.current_screen_mode,
        yes(v.hsync_active),
        yes(v.vsync_active),
        v.hsyncs_since_last_vsync,
        v.interrupt_counter,
        if v.hold_interrupt { "yes" } else { "no" },
        if v.selected_pen == 16 { "border".to_owned() } else { v.selected_pen.to_string() },
    ))
}

fn hex_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "none".into();
    }
    let shown: Vec<String> = bytes.iter().take(32).map(|b| format!("{b:02X}")).collect();
    let more = if bytes.len() > 32 { format!(" … ({} bytes)", bytes.len()) } else { String::new() };
    format!("{}{more}", shown.join(" "))
}

fn fdc_text(v: &FdcDebugView) -> String {
    let track = |t: Option<usize>| t.map_or("no disk".to_owned(), |t| format!("track {t}"));
    // Main status: request for master, direction, execution, busy, drives seeking.
    let msr = v.main_status_register;
    let bits: String = ["RQM", "DIO", "EXM", "CB", "D3", "D2", "D1", "D0"]
        .iter()
        .enumerate()
        .filter(|(i, _)| msr & (0x80 >> i) != 0)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join(" ");
    let command = v.current_command.as_ref().map_or("none".to_owned(), |c| format!("{c:?}"));
    let result = v.current_result.as_ref().map_or("none".to_owned(), |r| format!("{r:?}"));
    format!(
        "Phase {}    Motors {}    Drive A {}    Drive B {}\nMain status &{msr:02X} {bits}\n\nCommand  {command}\nResult   {result}\n\nCommand bytes  {}\nData bytes     {}\nResult bytes   {}",
        v.phase,
        yes(v.motors_on),
        track(v.drive_a_track),
        track(v.drive_b_track),
        hex_bytes(&v.command_buffer),
        hex_bytes(&v.data_buffer),
        hex_bytes(&v.result_buffer),
    )
    .replace("  ", &format!("{GAP}{GAP}"))
}

fn values_text(app: &mut App, view: View) -> Option<String> {
    let v = app.driver.debug_view();
    Some(match view {
        View::Cpu => cpu_text(&v.cpu),
        View::Crtc => crtc_text(&v.crtc),
        View::GateArray => gate_array_text(&v.gate_array),
        View::Fdc => fdc_text(&v.fdc),
        _ => return None,
    })
}

fn status_text(app: &mut App) -> String {
    if !app.tools.frozen {
        return "The CPC is running.".into();
    }
    let pc = app.driver.debug_view().cpu.register_pc;
    match &app.debugger.stopped {
        Some(why) => trf("Stopped at {address}: {why}.", &[("address", &format!("&{pc:04X}")), ("why", why)]),
        None => trf("Frozen at {address}.", &[("address", &format!("&{pc:04X}"))]),
    }
}

/// Every frame on a debugger screen: values, status, the breakpoint list and the palette follow
/// the CPC.
pub fn tick(app: &mut App, cx: &mut Cx, view: View) {
    if let Some(text) = values_text(app, view)
        && text != app.debugger.values_shown
        && let Some(mut label) = cx.get_mut(app.debugger.values)
    {
        label.set_text(text.clone());
        app.debugger.values_shown = text;
    }
    let status = status_text(app);
    if status != app.debugger.status_shown
        && let Some(mut label) = cx.get_mut(app.debugger.status)
    {
        label.set_text(status.clone());
        app.debugger.status_shown = status;
    }
    let list = user_breakpoints(app, view);
    let shown: String = list.iter().map(|(id, text, on)| format!("{id:?}{on}{text};")).collect();
    if app.debugger.list_shown.as_ref() != Some(&shown) {
        app.debugger.list_shown = Some(shown);
        let parent = app.debugger.list;
        cx.clear_children(parent);
        if list.is_empty() {
            cx.add_child(parent, caption(tr("None yet.")));
        }
        for (id, text, on) in list {
            cx.add_child(parent, breakpoint_row(id, text, on));
        }
    }
    if view == View::Cpu {
        let f = app.driver.debug_view().cpu.register_f;
        if app.debugger.flags_shown != Some(f) {
            app.debugger.flags_shown = Some(f);
            for ((bit, ..), handle) in FLAGS.iter().zip(app.debugger.flags.clone()) {
                let on = f & bit != 0;
                if let Some(mut b) = cx.get_mut(handle) {
                    b.set_background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }));
                    b.set_stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT });
                    b.set_accessibility_is_pressed(Some(on));
                }
            }
        }
    }
    if view == View::GateArray {
        let pens = app.driver.debug_view().gate_array.pen_colors.clone();
        if pens != app.debugger.swatches_shown {
            for (swatch, color) in app.debugger.swatches.iter().zip(&pens) {
                if let Some(mut s) = cx.get_mut(*swatch) {
                    s.set_background_color(hardware_color(*color));
                }
            }
            app.debugger.swatches_shown = pens;
        }
    }
}

fn hardware_color(index: u8) -> Color {
    let [r, g, b, _] = HARDWARE_COLORS[index as usize & 31];
    Color::from_rgb(r, g, b)
}

fn breakpoint_row(id: BreakpointId, text: String, on: bool) -> Build<SkiaLayout> {
    SkiaRow::new().spacing(8).fill_x().children((
        button(if on { tr("On") } else { tr("Off") }, tr("Switches the breakpoint on or off"), move |app: &mut App, _cx| {
            app.driver.breakpoint_manager().enable_breakpoint(id, !on);
        })
        .width_request(52)
        .accessibility_label(format!("{text}: {}", if on { tr("on") } else { tr("off") })),
        tools::page_text(text.clone())
            .font_family(MONO)
            .font_size(13)
            .text_color(Color::new(if on { TEXT } else { MUTED }))
            .vertical_options(LayoutOptions::Center),
        button(tr("Remove"), tr("Removes the breakpoint"), move |app: &mut App, _cx| {
            app.driver.breakpoint_manager().remove_breakpoint(id);
        })
        .accessibility_label(trf("Remove {name}", &[("name", &text)]))
        .horizontal_options(LayoutOptions::End),
    ))
}

/// A form field kept in `inputs` under `key`.
fn input(app: &App, key: &'static str, label: &str, placeholder: &str, width: f32) -> Build<SkiaEditor> {
    field(app.debugger.inputs.get(key).cloned().unwrap_or_default(), label, width)
        .placeholder_text(placeholder)
        .on_text_changed(move |_me, app: &mut App, _cx, text| {
            app.debugger.inputs.insert(key, text.to_owned());
        })
}

fn text_of(app: &App, key: &str) -> String {
    app.debugger.inputs.get(key).cloned().unwrap_or_default()
}

/// An optional number: empty = any; hex with &, #, $ or 0x, decimal otherwise. `None`: not a
/// number.
fn optional(text: &str, hex: bool) -> Option<Option<u32>> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("any") {
        return Some(None);
    }
    let prefixed = text.starts_with(['&', '#', '$']) || text.to_ascii_lowercase().starts_with("0x");
    let value = if hex || prefixed { parse_hex(text) } else { text.parse().ok() };
    value.map(Some)
}

fn add(app: &mut App, cx: &mut Cx, breakpoint: Option<AnyBreakpoint>, error: &str) {
    match breakpoint {
        Some(b) => {
            let text = describe(&b);
            app.driver.breakpoint_manager().add_breakpoint(b);
            set_note(app, cx, &trf("Stops on {name}.", &[("name", &text)]));
        }
        None => set_note(app, cx, error),
    }
}

/// A Z80 register as people write it: A, HL, PC, BC' (the shadow set).
#[derive(Clone, Copy)]
enum Reg {
    Byte(Register8),
    Pair(Register16),
    Shadow(Register16),
}

fn parse_register(name: &str) -> Option<Reg> {
    let name = name.trim().to_ascii_uppercase();
    let pair = |n: &str| match n {
        "AF" => Some(Register16::AF),
        "BC" => Some(Register16::BC),
        "DE" => Some(Register16::DE),
        "HL" => Some(Register16::HL),
        "IX" => Some(Register16::IX),
        "IY" => Some(Register16::IY),
        "SP" => Some(Register16::SP),
        "PC" => Some(Register16::PC),
        _ => None,
    };
    if let Some(base) = name.strip_suffix('\'') {
        return pair(base).filter(|r| matches!(r, Register16::AF | Register16::BC | Register16::DE | Register16::HL)).map(Reg::Shadow);
    }
    if let Some(register) = pair(&name) {
        return Some(Reg::Pair(register));
    }
    Some(Reg::Byte(match name.as_str() {
        "A" => Register8::A,
        "F" => Register8::F,
        "B" => Register8::B,
        "C" => Register8::C,
        "D" => Register8::D,
        "E" => Register8::E,
        "H" => Register8::H,
        "L" => Register8::L,
        "I" => Register8::I,
        "R" => Register8::R,
        "IXH" => Register8::IXH,
        "IXL" => Register8::IXL,
        "IYH" => Register8::IYH,
        "IYL" => Register8::IYL,
        _ => return None,
    }))
}

/// A register breakpoint: the register written, with `value` when given.
fn register_breakpoint(name: &str, value: Option<u32>) -> Option<AnyBreakpoint> {
    Some(match parse_register(name)? {
        Reg::Byte(r) => AnyBreakpoint::cpu_register8_breakpoint(r, value.map(u8::try_from).transpose().ok()?),
        Reg::Pair(r) => AnyBreakpoint::cpu_register16_breakpoint(r, value.map(u16::try_from).transpose().ok()?),
        Reg::Shadow(r) => AnyBreakpoint::cpu_shadow_register16_breakpoint(r, value.map(u16::try_from).transpose().ok()?),
    })
}

/// Sets register `name` to `value` (hex): false when either is not right.
fn set_register(app: &mut App, name: &str, value: &str) -> bool {
    let (Some(register), Some(value)) = (parse_register(name), parse_hex(value)) else { return false };
    match register {
        Reg::Byte(r) => match u8::try_from(value) {
            Ok(v) => app.driver.set_register8(r, v),
            Err(_) => return false,
        },
        Reg::Pair(r) => match u16::try_from(value) {
            Ok(v) => app.driver.set_register16(r, v),
            Err(_) => return false,
        },
        Reg::Shadow(r) => match u16::try_from(value) {
            Ok(v) => app.driver.set_shadow_register16(r, v),
            Err(_) => return false,
        },
    }
    true
}

/// The flags one can switch: their bit in F and name.
const FLAGS: [(u8, &str, &str); 6] = [(0x80, "S", n_("Sign")), (0x40, "Z", n_("Zero")), (0x10, "H", n_("Half carry")), (0x04, "P/V", n_("Parity / overflow")), (0x02, "N", n_("Subtract")), (0x01, "C", n_("Carry"))];

/// The flag buttons, lit for the flags set in F.
fn flag_buttons(app: &mut App) -> Build<SkiaLayout> {
    let f = app.driver.debug_view().cpu.register_f;
    app.debugger.flags = vec![Handle::default(); FLAGS.len()];
    app.debugger.flags_shown = Some(f);
    let mut children: Vec<Detached> = vec![caption(tr("Flags")).into()];
    for ((bit, name, long), handle) in FLAGS.iter().zip(app.debugger.flags.iter_mut()) {
        let (bit, on) = (*bit, f & *bit != 0);
        children.push(
            SkiaButton::new(*name)
                .font_size(13)
                .font_family(MONO)
                .text_color(Color::new(TEXT))
                .background_color(Color::new(if on { tools::SELECTED } else { tools::BUTTON }))
                .stroke_color(if on { Color::new(tools::ACCENT) } else { Color::TRANSPARENT })
                .stroke_width(1)
                .corner_radius(6)
                .height_request(30)
                .padding((4, 0))
                .width_request(60)
                .accessibility_role(Aria::SWITCH)
                .accessibility_label(trf("{name} flag", &[("name", tr(long))]))
                .accessibility_is_pressed(Some(on))
                .tooltip(trf("{name}: click to switch", &[("name", tr(long))]))
                .on_hovered(move |me, app: &mut App, _cx, hover| {
                    let on = app.debugger.flags_shown.is_some_and(|f| f & bit != 0);
                    me.set_background_color(Color::new(if on { tools::SELECTED } else if hover { crate::menu::BUTTON_HOVER } else { tools::BUTTON }));
                })
                .on_tapped(move |_me, app: &mut App, _cx| {
                    let f = app.driver.debug_view().cpu.register_f;
                    app.driver.set_register8(Register8::F, f ^ bit);
                })
                .assign(handle)
                .into(),
        );
    }
    row(children)
}

/// A PC breakpoint at `address` (the CPC stops before running the instruction there): added,
/// or removed when there is one. For a click on a line of the disassembly.
pub fn toggle_pc_breakpoint(app: &mut App, address: u16) {
    let manager = app.driver.breakpoint_manager();
    let existing = manager
        .breakpoints_iter()
        .find(|(_, b)| matches!(b, AnyBreakpoint::CpuRegister16(bp) if bp.register == Register16::PC && bp.value == Some(address) && !bp.one_shot()))
        .map(|(id, _)| *id);
    match existing {
        Some(id) => {
            manager.remove_breakpoint(id);
        }
        None => {
            manager.add_breakpoint(AnyBreakpoint::pc_breakpoint(address));
        }
    }
}

/// The addresses with a PC breakpoint switched on.
pub fn pc_breakpoints(app: &mut App) -> Vec<u16> {
    app.driver
        .breakpoint_manager()
        .breakpoints_iter()
        .filter_map(|(_, b)| match b {
            AnyBreakpoint::CpuRegister16(bp) if bp.register == Register16::PC && !bp.one_shot() && bp.enabled() => bp.value,
            _ => None,
        })
        .collect()
}

#[derive(Clone, Copy)]
pub enum Step {
    Into,
    Over,
    Out,
}

/// One instruction (Into), past a CALL (Over), or out of the routine (Out): the CPC runs until
/// the step's one-shot breakpoint stops it.
pub fn step(app: &mut App, cx: &mut Cx, step: Step) {
    let breakpoint = match step {
        Step::Into => AnyBreakpoint::step_into(),
        Step::Over => AnyBreakpoint::step_over(),
        Step::Out => AnyBreakpoint::step_out(),
    };
    app.driver.breakpoint_manager().add_breakpoint(breakpoint);
    tools::set_frozen(app, cx, false);
}

/// A breakpoint stopped the CPC in this frame: it freezes, and says why.
pub fn stopped(app: &mut App, cx: &mut Cx) {
    let hits: Vec<String> = app
        .driver
        .breakpoint_manager()
        .breakpoints_iter()
        .filter(|(_, b)| b.triggered().is_some() && !b.one_shot())
        .map(|(_, b)| describe(b))
        .collect();
    let why = if hits.is_empty() { tr("step done").to_owned() } else { trf("breakpoint {names}", &[("names", &hits.join(", "))]) };
    tools::set_frozen(app, cx, true);
    app.debugger.stopped = Some(why);
    tools::badge_text(app, cx);
}

fn section(title: &str) -> Build<SkiaLabel> {
    tools::page_text(title).font_size(15).text_color(Color::new(TEXT)).margin((0, 8, 0, 0)).accessibility_role(Aria::HEADING)
}

/// Wraps in a narrow panel instead of running past its edge.
fn row(children: Vec<Detached>) -> Build<SkiaLayout> {
    SkiaWrap::new().spacing(8).fill_x().children(children)
}

/// The rows of a debugger screen: status and stepping, the values, the add forms, the list.
pub fn rows(app: &mut App, view: View) -> Vec<Detached> {
    app.debugger.values_shown = values_text(app, view).unwrap_or_default();
    app.debugger.status_shown = status_text(app);
    app.debugger.list_shown = None;
    app.debugger.swatches_shown.clear();
    app.debugger.flags_shown = None;
    let mut rows: Vec<Detached> = Vec::new();
    if view == View::Cpu {
        rows.push(
            row(vec![
                button(tr("Step into"), tr("Runs one instruction"), |app: &mut App, cx| step(app, cx, Step::Into)).into(),
                button(tr("Step over"), tr("Runs one instruction, a CALL with all of its routine"), |app: &mut App, cx| step(app, cx, Step::Over)).into(),
                button(tr("Step out"), tr("Runs until the routine returns"), |app: &mut App, cx| step(app, cx, Step::Out)).into(),
            ])
            .into(),
        );
    }
    rows.push(tools::page_text(app.debugger.status_shown.clone()).font_size(13).text_color(Color::new(tools::ACCENT)).accessibility_live(Aria::LIVE_POLITE).assign(&mut app.debugger.status).into());
    rows.push(tools::sideways(
        tools::page_text(app.debugger.values_shown.clone())
            .font_family(MONO)
            .font_size(14)
            .line_height(1.3)
            .text_color(Color::new(TEXT))
            .accessibility_label(match view {
                View::Cpu => tr("Registers"),
                View::Crtc => tr("CRTC registers and counters"),
                View::GateArray => tr("Gate Array state"),
                _ => tr("Disk controller state"),
            })
            .assign(&mut app.debugger.values),
    )
    .into());
    if view == View::Cpu {
        rows.push(flag_buttons(app).into());
        rows.push(
            row(vec![
                caption(tr("Set")).into(),
                input(app, "set_reg", tr("Register to set: A, HL, PC, BC' and so on"), "HL", 120.0).into(),
                input(app, "set_value", tr("New value, in hex"), "&4000", 90.0).into(),
                button(tr("Set"), tr("Puts the value in the register"), |app: &mut App, cx| {
                    let (name, value) = (text_of(app, "set_reg"), text_of(app, "set_value"));
                    if set_register(app, &name, &value) {
                        set_note(app, cx, &trf("{register} set to {value}.", &[("register", &name.trim().to_ascii_uppercase()), ("value", value.trim())]));
                    } else {
                        set_note(app, cx, tr("Type a register (A to L, I, R, IXH to IYL, AF to PC, AF' to HL') and a value in hex that fits it."));
                    }
                })
                .into(),
            ])
            .into(),
        );
    }
    if view == View::GateArray {
        rows.push(section(tr("Palette")).into());
        rows.push(palette(app).into());
    }
    rows.push(section(tr("Stop when")).into());
    rows.extend(forms(app, view));
    rows.push(section(if view == View::Cpu { tr("Breakpoints (all)") } else { tr("Breakpoints") }).into());
    rows.push(SkiaStack::new().spacing(6).fill_x().assign(&mut app.debugger.list).into());
    if view == View::Cpu {
        rows.push(
            button(tr("Remove all"), tr("Removes every breakpoint"), |app: &mut App, cx| {
                app.driver.breakpoint_manager().clear_all();
                set_note(app, cx, tr("All breakpoints removed."));
            })
            .horizontal_options(LayoutOptions::Start)
            .into(),
        );
    }
    rows
}

/// The 16 inks and the border, each a swatch over its number.
fn palette(app: &mut App) -> Build<SkiaLayout> {
    let pens = app.driver.debug_view().gate_array.pen_colors.clone();
    app.debugger.swatches = vec![Handle::default(); pens.len()];
    let swatches: Vec<Detached> = pens
        .iter()
        .enumerate()
        .zip(app.debugger.swatches.iter_mut())
        .map(|((i, color), handle)| {
            let name = if i == 16 { tr("Border").to_owned() } else { i.to_string() };
            SkiaStack::new()
                .spacing(4)
                .width_request(44)
                .children((
                    SkiaShape::new()
                        .width_request(30)
                        .height_request(30)
                        .horizontal_options(LayoutOptions::Center)
                        .corner_radius(6)
                        .stroke_color(Color::new(EDGE))
                        .stroke_width(1)
                        .background_color(hardware_color(*color))
                        .accessibility_label(trf("Pen {name}: hardware color {color}", &[("name", &name), ("color", &color.to_string())]))
                        .assign(handle),
                    SkiaLabel::new(name).font_size(11).text_color(Color::new(MUTED)).horizontal_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
                ))
                .into()
        })
        .collect();
    app.debugger.swatches_shown = pens;
    SkiaWrap::new().spacing(8).fill_x().children(swatches)
}

/// A button that adds a breakpoint built by `make` (or says what is wrong).
fn add_button(text: &str, hint: &str, make: impl Fn(&App) -> Option<AnyBreakpoint> + 'static, error: &'static str) -> Build<SkiaButton> {
    button(text, hint, move |app: &mut App, cx| {
        let breakpoint = make(app);
        add(app, cx, breakpoint, error);
    })
}

fn forms(app: &mut App, view: View) -> Vec<Detached> {
    let any = "any";
    match view {
        View::Cpu => vec![
            row(vec![
                caption(tr("Address")).into(),
                input(app, "pc", tr("Stop at this address, in hex"), "&4000", 90.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops before the instruction at the address runs"),
                    |app| Some(AnyBreakpoint::pc_breakpoint(parse_hex(&text_of(app, "pc")).filter(|a| *a <= 0xFFFF)? as u16)),
                    tr("Type an address in hex, as &4000."),
                )
                .into(),
            ])
            .into(),
            row(vec![
                caption(tr("Memory")).into(),
                input(app, "mem", tr("Memory address, in hex"), "&C000", 90.0).into(),
                input(app, "mem_value", tr("Value, in hex (empty: any)"), any, 70.0).into(),
                add_button(tr("Read"), tr("Stops when the CPU reads the address"), |app| memory(app, true, false), tr("Type an address in hex, and a value from &00 to &FF or nothing.")).into(),
                add_button(tr("Write"), tr("Stops when the CPU writes the address"), |app| memory(app, false, true), tr("Type an address in hex, and a value from &00 to &FF or nothing.")).into(),
                add_button(tr("Either"), tr("Stops when the CPU reads or writes the address"), |app| memory(app, true, true), tr("Type an address in hex, and a value from &00 to &FF or nothing.")).into(),
            ])
            .into(),
            row(vec![
                caption(tr("Register")).into(),
                input(app, "reg", tr("Register: A, HL, PC, BC' and so on"), "A, HL, BC'", 120.0).into(),
                input(app, "reg_value", tr("Value, in hex (empty: any write)"), any, 70.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops when the register is written (with the value, when given)"),
                    |app| register_breakpoint(&text_of(app, "reg"), optional(&text_of(app, "reg_value"), true)?),
                    tr("Type a register (A to L, I, R, IXH to IYL, AF to PC, AF' to HL') and a value in hex or nothing."),
                )
                .into(),
            ])
            .into(),
        ],
        View::Crtc => vec![
            row(vec![
                caption(tr("Register written")).into(),
                input(app, "crtc_reg", tr("Register number 0 to 17 (empty: any)"), "R12", 70.0).into(),
                input(app, "crtc_value", tr("Value (empty: any)"), any, 70.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops when a program writes the register"),
                    |app| {
                        let number = text_of(app, "crtc_reg");
                        let register = match optional(number.trim().trim_start_matches(['R', 'r']), false)? {
                            Some(n) if n < 18 => Some(CrtcRegister::try_from(n as usize).ok()?),
                            Some(_) => return None,
                            None => None,
                        };
                        let value = optional(&text_of(app, "crtc_value"), false)?.map(|v| u8::try_from(v).ok()).map_or(Some(None), |v| v.map(Some))?;
                        Some(AnyBreakpoint::crtc_register_write_breakpoint(register, value))
                    },
                    tr("Type a register from 0 to 17 and a value from 0 to 255, or leave them empty."),
                )
                .into(),
            ])
            .into(),
            row(vec![
                caption(tr("Counters")).into(),
                input(app, "crtc_row", tr("Character row (empty: any)"), tr("row"), 60.0).into(),
                input(app, "crtc_scan", tr("Scan line (empty: any)"), tr("line"), 60.0).into(),
                input(app, "crtc_h", tr("Horizontal counter (empty: any)"), tr("column"), 70.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops when the counters reach these values"),
                    |app| {
                        let byte = |key: &str| optional(&text_of(app, key), false).and_then(|v| v.map(|v| u8::try_from(v).ok()).map_or(Some(None), |v| v.map(Some)));
                        Some(AnyBreakpoint::crtc_counters_breakpoint(byte("crtc_row")?, byte("crtc_scan")?, byte("crtc_h")?))
                    },
                    tr("Type numbers from 0 to 255, or leave them empty."),
                )
                .into(),
            ])
            .into(),
            row(vec![
                caption(tr("Screen address")).into(),
                input(app, "crtc_addr", tr("Address the CRTC reads, in hex"), "&3000", 90.0).into(),
                add_button(tr("Add"), tr("Stops when the CRTC reaches the address"), |app| Some(AnyBreakpoint::crtc_address_breakpoint(Some(parse_hex(&text_of(app, "crtc_addr"))? as usize))), tr("Type an address in hex, as &3000.")).into(),
            ])
            .into(),
            row(vec![
                add_button(tr("HSYNC starts"), tr("Stops when horizontal sync starts"), |_| Some(AnyBreakpoint::crtc_horizontal_sync_breakpoint(true, false)), "").into(),
                add_button(tr("VSYNC starts"), tr("Stops when vertical sync starts (each frame)"), |_| Some(AnyBreakpoint::crtc_vertical_sync_breakpoint(true, false)), "").into(),
                add_button(tr("Display starts"), tr("Stops when the visible picture starts"), |_| Some(AnyBreakpoint::crtc_dispaly_enable_breakpoint(true, false)), "").into(),
                add_button(tr("Display ends"), tr("Stops when the visible picture ends"), |_| Some(AnyBreakpoint::crtc_dispaly_enable_breakpoint(false, true)), "").into(),
            ])
            .into(),
        ],
        View::GateArray => vec![
            row(vec![
                caption(tr("Screen mode")).into(),
                input(app, "ga_mode", tr("Mode 0, 1 or 2 (empty: any change)"), any, 60.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops when the screen mode changes"),
                    |app| {
                        let mode = optional(&text_of(app, "ga_mode"), false)?;
                        let mode = match mode {
                            Some(m) if m <= 3 => Some(m as u8),
                            Some(_) => return None,
                            None => None,
                        };
                        Some(AnyBreakpoint::gate_array_screen_mode_breakpoint(mode, true))
                    },
                    tr("Type a mode from 0 to 2, or leave it empty."),
                )
                .into(),
            ])
            .into(),
            row(vec![
                caption(tr("Ink set")).into(),
                input(app, "ga_pen", tr("Pen 0 to 15, 16 the border (empty: any)"), tr("pen"), 60.0).into(),
                input(app, "ga_color", tr("Hardware color 0 to 31 (empty: any)"), tr("color"), 60.0).into(),
                add_button(
                    tr("Add"),
                    tr("Stops when a pen gets a color"),
                    |app| {
                        let pen = match optional(&text_of(app, "ga_pen"), false)? {
                            Some(p) if p <= 16 => Some(p as usize),
                            Some(_) => return None,
                            None => None,
                        };
                        let color = match optional(&text_of(app, "ga_color"), false)? {
                            Some(c) if c <= 31 => Some(c as u8),
                            Some(_) => return None,
                            None => None,
                        };
                        Some(AnyBreakpoint::gate_array_pen_color_breakpoint(pen, color))
                    },
                    tr("Type a pen from 0 to 16 and a color from 0 to 31, or leave them empty."),
                )
                .into(),
            ])
            .into(),
            row(vec![add_button(tr("Interrupt"), tr("Stops when the Gate Array asks for an interrupt (300 a second)"), |_| Some(AnyBreakpoint::gate_array_interrupt_breakpoint()), "").into()]).into(),
        ],
        View::Fdc => vec![
            row(vec![
                caption(tr("Phase starts")).into(),
                add_button(tr("Command"), tr("Stops when the controller starts taking a command"), |_| Some(AnyBreakpoint::fdc_phase_breakpoint(Some(FdcPhase::Command), true, false)), "").into(),
                add_button(tr("Execution"), tr("Stops when the controller starts running a command"), |_| Some(AnyBreakpoint::fdc_phase_breakpoint(Some(FdcPhase::Execution), true, false)), "").into(),
                add_button(tr("Result"), tr("Stops when the controller starts giving a result"), |_| Some(AnyBreakpoint::fdc_phase_breakpoint(Some(FdcPhase::Result), true, false)), "").into(),
            ])
            .into(),
            row(vec![
                caption(tr("Register")).into(),
                add_button(tr("Status read"), tr("Stops when a program reads the main status"), |_| Some(AnyBreakpoint::fdc_register_breakpoint(Some(FdcRegister::MainStatus), None, true, false)), "").into(),
                add_button(tr("Data read"), tr("Stops when a program reads a data byte"), |_| Some(AnyBreakpoint::fdc_register_breakpoint(Some(FdcRegister::Data), None, true, false)), "").into(),
                add_button(tr("Data write"), tr("Stops when a program writes a data byte"), |_| Some(AnyBreakpoint::fdc_register_breakpoint(Some(FdcRegister::Data), None, false, true)), "").into(),
                add_button(tr("Motor write"), tr("Stops when a program switches the motor"), |_| Some(AnyBreakpoint::fdc_register_breakpoint(Some(FdcRegister::MotorControl), None, false, true)), "").into(),
            ])
            .into(),
        ],
        _ => Vec::new(),
    }
}

fn memory(app: &App, read: bool, write: bool) -> Option<AnyBreakpoint> {
    let address = parse_hex(&text_of(app, "mem")).filter(|a| *a <= 0xFFFF)? as u16;
    let value = match optional(&text_of(app, "mem_value"), true)? {
        Some(v) => Some(u8::try_from(v).ok()?),
        None => None,
    };
    Some(AnyBreakpoint::memory_breakpoint(address, read, write, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{click, host, key, run_ms, shot};

    fn pc(h: &mut drawnui::testing::Headless<App>) -> u16 {
        h.ui.state.driver.debug_view().cpu.register_pc
    }

    /// Runs line `item` of the Tools menu: 0 Freeze, 1 Step into, 3 Step out, 4 Debugger, 5 Hex editor, 9 CRTC, 10 Gate Array, 11 Disk.
    fn open(h: &mut drawnui::testing::Headless<App>, item: usize) {
        click(h, h.ui.state.menu.titles[crate::menu::DEBUG_MENU]);
        click(h, h.ui.state.menu.items[item]);
        run_ms(h, 400.0);
    }

    #[test]
    fn a_breakpoint_stops_the_cpc_and_the_steps_move_on_from_it() {
        let mut h = host(1000, 900);
        open(&mut h, 4);
        // The firmware's interrupt entry runs 300 times a second.
        toggle_pc_breakpoint(&mut h.ui.state, 0x0038);
        run_ms(&mut h, 200.0);
        assert!(h.ui.state.tools.frozen, "the breakpoint did not stop the CPC");
        assert_eq!(pc(&mut h), 0x0038);
        assert!(h.ui.state.debugger.stopped.as_deref().is_some_and(|w| w.contains("&0038")), "{:?}", h.ui.state.debugger.stopped);
        assert!(h.ui.state.debugger.values_shown.contains("PC") && h.ui.state.debugger.values_shown.contains("0038"));
        shot(&mut h, "debugger_cpu");

        // Step into: one instruction on, frozen again.
        open(&mut h, 1);
        assert!(h.ui.state.tools.frozen);
        // &0038 holds JP &B941 (the interrupt entry in the RAM jumpblock): one step lands there.
        let rom = crate::OS_ROM;
        assert_eq!(rom[0x38], 0xC3);
        assert_eq!(pc(&mut h), u16::from_le_bytes([rom[0x39], rom[0x3A]]));

        // Step out: out of the interrupt routine, back in the program it interrupted.
        open(&mut h, 3);
        assert!(h.ui.state.tools.frozen, "step out did not stop");

        // The screen's Freeze button reads Resume while frozen, whatever froze it.
        let freeze = h.ui.state.tools.freeze_button;
        assert_eq!(h.ui.tree.find::<SkiaButton>(freeze).unwrap().p.text, "Resume");
        // A register set and a flag switched while frozen show at once.
        assert!(set_register(&mut h.ui.state, "hl", "&4321"));
        assert!(set_register(&mut h.ui.state, "bc'", "1234"));
        assert!(!set_register(&mut h.ui.state, "a", "&100"));
        let zero = h.ui.state.debugger.flags[1];
        let f = h.ui.state.driver.debug_view().cpu.register_f;
        click(&mut h, zero);
        run_ms(&mut h, 100.0);
        let v = h.ui.state.driver.debug_view().cpu.clone();
        assert_eq!(u16::from_be_bytes([v.register_h, v.register_l]), 0x4321);
        assert_eq!(u16::from_be_bytes([v.shadow_register_b, v.shadow_register_c]), 0x1234);
        assert_eq!(v.register_f, f ^ 0x40);
        assert!(h.ui.state.debugger.values_shown.replace(GAP, " ").contains("HL  4321"), "{}", h.ui.state.debugger.values_shown);

        // The breakpoint off and the CPC on again: it runs.
        toggle_pc_breakpoint(&mut h.ui.state, 0x0038);
        assert!(pc_breakpoints(&mut h.ui.state).is_empty());
        open(&mut h, 0);
        assert!(!h.ui.state.tools.frozen);
        assert!(h.ui.state.debugger.stopped.is_none());
    }

    #[test]
    fn the_chip_screens_show_their_state() {
        let mut h = host(1000, 900);
        for (item, has, name) in [(9, "Horizontal total", "debugger_crtc"), (10, "Screen mode", "debugger_gate_array"), (11, "Phase", "debugger_fdc")] {
            open(&mut h, item);
            assert!(h.ui.state.debugger.values_shown.replace(GAP, " ").contains(has), "{}", h.ui.state.debugger.values_shown);
            shot(&mut h, name);
            key(&mut h, "Escape");
            run_ms(&mut h, 300.0);
        }
        assert_eq!(h.ui.state.debugger.swatches.len(), 17, "16 inks and the border");
    }

    #[test]
    fn the_hex_editor_shows_the_roms_and_types_only_into_ram() {
        let mut h = host(1000, 900);
        open(&mut h, 5);
        let cpu = h.ui.state.tools.sources.iter().find(|(s, _)| *s == crate::tools::Source::Cpu).map(|(_, b)| *b).unwrap();
        click(&mut h, cpu);
        run_ms(&mut h, 100.0);
        // &0000 as the CPU reads it: the lower ROM's first bytes (LD BC,&7F89).
        let rom = crate::OS_ROM;
        let grid = h.ui.state.tools.grid;
        let bytes = h.ui.tree.find::<crate::hexedit::HexGrid>(grid).unwrap().bytes[..3].to_vec();
        assert_eq!(bytes, rom[..3]);
        let before = h.ui.state.driver.peek(0x0000);
        h.type_text("5A");
        run_ms(&mut h, 100.0);
        assert_eq!(h.ui.state.driver.peek(0x0000), before, "typing in a read-only view wrote RAM");
        run_ms(&mut h, 600.0);
        // The source shown is lit, the others not.
        for (source, b) in h.ui.state.tools.sources.clone() {
            let selected = source == crate::tools::Source::Cpu;
            let bg = h.ui.tree.base(b).and_then(|b| b.p.background_color);
            assert_eq!(bg == Some(Color::new(crate::tools::SELECTED)), selected, "source button look");
        }
        shot(&mut h, "debugger_hex_rom");
    }

    #[test]
    fn registers_and_values_read_as_people_type_them() {
        assert!(matches!(register_breakpoint("hl", Some(0x4000)), Some(AnyBreakpoint::CpuRegister16(_))));
        assert!(matches!(register_breakpoint("a", None), Some(AnyBreakpoint::CpuRegister8(_))));
        assert!(matches!(register_breakpoint("BC'", Some(1)), Some(AnyBreakpoint::CpuShadowRegister16(_))));
        assert!(register_breakpoint("A", Some(0x100)).is_none());
        assert!(register_breakpoint("Q", None).is_none());
        assert_eq!(optional("", false), Some(None));
        assert_eq!(optional("12", false), Some(Some(12)));
        assert_eq!(optional("&12", false), Some(Some(0x12)));
        assert_eq!(optional("12", true), Some(Some(0x12)));
        assert_eq!(optional("x", false), None);
    }
}
