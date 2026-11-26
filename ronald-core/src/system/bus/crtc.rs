use std::fmt;

use num_enum::{IntoPrimitive, TryFromPrimitive};
use serde::{Deserialize, Serialize};

use crate::debug::event::CrtcDebugEvent;
use crate::debug::view::CrtcDebugView;
use crate::debug::{DebugSource, Debuggable, Snapshottable};
use crate::system::clock::MasterClockTick;

pub trait CrtController: Default {
    fn read_byte(&mut self, port: u16) -> u8;
    fn write_byte(&mut self, port: u16, value: u8);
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
/// Technical information sourced from the "Amstrad CPC CRTC Compendium" by Longshot (CC BY-NC-ND).
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitachiHd6845s {
    registers: [u8; 18],
    selected_register: usize,
    /// C0, the character in the line.
    horizontal_counter: u8,
    /// C3l, the characters since HSYNC started.
    horizontal_sync_width_counter: u8,
    /// C4, the character row.
    character_row_counter: u8,
    /// C9, the scan line in the row (also counts the vertical adjust lines on this CRTC).
    scan_line_counter: u8,
    /// VMA', the address the next line starts from (set from R12/R13 at a frame's start, from
    /// VMA when C0 = R1 on a row's last line).
    display_start_address: u16,
    master_clock: MasterClockTick,
    previous_hsync: bool,
    previous_vsync: bool,
    previous_display_enabled: bool,
    previous_address: usize,
    /// In the frame's vertical adjust (R5 lines after its last row).
    #[serde(default)]
    vertical_adjust: bool,
    /// The line ends the frame: C4 and C9 go to 0 at the next line.
    #[serde(default)]
    frame_end_due: bool,
    /// Set at C0 = 0 on a frame's last line (C4 = R4, C9 = R9): the adjust starts unless C0 = 2
    /// finds R5 = 0.
    #[serde(default)]
    adjust_armed: bool,
    /// The adjust has made its one C4 step.
    #[serde(default)]
    adjust_stepped: bool,
    /// Lines of the adjust so far.
    #[serde(default)]
    adjust_lines: u8,
    /// C9 is counted at the next line start: C0 reached 1 on this line.
    #[serde(default)]
    scan_line_managed: bool,
    /// The last line state found at C0 = 0 (for the R4 / R9 write at C0 = 1).
    #[serde(default)]
    last_line_at_0: bool,
    /// VMA, the address of the current character.
    #[serde(default)]
    address: u16,
    /// HSYNC is on.
    #[serde(default)]
    hsync: bool,
    /// VSYNC is on; C3h its lines.
    #[serde(default)]
    vsync: bool,
    #[serde(default)]
    vsync_lines: u8,
    /// VSYNC started inside a line (R7 written with C4): its line count starts at the next line.
    #[serde(default)]
    vsync_mid_line: bool,
    /// C0 reached 2 on the line before: a VSYNC may start at the next C0 = 0.
    #[serde(default)]
    vsync_allowed: bool,
    /// The C4 = R7 equality already gave (or refused) its VSYNC.
    #[serde(default)]
    vsync_blocked: bool,
    #[serde(default)]
    vsync_equal: bool,
    /// The C4 = R7 equality changed during the VSYNC: a new one may follow it.
    #[serde(default)]
    vsync_rearm: bool,
    /// The characters are on (C0 between 0 and R1).
    #[serde(default)]
    horizontal_display: bool,
    /// The border R6 is on until the next frame.
    #[serde(default)]
    vertical_border: bool,
    /// DISPEN of this character and the two before (the R8 skew delays it by 1 or 2).
    #[serde(default)]
    display_history: [bool; 3],
    /// C0 reached R1 on this line.
    #[serde(default)]
    r1_reached: bool,
    /// This character's second half is border.
    #[serde(default)]
    half_border: bool,
}

impl HitachiHd6845s {
    fn register(&self, register: Register) -> u8 {
        self.registers[register as usize]
    }

    fn select_register(&mut self, register: usize) {
        let Ok(register) = Register::try_from(register) else {
            return;
        };

        self.selected_register = register.into();
        self.emit_debug_event(
            CrtcDebugEvent::RegisterSelected { register },
            self.master_clock,
        );
    }

    fn write_register(&mut self, value: u8) {
        if self.selected_register >= self.registers.len() {
            return;
        }
        // The register's own width (CRTC 0).
        let value = match self.selected_register {
            4 | 6 | 7 => value & 0x7f,
            5 | 9 => value & 0x1f,
            12 | 14 => value & 0x3f,
            10 => value & 0x7f,
            11 => value & 0x1f,
            _ => value,
        };
        let was = self.registers[self.selected_register];
        self.registers[self.selected_register] = value;

        self.emit_debug_event(
            CrtcDebugEvent::RegisterWritten {
                register: Register::try_from(self.selected_register).unwrap(),
                is: value,
                was,
            },
            self.master_clock,
        );

        match self.selected_register {
            // R2.JIT: R2 written with C0 still starts the HSYNC in this character.
            2 if !self.hsync && self.horizontal_counter == value => {
                self.horizontal_sync_width_counter = 0;
                self.hsync = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f != 0;
            }
            // R3.JIT: R3l written with the HSYNC's count ends it here.
            3 if self.hsync && self.horizontal_sync_width_counter == value & 0x0f => self.hsync = false,
            7 => self.r7_written(),
            _ => {}
        }
    }

    /// R7 written: with the value of C4, the VSYNC starts at once (C0 > 1) or is blocked for that
    /// equality (C0 < 2); a VSYNC under way goes on.
    fn r7_written(&mut self) {
        let equal = self.character_row_counter == self.register(Register::VerticalSyncPosition);
        if equal != self.vsync_equal {
            self.vsync_blocked = false;
            self.vsync_equal = equal;
        }
        if self.vsync || !equal || self.vsync_blocked {
            return;
        }
        self.vsync_blocked = true;
        if self.horizontal_counter > 1 {
            self.vsync = true;
            self.vsync_mid_line = true;
        }
    }

    fn read_register(&self) -> u8 {
        // TODO: restrict to readable registers
        // TODO: handle type 4 reads (see https://www.cpcwiki.eu/index.php/Extra_CPC_Plus_Hardware_Information#CRTC)
        self.registers[self.selected_register]
    }

    fn last_line(&self) -> bool {
        self.character_row_counter == self.register(Register::VerticalTotal)
            && self.scan_line_counter == self.register(Register::MaximumRasterAddress)
    }

    /// A line starts (C0 back to 0): C4 and C9 take what the line before decided, the pointer
    /// reloads, and this line's states are armed.
    fn line_start(&mut self) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let r9 = self.register(Register::MaximumRasterAddress);
        let row_was = self.character_row_counter;
        let mut frame_start = false;

        if self.scan_line_managed {
            if self.vertical_adjust {
                if !self.adjust_stepped && row_was == r4 && self.scan_line_counter == r9 {
                    // The adjust's one C4 step, on its first line.
                    self.scan_line_counter = 0;
                    self.character_row_counter = (row_was + 1) & 0x7f;
                    self.adjust_stepped = true;
                } else {
                    self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
                }
                if self.adjust_lines > 0 && (self.scan_line_counter == r5 || r5 == 0) {
                    frame_start = true;
                }
                self.adjust_lines = self.adjust_lines.saturating_add(1);
            } else if self.frame_end_due {
                frame_start = true;
            } else if self.scan_line_counter == r9 {
                self.scan_line_counter = 0;
                self.character_row_counter = (row_was + 1) & 0x7f;
            } else {
                self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
            }
        } else if self.frame_end_due || self.scan_line_counter == r9 {
            // C0 never reached 1 (R0 = 0): C9 stays; C4 makes the step that was armed, once.
            if self.frame_end_due {
                frame_start = true;
            } else if !self.adjust_stepped {
                self.character_row_counter = (row_was + 1) & 0x7f;
                self.adjust_stepped = true;
            }
        }
        self.frame_end_due = false;
        self.scan_line_managed = false;

        if frame_start {
            self.character_row_counter = 0;
            self.scan_line_counter = 0;
            self.vertical_adjust = false;
            self.adjust_armed = false;
            self.adjust_stepped = false;
            self.adjust_lines = 0;
            self.vertical_border = false;
            self.display_start_address =
                ((self.register(Register::DisplayStartAddressHigh) as u16 & 0x3f) << 8)
                    | self.register(Register::DisplayStartAddressLow) as u16;
        }
        self.address = self.display_start_address;
        self.horizontal_display = true;
        self.r1_reached = false;

        // The C4 = R7 equality, and the VSYNC lines.
        let equal = self.character_row_counter == self.register(Register::VerticalSyncPosition);
        if equal != self.vsync_equal {
            self.vsync_equal = equal;
            if self.vsync {
                self.vsync_rearm = true;
            } else {
                self.vsync_blocked = false;
            }
        }
        if self.vsync {
            if std::mem::take(&mut self.vsync_mid_line) {
                self.vsync_lines = 0;
            } else {
                self.vsync_lines = (self.vsync_lines + 1) & 0x0f;
                if self.vsync_lines == self.register(Register::HorizontalAndVerticalSyncWidths) >> 4
                {
                    self.vsync = false;
                    self.vsync_blocked = !std::mem::take(&mut self.vsync_rearm);
                }
            }
        }
        if !self.vsync && equal && !self.vsync_blocked && self.vsync_allowed {
            self.vsync = true;
            self.vsync_lines = 0;
            self.vsync_blocked = true;
        }
        self.vsync_allowed = false;

        // The last line: the frame ends, or the adjust starts (decided at C0 = 2).
        self.last_line_at_0 = !self.vertical_adjust && self.last_line();
        if self.last_line_at_0 {
            self.adjust_armed = true;
        }
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        match self.horizontal_counter {
            1 => {
                self.scan_line_managed = true;
                if !self.vertical_adjust {
                    let last = self.last_line();
                    if self.last_line_at_0 && !last {
                        // R4 or R9 written at C0 = 1 on a last line: the line opens the adjust.
                        self.vertical_adjust = true;
                        self.adjust_armed = false;
                        self.adjust_stepped = true;
                        self.adjust_lines = 1;
                    } else {
                        self.adjust_armed = last;
                    }
                }
            }
            2 => {
                self.vsync_allowed = true;
                if std::mem::take(&mut self.adjust_armed) {
                    if self.register(Register::VerticalTotalAdjust) > 0 {
                        self.vertical_adjust = true;
                        self.adjust_stepped = false;
                        self.adjust_lines = 0;
                    } else {
                        self.frame_end_due = true;
                    }
                }
            }
            _ => {}
        }
        // R0 < 2: the adjust armed at C0 = 0 or 1 is never cancelled.
        if self.horizontal_counter == self.register(Register::HorizontalTotal)
            && self.horizontal_counter < 2
            && self.adjust_armed
        {
            self.adjust_armed = false;
            self.vertical_adjust = true;
            self.adjust_stepped = false;
            self.adjust_lines = 0;
        }

        // DISPEN: off from C0 = R1 (the pointer of the row's last line saved there), and from C4 =
        // R6 to the frame's end.
        if self.horizontal_counter == self.register(Register::HorizontalDisplayed) {
            self.horizontal_display = false;
            self.r1_reached = true;
            if self.scan_line_counter == self.register(Register::MaximumRasterAddress) {
                self.display_start_address = self.address;
            }
        }
        if self.character_row_counter == self.register(Register::VerticalDisplayed) {
            let first_line = self.character_row_counter == 0 && self.scan_line_counter == 0;
            if !first_line || !self.horizontal_display {
                self.vertical_border = true;
            }
        }

        // HSYNC from C0 = R2, for R3l characters (none for 0).
        if !self.hsync && self.horizontal_counter == self.register(Register::HorizontalSyncPosition)
        {
            self.horizontal_sync_width_counter = 0;
            self.hsync = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f != 0;
        }

        let first_line_r6 = self.character_row_counter == 0
            && self.scan_line_counter == 0
            && self.register(Register::VerticalDisplayed) == 0;
        let shown = self.horizontal_display && !self.vertical_border;
        self.display_history = [shown, self.display_history[0], self.display_history[1]];
        // Half a character of border: R6 = 0 on the first line, and the line's last character
        // when C0 never met R1 (C0 = R0 takes its place).
        let last_without_r1 =
            self.horizontal_counter == self.register(Register::HorizontalTotal) && !self.r1_reached;
        self.half_border = shown && (first_line_r6 || last_without_r1);
    }
}

impl Snapshottable for HitachiHd6845s {
    type View = CrtcDebugView;

    fn debug_view(&self) -> Self::View {
        CrtcDebugView {
            registers: self.registers,
            selected_register: Register::try_from(self.selected_register).unwrap(),
            horizontal_counter: self.horizontal_counter,
            character_row_counter: self.character_row_counter,
            scan_line_counter: self.scan_line_counter,
            display_start_address: self.display_start_address,
            hsync_active: self.read_horizontal_sync(),
            vsync_active: self.read_vertical_sync(),
            display_enabled: self.read_display_enabled(),
            current_address: self.read_address(),
        }
    }
}

impl Debuggable for HitachiHd6845s {
    const SOURCE: DebugSource = DebugSource::Crtc;
    type Event = CrtcDebugEvent;
}

impl CrtController for HitachiHd6845s {
    fn read_byte(&mut self, port: u16) -> u8 {
        let function = (port >> 8) & 0x03;

        match function {
            2 => 0xff, // TODO: handle read depending on CRTC type
            3 => self.read_register(),
            _ => 0xff, // TODO: properly emulate floating bus
        }
    }

    fn write_byte(&mut self, port: u16, value: u8) {
        let function = (port >> 8) & 0x03;

        match function {
            0 => self.select_register(value as usize),
            1 => self.write_register(value),
            _ => (),
        }
    }

    /// One character (1 µs): the character left behind ends (HSYNC count, pointer), the counters
    /// move on, then the new position's compares.
    fn step(&mut self, master_clock: MasterClockTick) {
        self.master_clock = master_clock;

        let horizontal_counter_was = self.horizontal_counter;
        let scan_line_was = self.scan_line_counter;
        let character_row_was = self.character_row_counter;

        if self.hsync {
            self.horizontal_sync_width_counter = (self.horizontal_sync_width_counter + 1) & 0x0f;
            if self.horizontal_sync_width_counter
                == self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f
            {
                self.hsync = false;
            }
        }
        self.address = (self.address + 1) & 0x3fff;
        if self.horizontal_counter == self.register(Register::HorizontalTotal) {
            self.horizontal_counter = 0;
            self.line_start();
        } else {
            self.horizontal_counter = self.horizontal_counter.wrapping_add(1);
        }
        self.at_character();

        self.emit_debug_event(
            CrtcDebugEvent::CountersChanged {
                character_row_is: self.character_row_counter,
                character_row_was,
                scan_line_is: self.scan_line_counter,
                scan_line_was,
                horizontal_counter_is: self.horizontal_counter,
                horizontal_counter_was,
            },
            master_clock,
        );

        // Check for sync state changes
        let new_hsync = self.read_horizontal_sync();
        let new_vsync = self.read_vertical_sync();
        let new_display_enabled = self.read_display_enabled();
        let new_address = self.read_address();

        if new_hsync != self.previous_hsync {
            self.emit_debug_event(
                CrtcDebugEvent::HorizontalSync { enabled: new_hsync },
                master_clock,
            );
            self.previous_hsync = new_hsync;
        }

        if new_vsync != self.previous_vsync {
            self.emit_debug_event(
                CrtcDebugEvent::VerticalSync { enabled: new_vsync },
                master_clock,
            );
            self.previous_vsync = new_vsync;
        }

        if new_display_enabled != self.previous_display_enabled {
            self.emit_debug_event(
                CrtcDebugEvent::DisplayEnableChanged {
                    enabled: new_display_enabled,
                },
                master_clock,
            );
            self.previous_display_enabled = new_display_enabled;
        }

        if new_address != self.previous_address {
            self.emit_debug_event(
                CrtcDebugEvent::AddressChanged {
                    is: new_address,
                    was: self.previous_address,
                },
                master_clock,
            );
            self.previous_address = new_address;
        }
    }

    /// VMA and C9 as the 16-bit address the Gate Array reads: VMA bits 0-9 to bits 1-10, C9 bits
    /// 0-2 to bits 11-13, VMA bits 12-13 to bits 14-15.
    fn read_address(&self) -> usize {
        let vma = self.address as usize;
        ((vma & 0x3000) << 2)
            | (((self.scan_line_counter & 0b111) as usize) << 11)
            | ((vma & 0x3ff) << 1)
    }

    /// DISPEN, delayed by R8's skew (1 or 2 characters; 3 keeps the border on).
    fn read_display_enabled(&self) -> bool {
        match (self.register(Register::InterlaceAndSkew) >> 4) & 0x03 {
            3 => false,
            skew => self.display_history[skew as usize],
        }
    }

    fn read_horizontal_sync(&self) -> bool {
        self.hsync
    }

    fn read_vertical_sync(&self) -> bool {
        self.vsync
    }

    fn read_half_border(&self) -> bool {
        self.half_border
    }
}

#[derive(Serialize, Deserialize)]
pub enum AnyCrtController {
    HitachiHd6845s(HitachiHd6845s),
}

impl Default for AnyCrtController {
    fn default() -> Self {
        AnyCrtController::HitachiHd6845s(HitachiHd6845s::default())
    }
}

impl Snapshottable for AnyCrtController {
    type View = CrtcDebugView;

    fn debug_view(&self) -> Self::View {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.debug_view(),
        }
    }
}

impl CrtController for AnyCrtController {
    fn read_byte(&mut self, port: u16) -> u8 {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_byte(port),
        }
    }

    fn write_byte(&mut self, port: u16, value: u8) {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.write_byte(port, value),
        }
    }

    fn step(&mut self, master_clock: MasterClockTick) {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.step(master_clock),
        }
    }

    fn read_address(&self) -> usize {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_address(),
        }
    }

    fn read_display_enabled(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_display_enabled(),
        }
    }

    fn read_horizontal_sync(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_horizontal_sync(),
        }
    }

    fn read_vertical_sync(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_vertical_sync(),
        }
    }

    fn read_half_border(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_half_border(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crtc(r4: u8, r5: u8) -> HitachiHd6845s {
        let mut crtc = HitachiHd6845s::default();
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

    fn set(crtc: &mut HitachiHd6845s, register: u8, value: u8) {
        crtc.write_byte(0xbc00, register);
        crtc.write_byte(0xbd00, value);
    }

    /// Steps until the counters are back at the start of a frame; the lines it took.
    fn frame(crtc: &mut HitachiHd6845s, mut at: impl FnMut(&mut HitachiHd6845s)) -> u32 {
        let mut steps = 0;
        loop {
            at(crtc);
            crtc.step(MasterClockTick::default());
            steps += 1;
            if crtc.horizontal_counter == 0
                && crtc.scan_line_counter == 0
                && crtc.character_row_counter == 0
            {
                return steps / 64;
            }
        }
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
                && c.character_row_counter == 7
                && c.scan_line_counter == 7
                && c.horizontal_counter == 30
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
            if c.character_row_counter == 3
                && c.scan_line_counter == 6
                && c.horizontal_counter == 50
            {
                set(c, 4, 3);
            }
        });
        assert_eq!(lines, 4 * 8);
    }
}
