//! The CRTC, one model per chip the CPC was sold with: type 0 (Hitachi HD6845S, UMC UM6845),
//! type 1 (UMC UM6845R), type 2 (Motorola MC6845) and type 4 (the AMS40226 and the Plus ASIC; type
//! 3 behaves as 4). Each chip is counted as it counts: a register is compared with its counter at
//! given moments, never latched, so a register written during a line or a frame acts at once
//! where that chip would see it ("rupture", overscan, line tricks). `Core` holds what the chips
//! share (registers, counters, outputs); when each counter moves and what each compare does lives
//! in the chip's own file.
//!
//! Technical information sourced from the "Amstrad CPC CRTC Compendium" by Longshot (CC BY-NC-ND).

use std::fmt;

use num_enum::{IntoPrimitive, TryFromPrimitive};
use serde::{Deserialize, Serialize};

use crate::debug::event::CrtcDebugEvent;
use crate::debug::view::CrtcDebugView;
use crate::debug::{emit_event, DebugSource, Snapshottable};
use crate::system::clock::MasterClockTick;

mod type0;
mod type1;
mod type2;
mod type4;

pub use type0::Crtc0;
pub use type1::Crtc1;
pub use type2::Crtc2;
pub use type4::Crtc4;

pub trait CrtController: Default {
    fn read_byte(&mut self, port: u16) -> u8;
    fn write_byte(&mut self, port: u16, value: u8);
    /// A write that comes at the start of the next character: an OUTI's on CRTC 0, 1 and 2,
    /// which lands after the character before it ends and before the new character's compares
    /// (CRTC Compendium 14.5.4: no R3.JIT with OUTI; R3 = 0 written so prevents the HSYNC).
    fn write_byte_early(&mut self, port: u16, value: u8) {
        self.write_byte(port, value)
    }
    fn step(&mut self, master_clock: MasterClockTick);
    fn read_address(&self) -> usize;
    fn read_display_enabled(&self) -> bool;
    fn read_horizontal_sync(&self) -> bool;
    fn read_vertical_sync(&self) -> bool;
    /// The character's second half is border although DISPEN is on (CRTC 0: the last character
    /// of a line that never reached R1, and R6 = 0 on a frame's first line).
    fn read_half_border(&self) -> bool {
        false
    }

    /// DISPEN and the half border of the previous character as they ended, after the writes that
    /// landed within it; None on the chips where such a write never changes that character.
    fn read_previous_display(&self) -> Option<(bool, bool)> {
        None
    }

    /// The Gate Array's HSYNC (`read_ga_hsync`) the previous character ended with, after the
    /// writes that landed within it (an R2 write on C0 = R2 starts one, R2.JIT); None on the chips
    /// where such a write never changes that character.
    fn read_previous_ga_hsync(&self) -> Option<bool> {
        None
    }

    /// The HSYNC just ended was cut by an R3 write (R3.JIT): it ends a quarter µs later than one
    /// that ends on its count.
    fn read_hsync_cut(&self) -> bool {
        false
    }

    /// The Gate Array saw the HSYNC end and start again on this character (CRTC 1 when C3l
    /// overflows, CRTC Compendium 15.3.4): it starts its HSYNC count over.
    fn read_hsync_restart(&self) -> bool {
        false
    }

    /// The HSYNC as the Gate Array takes it: its black zone, the monitor's C-HSYNC, the mode
    /// change and the interrupt at its end.
    fn read_ga_hsync(&self) -> bool {
        self.read_horizontal_sync()
    }

    /// How many mode 2 pixels before the Gate Array's HSYNC microsecond (`read_ga_hsync`) its
    /// black zone starts.
    fn black_lead(&self) -> usize {
        0
    }

    /// The mode 2 pixel of the character the Gate Array displays from which a mode change shows
    /// (CRTC Compendium 9.3.4.1: the 6th on CRTC 0, 1 and 2).
    fn mode_switch_pixel(&self) -> usize {
        5
    }

    /// The CRTC type the chip behaves as (0, 1, 2 or 4; 3 behaves as 4).
    fn set_type(&mut self, _kind: u8) {}
    /// An ASIC CRTC (types 3 and 4) misses an OUT (C),r on its 3rd µs and takes it on the 4th.
    fn late_out(&self) -> bool {
        false
    }

    /// Runs `work` on the chip itself: a socket that holds one of several chips picks it once,
    /// and the work's many calls to it are direct.
    fn with_chip<W: ChipWork>(&mut self, work: W) -> W::Out
    where
        Self: Sized,
    {
        work.run(self)
    }
}

/// Work done on a CRTC chip whose type is known at compile time (`CrtController::with_chip`).
pub trait ChipWork {
    type Out;
    fn run<C: CrtController>(self, chip: &mut C) -> Self::Out;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoPrimitive, TryFromPrimitive)]
#[repr(usize)]
pub enum Register {
    HorizontalTotal,
    HorizontalDisplayed,
    HorizontalSyncPosition,
    HorizontalAndVerticalSyncWidths,
    VerticalTotal,
    VerticalTotalAdjust,
    VerticalDisplayed,
    VerticalSyncPosition,
    InterlaceAndSkew,
    MaximumRasterAddress,
    CursorStartRaster,
    CursorEndRaster,
    DisplayStartAddressHigh,
    DisplayStartAddressLow,
    CursorAddressHigh,
    CursorAddressLow,
    LightPenAddressHigh,
    LightPenAddressLow,
    #[num_enum(alternatives = [19..31])]
    Unused,
    Dummy = 31,
}

impl fmt::Display for Register {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Register::HorizontalTotal => write!(f, "R{} (Horizontal Total)", usize::from(*self)),
            Register::HorizontalDisplayed => {
                write!(f, "R{} (Horizontal Displayed)", usize::from(*self))
            }
            Register::HorizontalSyncPosition => {
                write!(f, "R{} (H. Sync Position)", usize::from(*self))
            }
            Register::HorizontalAndVerticalSyncWidths => {
                write!(f, "R{} (H/V Sync Widths)", usize::from(*self))
            }
            Register::VerticalTotal => write!(f, "R{} (Vertical Total)", usize::from(*self)),
            Register::VerticalTotalAdjust => write!(f, "R{} (V. Total Adjust)", usize::from(*self)),
            Register::VerticalDisplayed => {
                write!(f, "R{} (Vertical Displayed)", usize::from(*self))
            }
            Register::VerticalSyncPosition => {
                write!(f, "R{} (V. Sync Position)", usize::from(*self))
            }
            Register::InterlaceAndSkew => write!(f, "R{} (Interlace/Skew)", usize::from(*self)),
            Register::MaximumRasterAddress => {
                write!(f, "R{} (Max Raster Address)", usize::from(*self))
            }
            Register::CursorStartRaster => write!(f, "R{} (Cursor Start)", usize::from(*self)),
            Register::CursorEndRaster => write!(f, "R{} (Cursor End)", usize::from(*self)),
            Register::DisplayStartAddressHigh => {
                write!(f, "R{} (Display Start High)", usize::from(*self))
            }
            Register::DisplayStartAddressLow => {
                write!(f, "R{} (Display Start Low)", usize::from(*self))
            }
            Register::CursorAddressHigh => {
                write!(f, "R{} (Cursor Address High)", usize::from(*self))
            }
            Register::CursorAddressLow => write!(f, "R{} (Cursor Address Low)", usize::from(*self)),
            Register::LightPenAddressHigh => write!(f, "R{} (Light Pen High)", usize::from(*self)),
            Register::LightPenAddressLow => write!(f, "R{} (Light Pen Low)", usize::from(*self)),
            Register::Unused => write!(f, "R18-R30 (Unused)"),
            Register::Dummy => write!(f, "R{} (Dummy)", usize::from(*self)),
        }
    }
}

/// The CRTC of type 0 (Hitachi HD6845S / UMC UM6845), counted as the chip counts: a register
/// is compared with its counter at given moments, never latched, so a register written during a
/// line or a frame acts at once where the chip would see it ("rupture", overscan, line tricks).
///

/// What the chips share: the registers, the counters (C0, C3l, C4, C9), the address pointer and
/// the outputs, and the compares every chip makes alike.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Core {
    registers: [u8; 18],
    selected_register: usize,
    /// C0, the character in the line.
    horizontal_counter: u8,
    /// C3l, the characters since HSYNC started.
    horizontal_sync_width_counter: u8,
    /// C4, the character row.
    character_row_counter: u8,
    /// C9, the scan line in the row.
    scan_line_counter: u8,
    /// VMA', the address the next line starts from.
    display_start_address: u16,
    master_clock: MasterClockTick,
    previous_hsync: bool,
    previous_vsync: bool,
    previous_display_enabled: bool,
    previous_address: usize,
    /// In the frame's vertical adjust (R5 lines after its last row).
    vertical_adjust: bool,
    /// Lines of the adjust so far.
    adjust_lines: u8,
    /// VMA, the address of the current character.
    address: u16,
    /// HSYNC is on.
    hsync: bool,
    /// VSYNC is on; C3h its lines.
    vsync: bool,
    vsync_lines: u8,
    /// The C4 = R7 equality already gave (or refused) its VSYNC.
    vsync_blocked: bool,
    vsync_equal: bool,
    /// The characters are on (C0 between 0 and R1).
    horizontal_display: bool,
    /// The border R6 is on until the next frame.
    vertical_border: bool,
    /// DISPEN of this character and the two before (the R8 skew delays it by 1 or 2).
    display_history: [bool; 3],
    /// C0 reached R1 on this line.
    r1_reached: bool,
    /// This character's second half is border.
    half_border: bool,
    /// The last HSYNC was cut by an R3 write.
    hsync_cut: bool,
    /// This character C3l met R3l on C0 = R2: the HSYNC goes on, C3l overflows (15.3.2).
    #[serde(default)]
    hsync_overflowed: bool,
    /// R2 was written during this HSYNC: only then does C0 = R2 where C3l meets R3l keep it on
    /// (15.3 is about R2 updated during HSYNC; with R2 unchanged, R0 = 1 and R2 = 0 the HSYNC ends).
    #[serde(default)]
    r2_written_in_hsync: bool,
    /// The HSYNC of the previous character, the one CRTC 3 and 4 end their interrupts on.
    hsync_previous: bool,
    /// A register write waiting for the next character's compares (`write_byte_early`).
    early_write: Option<(usize, u8)>,
}

impl Core {
    fn register(&self, register: Register) -> u8 {
        self.registers[register as usize]
    }

    #[inline]
    fn emit(&self, event: CrtcDebugEvent) {
        emit_event(DebugSource::Crtc, event.into(), self.master_clock);
    }

    /// Only the number's 5 low bits count; R18 to R31 select nothing that can be written.
    fn select_register(&mut self, register: usize) {
        let number = register & 0x1f;
        self.selected_register = number;
        let register = Register::try_from(number).unwrap_or(Register::Unused);
        self.emit(CrtcDebugEvent::RegisterSelected { register });
    }

    /// Stores a value written to the selected register, at the register's width; the register
    /// written, if one is selected.
    fn store_register(&mut self, value: u8) -> Option<usize> {
        let register = self.selected_register;
        if register >= self.registers.len() {
            return None;
        }
        let value = match register {
            4 | 6 | 7 => value & 0x7f,
            5 | 9 => value & 0x1f,
            12 | 14 => value & 0x3f,
            10 => value & 0x7f,
            11 => value & 0x1f,
            _ => value,
        };
        let was = self.registers[register];
        self.registers[register] = value;
        if register == 2 && self.hsync {
            self.r2_written_in_hsync = true;
        }
        self.emit(CrtcDebugEvent::RegisterWritten {
            register: Register::try_from(register).unwrap_or(Register::Unused),
            is: value,
            was,
        });
        Some(register)
    }

    /// R1.JIT: R1 written with C0 still ends the characters in this one (CRTC Compendium 17.5:
    /// R1 = 0 written on the microsecond of C0 = 0 gives a border line). `row_end`: the row's last
    /// line, whose pointer is saved there.
    fn r1_written(&mut self, row_end: bool) {
        if self.horizontal_display && self.horizontal_counter == self.register(Register::HorizontalDisplayed) {
            self.end_characters(row_end);
            self.display_history[0] = false;
        }
    }

    /// R2.JIT: R2 written with C0 still starts the HSYNC in this character.
    fn r2_written(&mut self, zero_width_gives_16: bool) {
        if !self.hsync && self.horizontal_counter == self.register(Register::HorizontalSyncPosition) {
            self.start_hsync(zero_width_gives_16);
        }
    }

    /// R3.JIT: R3l written with the HSYNC's count ends it here; on the chips where R3l = 0 gives
    /// 16 characters, 0 written on the HSYNC's first character does not (real CRTC 2: Shaker BI).
    fn r3_written(&mut self, zero_width_gives_16: bool) {
        let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
        if self.hsync && self.horizontal_sync_width_counter == r3l && !(zero_width_gives_16 && r3l == 0) {
            self.hsync = false;
            self.hsync_cut = true;
        }
    }

    /// C0 = R2 starts an HSYNC; R3l = 0 gives none, or one of 16 characters on the chips that
    /// count C3l round to 0 (CRTC Compendium 14.6).
    fn start_hsync(&mut self, zero_width_gives_16: bool) {
        self.horizontal_sync_width_counter = 0;
        self.hsync = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f != 0 || zero_width_gives_16;
        self.hsync_cut = false;        self.r2_written_in_hsync = false;
    }

    /// DISPEN off from C0 = R1; `row_end`: the row's last line saves its pointer there.
    fn end_characters(&mut self, row_end: bool) {
        self.horizontal_display = false;
        self.r1_reached = true;
        if row_end {
            self.display_start_address = self.address;
        }
    }

    /// C9 = R9, the row's last line, on the chips with no interlace video mode.
    fn row_end(&self) -> bool {
        self.scan_line_counter == self.register(Register::MaximumRasterAddress)
    }

    /// C4 = R4 on the row's last line.
    fn last_line(&self) -> bool {
        self.character_row_counter == self.register(Register::VerticalTotal) && self.row_end()
    }

    /// The address R12 / R13 give a frame's first line.
    fn start_address(&self) -> u16 {
        ((self.register(Register::DisplayStartAddressHigh) as u16 & 0x3f) << 8)
            | self.register(Register::DisplayStartAddressLow) as u16
    }

    /// A step starts: the clock, and the counters before it (C0, C9, C4) for the debugger.
    fn begin_step(&mut self, master_clock: MasterClockTick) -> (u8, u8, u8) {
        self.master_clock = master_clock;
        self.hsync_previous = self.hsync;
        (self.horizontal_counter, self.scan_line_counter, self.character_row_counter)
    }

    /// The character left behind ends: the pointer moves on, C0 counts or goes back to 0 after
    /// R0 (true: a line starts).
    fn next_character(&mut self) -> bool {
        self.address = (self.address + 1) & 0x3fff;
        if self.horizontal_counter == self.register(Register::HorizontalTotal) {
            self.horizontal_counter = 0;
            true
        } else {
            self.horizontal_counter = self.horizontal_counter.wrapping_add(1);
            false
        }
    }

    /// C3l counts the HSYNC, which ends when it meets R3l (`stops_at_0`: and at once when R3l
    /// is 0; otherwise 16 characters bring C3l round to 0).
    fn count_hsync(&mut self, stops_at_0: bool) {
        if self.hsync {
            self.horizontal_sync_width_counter = (self.horizontal_sync_width_counter + 1) & 0x0f;
            let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
            if self.horizontal_sync_width_counter == r3l || (stops_at_0 && r3l == 0) {
                self.hsync = false;
            }
        }
    }

    /// CRTC 1, 2, 3, 4: C0 = R2 on the character where C3l reaches R3l does not end the HSYNC: C3l
    /// counts on through 15 and 0 until it meets R3l again (CRTC Compendium 15.3.2, 15.3.4, 15.3.5).
    fn count_hsync_through_r2(&mut self, stops_at_0: bool) {
        self.hsync_overflowed = false;
        if self.hsync {
            self.horizontal_sync_width_counter = (self.horizontal_sync_width_counter + 1) & 0x0f;
            let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
            if stops_at_0 && r3l == 0 {
                self.hsync = false;
            } else if self.horizontal_sync_width_counter == r3l {
                if self.r2_written_in_hsync && self.horizontal_counter == self.register(Register::HorizontalSyncPosition) {
                    self.hsync_overflowed = true;
                } else {
                    self.hsync = false;
                }
            }
        }
    }

    /// The compares of C0 every chip makes alike: R1 ends the characters, R2 starts the HSYNC.
    fn compare_r1(&mut self, row_end: bool) {
        if self.horizontal_counter == self.register(Register::HorizontalDisplayed) {
            self.end_characters(row_end);
        }
    }

    fn compare_r2(&mut self, zero_width_gives_16: bool) {
        if !self.hsync && self.horizontal_counter == self.register(Register::HorizontalSyncPosition) {
            self.start_hsync(zero_width_gives_16);
        }
    }

    /// This character's DISPEN joins the history the skew reads.
    fn push_display(&mut self, shown: bool) {
        self.display_history = [shown, self.display_history[0], self.display_history[1]];
    }

    /// The line's last character when C0 never met R1 (C0 = R0 takes its place).
    fn last_without_r1(&self) -> bool {
        self.horizontal_counter == self.register(Register::HorizontalTotal) && !self.r1_reached
    }

    /// DISPEN, delayed by R8's skew (1 or 2 characters; 3 keeps the border on).
    fn skewed_display(&self) -> bool {
        match (self.register(Register::InterlaceAndSkew) >> 4) & 0x03 {
            3 => false,
            skew => self.display_history[skew as usize],
        }
    }

    /// VMA and C9 as the 16-bit address the Gate Array reads: VMA bits 0-9 to bits 1-10, C9 bits
    /// 0-2 to bits 11-13, VMA bits 12-13 to bits 14-15.
    fn address_with(&self, scan_line: u8) -> usize {
        let vma = self.address as usize;
        ((vma & 0x3000) << 2) | (((scan_line & 0b111) as usize) << 11) | ((vma & 0x3ff) << 1)
    }

    /// The step ends: the debugger hears what changed.
    #[inline]
    fn end_step(&mut self, (c0, c9, c4): (u8, u8, u8), display_enabled: bool, address: usize) {
        if !crate::debug::listening() {
            return;
        }
        self.emit(CrtcDebugEvent::CountersChanged {
            character_row_is: self.character_row_counter,
            character_row_was: c4,
            scan_line_is: self.scan_line_counter,
            scan_line_was: c9,
            horizontal_counter_is: self.horizontal_counter,
            horizontal_counter_was: c0,
        });
        if self.hsync != self.previous_hsync {
            self.emit(CrtcDebugEvent::HorizontalSync { enabled: self.hsync });
            self.previous_hsync = self.hsync;
        }
        if self.vsync != self.previous_vsync {
            self.emit(CrtcDebugEvent::VerticalSync { enabled: self.vsync });
            self.previous_vsync = self.vsync;
        }
        if display_enabled != self.previous_display_enabled {
            self.emit(CrtcDebugEvent::DisplayEnableChanged { enabled: display_enabled });
            self.previous_display_enabled = display_enabled;
        }
        if address != self.previous_address {
            self.emit(CrtcDebugEvent::AddressChanged { is: address, was: self.previous_address });
            self.previous_address = address;
        }
    }
}

/// The port side every chip has alike: register select and write (an early write waits for the
/// next character), and the outputs `Core` keeps. Needs the chip's `core` and its
/// `write_register_at(value, jit)`.
macro_rules! chip_ports {
    () => {
        fn write_byte(&mut self, port: u16, value: u8) {
            match (port >> 8) & 0x03 {
                0 => self.core.select_register(value as usize),
                1 => self.write_register_at(value, true),
                _ => (),
            }
        }

        fn write_byte_early(&mut self, port: u16, value: u8) {
            match (port >> 8) & 0x03 {
                1 => self.core.early_write = Some((self.core.selected_register, value)),
                _ => self.write_byte(port, value),
            }
        }

        fn read_horizontal_sync(&self) -> bool {
            self.core.hsync
        }

        fn read_vertical_sync(&self) -> bool {
            self.core.vsync
        }

        fn read_half_border(&self) -> bool {
            self.core.half_border
        }

        fn read_hsync_cut(&self) -> bool {
            self.core.hsync_cut
        }
    };
}
use chip_ports;

/// An early write lands: after the character left behind ended (R0, the line's start), before
/// the new character's compares (`write_byte_early`).
macro_rules! land_early_write {
    ($chip:expr) => {
        if let Some((register, value)) = $chip.core.early_write.take() {
            let selected = std::mem::replace(&mut $chip.core.selected_register, register);
            $chip.write_register_at(value, false);
            $chip.core.selected_register = selected;
        }
    };
}
use land_early_write;

#[derive(Serialize, Deserialize)]
pub enum AnyCrtController {
    Crtc0(Crtc0),
    Crtc1(Crtc1),
    Crtc2(Crtc2),
    Crtc4(Crtc4),
}

macro_rules! each {
    ($any:expr, $chip:ident => $body:expr) => {
        match $any {
            AnyCrtController::Crtc0($chip) => $body,
            AnyCrtController::Crtc1($chip) => $body,
            AnyCrtController::Crtc2($chip) => $body,
            AnyCrtController::Crtc4($chip) => $body,
        }
    };
}

impl Default for AnyCrtController {
    fn default() -> Self {
        AnyCrtController::Crtc0(Crtc0::default())
    }
}

impl AnyCrtController {
    fn core(&self) -> &Core {
        each!(self, chip => &chip.core)
    }
}

impl Snapshottable for AnyCrtController {
    type View = CrtcDebugView;

    fn debug_view(&self) -> Self::View {
        let core = self.core();
        CrtcDebugView {
            registers: core.registers,
            selected_register: Register::try_from(core.selected_register).unwrap_or(Register::Unused),
            horizontal_counter: core.horizontal_counter,
            character_row_counter: core.character_row_counter,
            scan_line_counter: core.scan_line_counter,
            display_start_address: core.display_start_address,
            hsync_active: self.read_horizontal_sync(),
            vsync_active: self.read_vertical_sync(),
            display_enabled: self.read_display_enabled(),
            current_address: self.read_address(),
        }
    }
}

impl CrtController for AnyCrtController {
    fn read_byte(&mut self, port: u16) -> u8 {
        each!(self, chip => chip.read_byte(port))
    }

    fn write_byte(&mut self, port: u16, value: u8) {
        each!(self, chip => chip.write_byte(port, value))
    }

    fn write_byte_early(&mut self, port: u16, value: u8) {
        each!(self, chip => chip.write_byte_early(port, value))
    }

    fn step(&mut self, master_clock: MasterClockTick) {
        each!(self, chip => chip.step(master_clock))
    }

    fn read_address(&self) -> usize {
        each!(self, chip => chip.read_address())
    }

    fn read_display_enabled(&self) -> bool {
        each!(self, chip => chip.read_display_enabled())
    }

    fn read_horizontal_sync(&self) -> bool {
        each!(self, chip => chip.read_horizontal_sync())
    }

    fn read_vertical_sync(&self) -> bool {
        each!(self, chip => chip.read_vertical_sync())
    }

    fn read_half_border(&self) -> bool {
        each!(self, chip => chip.read_half_border())
    }

    fn read_previous_display(&self) -> Option<(bool, bool)> {
        each!(self, chip => chip.read_previous_display())
    }

    fn read_previous_ga_hsync(&self) -> Option<bool> {
        each!(self, chip => chip.read_previous_ga_hsync())
    }

    fn read_hsync_cut(&self) -> bool {
        each!(self, chip => chip.read_hsync_cut())
    }

    fn read_hsync_restart(&self) -> bool {
        each!(self, chip => chip.read_hsync_restart())
    }

    fn read_ga_hsync(&self) -> bool {
        each!(self, chip => chip.read_ga_hsync())
    }

    fn black_lead(&self) -> usize {
        each!(self, chip => chip.black_lead())
    }

    fn mode_switch_pixel(&self) -> usize {
        each!(self, chip => chip.mode_switch_pixel())
    }

    /// Puts the chip of that type in the socket (3 is the AMS40226 of type 4's family).
    fn set_type(&mut self, kind: u8) {
        *self = match kind {
            0 => AnyCrtController::Crtc0(Crtc0::default()),
            1 => AnyCrtController::Crtc1(Crtc1::default()),
            2 => AnyCrtController::Crtc2(Crtc2::default()),
            _ => AnyCrtController::Crtc4(Crtc4::default()),
        };
    }

    fn late_out(&self) -> bool {
        each!(self, chip => chip.late_out())
    }

    fn with_chip<W: ChipWork>(&mut self, work: W) -> W::Out {
        each!(self, chip => work.run(chip))
    }
}

#[cfg(test)]
#[cfg(test)]
mod tests {
    use super::*;

    type Any = AnyCrtController;

    fn crtc(r4: u8, r5: u8) -> Any {
        typed(0, r4, r5)
    }

    /// A chip of type `kind` with a standard screen and R4 / R5 as given.
    fn typed(kind: u8, r4: u8, r5: u8) -> Any {
        let mut crtc = Any::default();
        crtc.set_type(kind);
        for (register, value) in [
            (0, 63),
            (1, 40),
            (2, 46),
            (3, 0x8e),
            (4, r4),
            (5, r5),
            (6, 25),
            (7, 127),
            (9, 7),
        ] {
            set(&mut crtc, register, value);
        }
        crtc
    }

    fn set(crtc: &mut Any, register: u8, value: u8) {
        crtc.write_byte(0xbc00, register);
        crtc.write_byte(0xbd00, value);
    }

    /// Steps until the counters are back at the start of a frame; the lines it took.
    fn frame(crtc: &mut Any, mut at: impl FnMut(&mut Any)) -> u32 {
        let mut steps = 0;
        loop {
            at(crtc);
            crtc.step(MasterClockTick::default());
            steps += 1;
            let core = crtc.core();
            if core.horizontal_counter == 0 && core.scan_line_counter == 0 && core.character_row_counter == 0
            {
                return steps / 64;
            }
        }
    }

    /// (C4, C9, C9 as shown) at the start of each of the next `count` lines.
    fn lines(crtc: &mut Any, count: usize, mut at: impl FnMut(&mut Any)) -> Vec<(u8, u8, u8)> {
        let mut seen = Vec::new();
        while seen.len() < count {
            at(crtc);
            crtc.step(MasterClockTick::default());
            let shown = match &*crtc {
                Any::Crtc0(chip) => chip.shown_scan_line(),
                other => other.core().scan_line_counter,
            };
            let core = crtc.core();
            if core.horizontal_counter == 0 {
                seen.push((core.character_row_counter, core.scan_line_counter, shown));
            }
        }
        seen
    }

    /// Steps to C0 = 0 of the line (C4, C9), sets R0 = 0 there for `frozen` µs, then R0 = 63.
    fn freeze_at(crtc: &mut Any, row: u8, line: u8, frozen: usize) {
        loop {
            crtc.step(MasterClockTick::default());
            let core = crtc.core();
            if core.horizontal_counter == 0
                && core.character_row_counter == row
                && core.scan_line_counter == line
            {
                break;
            }
        }
        set(crtc, 0, 0);
        for _ in 0..frozen {
            crtc.step(MasterClockTick::default());
        }
        set(crtc, 0, 63);
    }

    /// CRTC Compendium 13.2.6: R0 = 0 on a row's last line (C9 = R9) steps C4 once; when C0
    /// counts again C9 = R9 still holds, so C4 steps again and C9 goes to 0: the row is lost.
    #[test]
    fn crtc_0_loses_the_row_frozen_on_its_last_line() {
        let mut c = typed(0, 38, 0);
        frame(&mut c, |_| {});
        freeze_at(&mut c, 1, 7, 20);
        assert_eq!((c.core().character_row_counter, c.core().scan_line_counter), (2, 7));
        let next: Vec<_> = lines(&mut c, 2, |_| {}).iter().map(|&(c4, c9, _)| (c4, c9)).collect();
        assert_eq!(next, [(3, 0), (3, 1)]);
    }

    /// CRTC Compendium 19.2.3, 17.6.2: on CRTC 0 the skew moves the border's end to C0 = skew.
    /// With R0 = 0, C0 stays 0: unskewed every microsecond shows its first byte and half a
    /// character of border; skewed the border never ends.
    #[test]
    fn crtc_0_r0_0_shows_half_characters_unskewed_and_border_skewed() {
        for (r8, shown) in [(0x00, true), (0x10, false), (0x20, false)] {
            let mut c = typed(0, 38, 0);
            frame(&mut c, |_| {});
            freeze_at(&mut c, 1, 0, 0);
            set(&mut c, 8, r8);
            set(&mut c, 0, 0);
            for _ in 0..4 {
                c.step(MasterClockTick::default());
            }
            for _ in 0..8 {
                c.step(MasterClockTick::default());
                assert_eq!(c.read_display_enabled(), shown, "R8 = {r8:#04x}");
                assert_eq!(c.read_half_border(), shown, "R8 = {r8:#04x}");
            }
        }
    }

    /// CRTC Compendium 15.3.1, 15.3.3: on CRTC 0 C0 = R2 on the character where C3l reaches R3l
    /// starts no new HSYNC (R2 moved there during the HSYNC: one HSYNC of R3l characters).
    #[test]
    fn crtc_0_starts_no_hsync_where_the_last_one_ends() {
        let mut c = typed(0, 38, 0);
        set(&mut c, 2, 11);
        set(&mut c, 3, 0x8a);
        frame(&mut c, |_| {});
        let mut hsync = 0;
        for _ in 0..64 {
            c.step(MasterClockTick::default());
            if c.core().horizontal_counter == 13 {
                set(&mut c, 2, 21);
            }
            hsync += c.read_horizontal_sync() as u32;
        }
        assert_eq!(hsync, 10);
    }

    /// CRTC Compendium 15.3.4, 15.3.5: on CRTC 1, 2, 3 and 4 C0 = R2 where C3l reaches R3l keeps the
    /// HSYNC on: C3l overflows through 15 and 0 back to R3l (R2 = 11, R3l = 10, R2 = 21: C0 = 11 to 36).
    #[test]
    fn crtc_1_2_and_4_hsync_overflows_where_c0_meets_r2_again() {
        for t in [1, 2, 4] {
            let mut c = typed(t, 38, 0);
            set(&mut c, 2, 11);
            set(&mut c, 3, 0x8a);
            frame(&mut c, |_| {});
            let mut hsync = 0;
            for _ in 0..64 {
                c.step(MasterClockTick::default());
                if c.core().horizontal_counter == 13 {
                    set(&mut c, 2, 21);
                }
                hsync += c.read_horizontal_sync() as u32;
            }
            assert_eq!(hsync, 26, "CRTC {t}");
        }
    }

    /// R3l = 0 written on the HSYNC's first character: 16 characters on CRTC 2 (real CRTC 2,
    /// Shaker BI: R2 = R3l = 14, R3 = 0 on C0 = 14), none on CRTC 0 and 1.
    #[test]
    fn r3_0_written_on_the_hsync_start() {
        for (t, width) in [(0, 0), (1, 0), (2, 16)] {
            let mut c = typed(t, 38, 0);
            set(&mut c, 2, 14);
            set(&mut c, 3, 0x8e);
            frame(&mut c, |_| {});
            let mut hsync = 0;
            for _ in 0..64 {
                c.step(MasterClockTick::default());
                if c.core().horizontal_counter == 14 {
                    set(&mut c, 3, 0x80);
                }
                hsync += c.read_horizontal_sync() as u32;
            }
            assert_eq!(hsync <= 1, width == 0, "CRTC {t}: {hsync}");
            if width > 0 {
                assert_eq!(hsync, width, "CRTC {t}");
            }
        }
    }

    /// With R2 unchanged (R0 = 1, R2 = 0, R3l = 6: C0 = R2 every other character), the HSYNC
    /// still ends where C3l meets R3l and starts again: no overflow (real CRTC 1, Shaker DH).
    #[test]
    fn crtc_1_hsync_with_r2_unchanged_does_not_overflow() {
        let mut c = typed(1, 38, 0);
        set(&mut c, 2, 0);
        set(&mut c, 3, 0x86);
        set(&mut c, 0, 1);
        let mut restarts = 0;
        for _ in 0..64 {
            c.step(MasterClockTick::default());
            restarts += c.read_hsync_restart() as u32;
            assert_eq!(c.core().horizontal_sync_width_counter < 7, true);
        }
        assert_eq!(restarts, 0);
    }

    /// CRTC Compendium 19.2.3: a skew of 1 or 2 shows characters from C0 = skew to R1 + skew - 1.
    #[test]
    fn crtc_0_skew_moves_the_characters_right() {
        for skew in 0..3u8 {
            let mut c = typed(0, 38, 0);
            set(&mut c, 8, skew << 4);
            frame(&mut c, |_| {});
            let mut shown = Vec::new();
            for _ in 0..64 {
                c.step(MasterClockTick::default());
                if c.read_display_enabled() {
                    shown.push(c.core().horizontal_counter);
                }
            }
            // frame() stops on C0 = 0: the 64 steps are C0 = 1 to 63 and the next line's 0.
            shown.sort();
            assert_eq!(shown, (skew..40 + skew).collect::<Vec<_>>(), "skew {skew}");
        }
    }

    /// CRTC Compendium 13.2.4, 13.2.6: R0 = 0 on the frame's last line (C4 = R4 = 0, C9 = R9 = 0)
    /// engages the additional management, which C0 = 2 no longer cancels: C4 stays R4 + 1 and C9
    /// counts on until C9 + 1 meets R5 (through 31 for R5 = 0).
    #[test]
    fn crtc_0_counts_c9_with_r5_after_r0_0_on_the_last_line() {
        let mut c = typed(0, 0, 0);
        set(&mut c, 9, 0);
        frame(&mut c, |_| {});
        freeze_at(&mut c, 0, 0, 20);
        assert_eq!((c.core().character_row_counter, c.core().scan_line_counter), (1, 0));
        let next: Vec<_> = lines(&mut c, 32, |_| {}).iter().map(|&(c4, c9, _)| (c4, c9)).collect();
        assert_eq!(next[..3], [(1, 1), (1, 2), (1, 3)]);
        assert_eq!(next[30], (1, 31));
        assert_eq!(next[31], (0, 0), "C9 + 1 = R5 = 0 (32) ends the frame");
    }

    /// CRTC Compendium 14.6: R3l = 0 gives no HSYNC on CRTC 0 and 1, one of 16 characters on
    /// CRTC 2, 3 and 4.
    #[test]
    fn an_hsync_width_of_0_is_none_on_crtc_0_and_1_and_16_characters_on_the_others() {
        for (kind, width) in [(0, 0), (1, 0), (2, 16), (4, 16)] {
            let mut c = typed(kind, 38, 0);
            set(&mut c, 3, 0x80);
            frame(&mut c, |_| {});
            let mut hsync = 0;
            for _ in 0..64 {
                c.step(MasterClockTick::default());
                hsync += c.read_horizontal_sync() as u32;
            }
            assert_eq!(hsync, width, "CRTC {kind}");
        }
    }

    /// CRTC Compendium 14.5.4: R3 written with the HSYNC's count ends it (R3.JIT) with OUT (C),r,
    /// not with OUTI, whose write comes early in the character: an OUTI of R3 = 0 on the character
    /// of C0 = R2 keeps the HSYNC from starting, one of R3 = 2 two characters in ends it there.
    #[test]
    fn outi_writes_r3_before_the_characters_compares() {
        // The HSYNC's characters when R3 (14 so far) is written with `value` on C0 = 46 + `at`.
        fn hsync(value: u8, at: u8, early: bool) -> u32 {
            let mut c = crtc(38, 0);
            set(&mut c, 3, 0x8e);
            frame(&mut c, |_| {});
            c.write_byte(0xbc00, 3);
            let mut on = 0;
            for _ in 0..64 {
                if early && c.core().horizontal_counter == 45 + at {
                    // Made before the step to the character, as the CPU does.
                    c.write_byte_early(0xbd00, value);
                }
                c.step(MasterClockTick::default());
                // The Gate Array takes the character before the CPU writes in it.
                on += c.read_horizontal_sync() as u32;
                if !early && c.core().horizontal_counter == 46 + at {
                    c.write_byte(0xbd00, value);
                }
            }
            on
        }
        // R3.JIT with OUT (C),r: R3 = 0 ends the HSYNC after its first character.
        assert_eq!(hsync(0, 0, false), 1);
        assert_eq!(hsync(0, 0, true), 0);
        assert_eq!(hsync(2, 2, true), 2);
    }

    /// CRTC Compendium 27.6.5: with the same R2 and R3, the interrupt comes a microsecond later
    /// on CRTC 3 and 4 than on CRTC 0, 1 and 2; the HSYNC itself does not move.
    #[test]
    fn crtc_4_interrupts_a_microsecond_later() {
        fn end(kind: u8, read: fn(&Any) -> bool) -> Option<u32> {
            let mut c = typed(kind, 38, 0);
            frame(&mut c, |_| {});
            let mut was = false;
            (1..64).find(|_| {
                c.step(MasterClockTick::default());
                let now = read(&c);
                let ended = was && !now;
                was = now;
                ended
            })
        }
        for (kind, late) in [(0, 0), (1, 0), (2, 0), (4, 1)] {
            let hsync = end(kind, |c| c.read_horizontal_sync());
            assert_eq!(hsync, end(0, |c| c.read_horizontal_sync()), "CRTC {kind} HSYNC");
            assert_eq!(end(kind, |c| c.read_ga_hsync()), hsync.map(|e| e + late), "CRTC {kind}");
        }
    }

    /// CRTC Compendium 17.5: R1 = 0 written on the microsecond of C0 = 0 turns that line to
    /// border on CRTC 0, 1 and 2; on CRTC 3 and 4 it comes too late there (17.5.2), as it does a
    /// microsecond later on every type. Written on C0 = R0 it is in time for the next line on all.
    #[test]
    fn r1_0_written_on_c0_0_gives_a_border_line() {
        for kind in [0, 1, 2, 4] {
            for (written_at, border) in [(0, kind != 4), (1, false), (63, true)] {
                let mut c = typed(kind, 38, 0);
                frame(&mut c, |_| {});
                // The first line: steps to C0 = written_at, then R1 = 0 lands in that microsecond.
                for _ in 0..written_at {
                    c.step(MasterClockTick::default());
                }
                set(&mut c, 1, 0);
                let mut shown = 0;
                // Written on C0 = R0, the next line is the one to look at.
                for _ in written_at..if written_at == 63 { 127 } else { 63 } {
                    c.step(MasterClockTick::default());
                    shown += c.read_display_enabled() as u32;
                }
                assert_eq!(shown == 0, border, "CRTC {kind}, R1 written at C0 = {written_at}");
            }
        }
    }

    /// CRTC Compendium 17.4.2: CRTC 1 loads VMA, not VMA', with R12 / R13 on C4 = 0. With R1 > R0
    /// the rows after C4 = 0 repeat the VMA' the last C0 = R1 on C9 = R9 left, not R12 / R13.
    #[test]
    fn crtc_1_with_r1_past_r0_keeps_the_frozen_pointer_after_c4_0() {
        let mut c = typed(1, 38, 0);
        set(&mut c, 12, 0x30);
        set(&mut c, 13, 0);
        frame(&mut c, |_| {});
        // Past C0 = R1 of the frame's last line: VMA' = 39 rows of 40 characters.
        frame(&mut c, |c| {
            let k = c.core();
            if (k.character_row_counter, k.scan_line_counter, k.horizontal_counter) == (38, 7, 50) {
                set(c, 1, 64);
                set(c, 13, 8);
            }
        });
        let mut starts = Vec::new();
        frame(&mut c, |c| {
            let k = c.core();
            if k.horizontal_counter == 0 && k.scan_line_counter == 0 && k.character_row_counter < 3 {
                starts.push(k.address);
            }
        });
        assert_eq!(starts, [0x3008, 0x3618, 0x3618]);
    }

    /// CRTC Compendium 17.4.3: CRTC 1 takes R1 written on C0 = R1 in time, so that character
    /// already ends as border for the Gate Array.
    #[test]
    fn crtc_1_r1_written_on_c0_r1_borders_that_character() {
        for write in [false, true] {
            let mut c = typed(1, 38, 0);
            set(&mut c, 1, 50);
            frame(&mut c, |_| {});
            while c.core().horizontal_counter != 45 {
                c.step(MasterClockTick::default());
            }
            if write {
                set(&mut c, 1, 45);
            }
            c.step(MasterClockTick::default());
            assert_eq!(c.read_previous_display(), Some((!write, false)), "R1 written: {write}");
        }
    }

    /// CRTC Compendium 20.3.3: CRTC 2 takes R12 / R13 for the next frame at C0 = R1 of the last
    /// line, an OUT on that character included; written after it (C0 = 41, R1 = 40), they wait a frame.
    #[test]
    fn crtc_2_r12_written_after_r1_on_the_last_line_waits_a_frame() {
        for (c0, now) in [(41, false), (40, true)] {
            let mut c = typed(2, 1, 0);
            frame(&mut c, |_| {});
            let mut written = false;
            frame(&mut c, |c| {
                let core = c.core();
                if !written && core.character_row_counter == 1 && core.scan_line_counter == 7 && core.horizontal_counter == c0 {
                    set(c, 12, 0x10);
                    written = true;
                }
            });
            assert!(written);
            let start = |c: &mut Any| {
                c.step(MasterClockTick::default());
                c.core().address
            };
            assert_eq!(start(&mut c), if now { 0x1001 } else { 1 }, "written on C0 = {c0}");
            frame(&mut c, |_| {});
            assert_eq!(start(&mut c), 0x1001);
        }
    }

    /// CRTC Compendium 18.3.2: on CRTC 2's first line R6 = 0 gives half characters of border and
    /// holds at C0 = R1; with R1 > R0 and R6 back to 8, the next lines are shown.
    #[test]
    fn crtc_2_r6_0_on_the_first_line_can_be_cancelled() {
        let mut c = typed(2, 38, 0);
        set(&mut c, 6, 0);
        frame(&mut c, |_| {});
        c.step(MasterClockTick::default());
        assert!(c.read_display_enabled() && c.read_half_border());
        frame(&mut c, |_| {});
        for _ in 0..64 {
            c.step(MasterClockTick::default());
        }
        assert!(c.core().vertical_border, "R6 = 0 at C0 = R1 holds");

        let mut c = typed(2, 38, 0);
        set(&mut c, 6, 0);
        set(&mut c, 1, 70);
        frame(&mut c, |_| {});
        for _ in 0..10 {
            c.step(MasterClockTick::default());
        }
        set(&mut c, 6, 8);
        for _ in 0..64 {
            c.step(MasterClockTick::default());
        }
        assert!(!c.core().vertical_border && c.read_display_enabled() && !c.read_half_border());
    }

    /// CRTC Compendium 20.3.3: with adjust lines the frame's last line is the last of them: the
    /// adjust lines go on from the rows before (R4 = 1: 2 rows of 40), the next frame from R12 / R13.
    #[test]
    fn crtc_2_adjust_lines_go_on_from_the_rows_before() {
        let mut c = typed(2, 1, 8);
        frame(&mut c, |_| {});
        let mut seen = Vec::new();
        while seen.len() < 25 {
            c.step(MasterClockTick::default());
            if c.core().horizontal_counter == 1 {
                seen.push(c.core().address);
            }
        }
        assert_eq!(seen[0], 1);
        assert_eq!(seen[16], 81, "first adjust line");
        assert_eq!(seen[24], 1, "next frame");
    }

    /// CRTC 2 skips the C0 = 0 test that ends the border during an HSYNC (Compendium 15.5.2), but
    /// not on the HSYNC's last character (real CRTC 2: R2 = 59, R3 = 6 still shows the lines).
    #[test]
    fn crtc_2_hsync_over_c0_0_keeps_the_border_unless_it_ends_there() {
        for (r2, r3, shown) in [(59, 6, true), (59, 7, false), (58, 6, true)] {
            let mut c = typed(2, 38, 0);
            set(&mut c, 2, r2);
            set(&mut c, 3, r3);
            frame(&mut c, |_| {});
            for _ in 0..64 * 3 {
                c.step(MasterClockTick::default());
            }
            assert_eq!(c.core().horizontal_counter, 0);
            assert_eq!(c.core().horizontal_display, shown, "R2 = {r2}, R3 = {r3}");
        }
    }

    /// CRTC Compendium 28.1.2: on CRTC 2 an HSYNC that runs over C0 = 0 when C4 meets R7 drops
    /// that VSYNC; one ending a character earlier, or CRTC 1, keeps it.
    #[test]
    fn crtc_2_drops_a_vsync_due_during_an_hsync() {
        for (kind, r2, vsync) in [(2, 50, false), (2, 49, true), (1, 50, true)] {
            let mut c = typed(kind, 38, 0);
            set(&mut c, 7, 30);
            set(&mut c, 2, r2);
            frame(&mut c, |_| {});
            let mut seen = false;
            frame(&mut c, |c| seen |= c.read_vertical_sync());
            assert_eq!(seen, vsync, "CRTC {kind}, R2 = {r2}");
        }
    }

    #[test]
    fn r8_going_to_3_mid_row_overflows_c9_as_the_compendium_shows() {
        // Compendium 19.8.1: R9 = 6, R8 = 3 written on C9 = 3 of an even frame.
        let mut c = crtc(4, 0);
        set(&mut c, 9, 6);
        frame(&mut c, |_| {});
        let mut written = false;
        let seen = lines(&mut c, 23, |c| {
            if !written && c.core().scan_line_counter == 3 && c.core().horizontal_counter == 10 {
                set(c, 8, 3);
                written = true;
            }
        });
        let shown: Vec<u8> = seen[3..21].iter().map(|l| l.2).collect();
        assert_eq!(shown, [8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 0, 2, 4, 6, 0, 2]);
        assert_eq!((seen[18].0, seen[18].1), (0, 19));
        assert_eq!((seen[19].0, seen[19].1), (1, 0));
    }

    #[test]
    fn r8_going_to_3_on_each_line_of_a_row_counts_as_the_compendium_tables_show() {
        // Compendium 19.8.1, tables p222-224: R9 = 6, R8 = 3 written on C9 = k of C4 = 0, on an
        // even and on an odd frame. C9 as shown from line 1 of C4 = 0 to the end of C4 = 1.
        fn expected(k: u8, odd: bool) -> Vec<u8> {
            let p = odd as u8;
            let mut shown: Vec<u8> = (1..=k).collect();
            // The line R8 goes to 3 compares C9 with "R9 or ParityFrame".
            if k != (6 | p) {
                let mut c9 = k + 1;
                loop {
                    let s = ((c9 << 1) | p) & 0x1f;
                    shown.push(s);
                    if s == 6 | p {
                        break;
                    }
                    c9 += 1;
                }
            }
            shown.extend([0, 2, 4, 6].map(|s| s | p));
            shown
        }
        for k in 0..=6u8 {
            let mut c = crtc(10, 0);
            set(&mut c, 9, 6);
            // R6 = 1 is reached on every frame: the parity alternates.
            set(&mut c, 6, 1);
            frame(&mut c, |_| {});
            frame(&mut c, |_| {});
            let (even, odd) = (expected(k, false), expected(k, true));
            let mut got = Vec::new();
            for _ in 0..2 {
                // R8 = 3 on C9 = k of C4 = 0, back to 0 on C4 = 2 once C9 counts plainly again.
                let (mut on, mut off) = (false, false);
                let mut at = |c: &mut Any| {
                    let core = c.core();
                    let (row, line, h) =
                        (core.character_row_counter, core.scan_line_counter, core.horizontal_counter);
                    if !on && row == 0 && line == k && h == 10 {
                        set(c, 8, 3);
                        on = true;
                    } else if on && !off && row == 2 && h == 10 {
                        set(c, 8, 0);
                        off = true;
                    }
                };
                let seen = lines(&mut c, even.len().max(odd.len()), &mut at);
                got.push(seen.iter().map(|l| l.2).collect::<Vec<u8>>());
                frame(&mut c, &mut at);
            }
            let matches = |seen: &[u8], want: &[u8]| seen.starts_with(want);
            assert!(
                (matches(&got[0], &even) && matches(&got[1], &odd))
                    || (matches(&got[0], &odd) && matches(&got[1], &even)),
                "R8 = 3 on C9 = {k}: got {got:?}, want {even:?} and {odd:?}"
            );
        }
    }

    #[test]
    fn r8_going_back_to_0_counts_as_the_compendium_tables_show() {
        // Compendium 19.8.1, tables p224-225: R9 = 6, interlace video mode, R8 = 0 written on
        // C9 = j of C4 = 1, on an even and on an odd frame. C9 as shown from C4 = 1, C9 = 0.
        fn expected(j: u8, odd: bool) -> Vec<u8> {
            let p = odd as u8;
            let mut shown: Vec<u8> = (0..=j).map(|i| (i << 1) | p).collect();
            // That line compares C9.VMA with R9 alone.
            if (j << 1) | p != 6 {
                shown.extend(j + 1..=6);
            }
            shown.extend(0..8);
            shown.truncate(8);
            shown
        }
        for j in 0..=3u8 {
            let mut c = crtc(10, 0);
            set(&mut c, 9, 6);
            set(&mut c, 6, 1);
            set(&mut c, 8, 3);
            frame(&mut c, |_| {});
            frame(&mut c, |_| {});
            let mut got = Vec::new();
            for _ in 0..2 {
                // R8 = 0 on C9 = j of C4 = 1, back to 3 on C4 = 3.
                let (mut off, mut on) = (false, false);
                let mut at = |c: &mut Any| {
                    let core = c.core();
                    let (row, line, h) =
                        (core.character_row_counter, core.scan_line_counter, core.horizontal_counter);
                    if !off && row == 1 && line == j && h == 10 {
                        set(c, 8, 0);
                        off = true;
                    } else if off && !on && row == 3 && h == 10 {
                        set(c, 8, 3);
                        on = true;
                    }
                };
                let seen = lines(&mut c, 40, &mut at);
                let from = seen.iter().position(|l| l.0 == 1 && l.1 == 0).unwrap();
                got.push(seen[from..from + 8].iter().map(|l| l.2).collect::<Vec<u8>>());
                frame(&mut c, &mut at);
            }
            let (even, odd) = (expected(j, false), expected(j, true));
            assert!(
                (got[0] == even && got[1] == odd) || (got[0] == odd && got[1] == even),
                "R8 = 0 on C9 = {j}: got {got:?}, want {even:?} and {odd:?}"
            );
        }
    }

    #[test]
    fn crtc_4_interlace_video_mode_counts_as_the_compendium_tables_show() {
        // CRTC Compendium 19.8.4, tables p238-239: R8 = 3 written on C9 = k of C4 = 0; (C4, C9) of
        // the lines after it.
        let entries: [(u8, u8, &[(u8, u8)]); 4] = [
            (7, 1, &[(0, 3), (0, 5), (0, 7), (1, 0), (1, 2), (1, 4), (1, 6), (1, 8), (2, 1), (2, 3), (2, 5), (2, 7)]),
            (6, 1, &[(0, 3), (0, 5), (0, 7), (1, 1), (1, 3), (1, 5), (1, 7), (2, 1), (2, 3), (2, 5), (2, 7), (3, 1)]),
            (7, 4, &[(0, 6), (0, 8), (1, 1), (1, 3), (1, 5), (1, 7), (2, 0), (2, 2), (2, 4)]),
            (6, 4, &[(0, 6), (1, 0), (1, 2), (1, 4), (1, 6), (2, 0), (2, 2), (2, 4), (2, 6)]),
        ];
        for (r9, k, want) in entries {
            let mut c = typed(4, 10, 0);
            set(&mut c, 9, r9);
            frame(&mut c, |_| {});
            let mut on = false;
            let seen = lines(&mut c, k as usize + want.len(), |c| {
                let core = c.core();
                if !on && core.character_row_counter == 0 && core.scan_line_counter == k && core.horizontal_counter == 10 {
                    set(c, 8, 3);
                    on = true;
                }
            });
            let got: Vec<(u8, u8)> = seen[k as usize..].iter().map(|l| (l.0, l.1)).collect();
            assert_eq!(got, want, "R9 = {r9}, R8 = 3 on C9 = {k}");
        }
        // Tables p240: R8 = 0 written on C4 = 1, C9 = j of an even (R9 = 7) or odd (R9 = 6) frame.
        let exits: [(u8, bool, u8, &[(u8, u8)]); 2] = [
            (7, false, 1, &[(1, 2), (1, 3), (1, 4), (1, 5), (1, 6), (1, 7), (2, 0)]),
            (6, true, 1, &[(1, 2), (1, 3), (1, 4), (1, 5), (1, 6), (2, 0), (2, 1), (2, 2)]),
        ];
        for (r9, odd, j, want) in exits {
            let mut c = typed(4, 10, 0);
            set(&mut c, 9, r9);
            set(&mut c, 8, 3);
            // To a frame of that parity: in interlace video mode it starts on C9 = ParityFrame.
            let mut row_was = 1;
            loop {
                let l = lines(&mut c, 1, |_| {})[0];
                let start = row_was != 0 && l.0 == 0;
                row_was = l.0;
                if start && (l.1 & 1 != 0) == odd {
                    break;
                }
            }
            let mut off = false;
            let seen = lines(&mut c, 30, |c| {
                let core = c.core();
                if !off && core.character_row_counter == 1 && core.scan_line_counter == j && core.horizontal_counter == 10 {
                    set(c, 8, 0);
                    off = true;
                }
            });
            let from = seen.iter().position(|l| l.0 == 1 && l.1 == j).unwrap() + 1;
            let got: Vec<(u8, u8)> = seen[from..from + want.len()].iter().map(|l| (l.0, l.1)).collect();
            assert_eq!(got, want, "R9 = {r9}, R8 = 0 on C4 = 1, C9 = {j}");
        }
    }

    #[test]
    fn interlace_video_mode_with_r9_odd_alternates_row_parity() {
        // R9 = 7 on an even frame: 5 even lines on row 0, 4 odd lines on row 1.
        let mut c = crtc(4, 0);
        set(&mut c, 8, 3);
        frame(&mut c, |_| {});
        let seen = lines(&mut c, 9, |_| {});
        let shown: Vec<(u8, u8)> = seen.iter().map(|l| (l.0, l.2)).collect();
        assert_eq!(shown, [(0, 2), (0, 4), (0, 6), (0, 8), (1, 1), (1, 3), (1, 5), (1, 7), (2, 0)]);
    }

    #[test]
    fn interlace_adds_a_line_to_the_even_frame() {
        let mut c = crtc(4, 0);
        set(&mut c, 6, 2);
        set(&mut c, 8, 1);
        let mut frames = Vec::new();
        for _ in 0..4 {
            frames.push(frame(&mut c, |_| {}));
        }
        assert!(frames.contains(&41) && frames.contains(&40), "{frames:?}");
        assert_ne!(frames[2], frames[3]);
    }

    /// CRTC Compendium 19.6.3: CRTC 2 adds one line at the end of the frame whose ParityR6 is odd.
    #[test]
    fn crtc_2_interlace_adds_a_line_to_every_other_frame() {
        let mut c = typed(2, 4, 0);
        set(&mut c, 6, 2);
        set(&mut c, 8, 1);
        let frames: Vec<u32> = (0..4).map(|_| frame(&mut c, |_| {})).collect();
        assert!(frames.contains(&41) && frames.contains(&40), "{frames:?}");
        assert_ne!(frames[2], frames[3]);
    }

    /// CRTC Compendium 19.8.3: in interlace video mode with R9 = 7, CRTC 2 keeps C9 counting 0 to 7
    /// but shows C9.IVM × 2 + parity, and the pointer steps every 4 lines.
    #[test]
    fn crtc_2_video_mode_shows_every_other_line_and_steps_the_pointer_every_4() {
        let mut c = typed(2, 4, 0);
        set(&mut c, 6, 2);
        set(&mut c, 8, 3);
        for _ in 0..3 {
            frame(&mut c, |_| {});
        }
        let mut seen = Vec::new();
        let mut c9 = Vec::new();
        while seen.len() < 9 {
            c.step(MasterClockTick::default());
            if c.core().horizontal_counter == 0 {
                let a = c.read_address();
                seen.push(((a >> 11) & 7, (a & 0x7ff) >> 1));
                c9.push(c.core().scan_line_counter);
            }
        }
        assert_eq!(c9[..8], [1, 2, 3, 4, 5, 6, 7, 0]);
        let p = seen[0].0 & 1;
        let shown: Vec<usize> = seen.iter().map(|s| s.0).collect();
        assert_eq!(shown, [2 + p, 4 + p, 6 + p, p, 2 + p, 4 + p, 6 + p, p, 2 + p]);
        // The pointer moves on at C9 = 4 (after C9 = R9 / 2) and C9 = 0.
        assert_eq!(seen[2].1, seen[0].1);
        assert_eq!(seen[3].1, seen[0].1 + 40);
        assert_eq!(seen[7].1, seen[0].1 + 80);
    }

    #[test]
    fn r0_grown_after_c0_met_r0_1_on_c9_r9_steps_c4_and_c9_goes_on() {
        // Compendium 13.7.2: on C9 = R9 = 7, C0 = 0 and 1 with R0 = 1, then R0 = 63: C4 steps at
        // C0 = 2 and C9 counts on to 8.
        let mut c = crtc(10, 0);
        frame(&mut c, |_| {});
        let mut stage = 0;
        let seen = lines(&mut c, 17, |c| {
            if stage == 0 && c.core().character_row_counter == 1 && c.core().scan_line_counter == 7 && c.core().horizontal_counter == 0 {
                set(c, 0, 1);
                stage = 1;
            } else if stage == 1 && c.core().horizontal_counter == 1 {
                set(c, 0, 63);
                stage = 2;
            }
        });
        let rows: Vec<(u8, u8)> = seen.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(&rows[14..17], &[(1, 7), (2, 8), (2, 9)]);
        assert_eq!(c.core().character_row_counter, 2);
    }

    /// The lines VSYNC lasts in a frame.
    fn vsync_lines(c: &mut Any) -> u32 {
        let mut steps = 0;
        frame(c, |c| {
            if c.core().vsync {
                steps += 1;
            }
        });
        steps / 64
    }

    #[test]
    fn every_type_counts_a_frame_of_r4_plus_one_rows_and_r5_lines() {
        for kind in [1, 2, 4] {
            let mut c = typed(kind, 4, 3);
            frame(&mut c, |_| {});
            assert_eq!(frame(&mut c, |_| {}), 5 * 8 + 3, "type {kind}");
        }
    }

    #[test]
    fn crtc_1_and_2_vsync_lasts_16_lines_3_and_4_r3h() {
        for (kind, lines) in [(0, 8), (1, 16), (2, 16), (4, 8)] {
            let mut c = typed(kind, 38, 0);
            set(&mut c, 7, 30);
            frame(&mut c, |_| {});
            assert_eq!(vsync_lines(&mut c), lines, "type {kind}");
        }
    }

    #[test]
    fn crtc_1_reloads_r12_r13_on_every_line_of_row_0() {
        let mut c = typed(1, 4, 0);
        frame(&mut c, |_| {});
        let mut written = false;
        frame(&mut c, |c| {
            if !written && c.core().scan_line_counter == 3 && c.core().horizontal_counter == 10 {
                set(c, 13, 0x20);
                written = true;
            }
        });
        // Mid-row: the next line of row 0 starts from the new R13.
        let mut c2 = typed(1, 4, 0);
        frame(&mut c2, |_| {});
        let mut seen = None;
        let mut written = false;
        frame(&mut c2, |c| {
            if !written && c.core().scan_line_counter == 3 && c.core().horizontal_counter == 10 {
                set(c, 13, 0x20);
                written = true;
            }
            if written && seen.is_none() && c.core().scan_line_counter == 4 && c.core().horizontal_counter == 0 {
                seen = Some(c.core().address);
            }
        });
        assert_eq!(seen, Some(0x20));
    }

    #[test]
    fn crtc_4_keeps_c4_at_r4_through_the_adjust() {
        let mut c = typed(4, 4, 3);
        frame(&mut c, |_| {});
        let mut rows = Vec::new();
        frame(&mut c, |c| {
            if c.core().vertical_adjust {
                rows.push(c.core().character_row_counter);
            }
        });
        assert!(!rows.is_empty() && rows.iter().all(|r| *r == 4), "{rows:?}");
    }

    #[test]
    fn a_frame_is_r4_plus_one_rows_and_r5_lines() {
        let mut c = crtc(4, 3);
        assert_eq!(frame(&mut c, |_| {}), 5 * 8 + 3);
        assert_eq!(frame(&mut c, |_| {}), 5 * 8 + 3);
        let mut c = crtc(38, 0);
        assert_eq!(frame(&mut c, |_| {}), 312);
    }

    #[test]
    fn r4_written_in_the_last_line_counts_for_the_next_frame() {
        // Split-screen code writes the next split's height early; on the last line of a split
        // the CRTC has already decided that the split ends there.
        let mut c = crtc(7, 0);
        let mut written = false;
        let lines = frame(&mut c, |c| {
            if !written
                && c.core().character_row_counter == 7
                && c.core().scan_line_counter == 7
                && c.core().horizontal_counter == 30
            {
                set(c, 4, 5);
                written = true;
            }
        });
        assert_eq!(lines, 8 * 8);
        assert_eq!(frame(&mut c, |_| {}), 6 * 8);
    }

    #[test]
    fn r4_written_before_the_last_line_ends_the_frame_there() {
        let mut c = crtc(15, 0);
        let lines = frame(&mut c, |c| {
            if c.core().character_row_counter == 3
                && c.core().scan_line_counter == 6
                && c.core().horizontal_counter == 50
            {
                set(c, 4, 3);
            }
        });
        assert_eq!(lines, 4 * 8);
    }
}
