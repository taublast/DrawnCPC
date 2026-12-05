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

    /// The HSYNC just ended was cut by an R3 write (R3.JIT): it ends a quarter µs later than one
    /// that ends on its count.
    fn read_hsync_cut(&self) -> bool {
        false
    }

    /// The HSYNC whose end raises the Gate Array's interrupt.
    fn read_interrupt_hsync(&self) -> bool {
        self.read_horizontal_sync()
    }

    /// The CRTC type the chip behaves as (0, 1, 2 or 4; 3 behaves as 4).
    fn set_type(&mut self, _kind: u8) {}
    /// An ASIC CRTC (types 3 and 4) misses an OUT (C),r on its 3rd µs and takes it on the 4th.
    fn late_out(&self) -> bool {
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
    /// The frame's parity (odd = true); ParityR6 the next frame's, set when C4 reaches R6;
    /// ParityC9 bit 0 of C9 as interlace video mode shows it.
    #[serde(default)]
    parity_frame: bool,
    #[serde(default)]
    parity_r6: bool,
    #[serde(default)]
    parity_c9: bool,
    /// This line counts C9 in interlace video mode (R8 = 3 when the line started).
    #[serde(default)]
    ivm_line: bool,
    /// The frame's extra interlace line.
    #[serde(default)]
    extra_line: bool,
    /// A VSYNC of an even interlaced frame waits for C0 = R0 / 2; one started there ends there.
    #[serde(default)]
    mid_vsync_due: bool,
    #[serde(default)]
    vsync_half: bool,
    #[serde(default)]
    vsync_end_due: bool,
    /// C0 met R0 = 1 on a row's last line (C9 = R9): if R0 grows, C4 steps at C0 = 2 and C9
    /// goes on counting instead of going back to 0.
    #[serde(default)]
    c4_step_due: bool,
    #[serde(default)]
    c9_goes_on: bool,
    /// The adjust that step opened runs until C9 meets R5 (through 31 when R5 = 0).
    #[serde(default)]
    adjust_to_r5: bool,
    /// The last HSYNC was cut by an R3 write.
    #[serde(default)]
    hsync_cut: bool,
    /// The HSYNC of the previous character, the one CRTC 3 and 4 end their interrupts on.
    #[serde(default)]
    hsync_previous: bool,
    /// The CRTC type: 0 (HD6845S / UM6845, all the counting above), 1 (UM6845R), 2 (MC6845)
    /// or 4 (the AMS40226 and the Plus ASIC). Types 1, 2 and 4 count in `line_start_other`.
    #[serde(default)]
    kind: u8,
    /// R6's border condition as CRTC 1's status register reports it (set when C0 = R0).
    #[serde(default)]
    status_border: bool,
}

impl HitachiHd6845s {
    fn register(&self, register: Register) -> u8 {
        self.registers[register as usize]
    }

    /// C0 = R2 starts an HSYNC: on CRTC 0 and 1 not when R3l is 0; CRTC 2, 3 and 4 then give one
    /// of 16 characters (CRTC Compendium 14.6).
    fn hsync_starts(&self) -> bool {
        self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f != 0 || matches!(self.kind, 2 | 4)
    }

    /// Only the number's 5 low bits count; R18 to R31 select nothing that can be written.
    fn select_register(&mut self, register: usize) {
        let number = register & 0x1f;
        self.selected_register = number;
        let register = Register::try_from(number).unwrap_or(Register::Unused);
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
                register: Register::try_from(self.selected_register).unwrap_or(Register::Unused),
                is: value,
                was,
            },
            self.master_clock,
        );

        match self.selected_register {
            // R1.JIT: R1 written with C0 still ends the characters in this one (CRTC Compendium
            // 17.5: R1 = 0 written on the microsecond of C0 = 0 gives a border line).
            1 if self.horizontal_display && self.horizontal_counter == value => {
                self.horizontal_display = false;
                self.r1_reached = true;
                self.display_history[0] = false;
                if self.row_end() {
                    self.display_start_address = self.address;
                }
            }
            // R2.JIT: R2 written with C0 still starts the HSYNC in this character.
            2 if !self.hsync && self.horizontal_counter == value => {
                self.horizontal_sync_width_counter = 0;
                self.hsync = self.hsync_starts();
                self.hsync_cut = false;
            }
            // R3.JIT: R3l written with the HSYNC's count ends it here.
            3 if self.hsync && self.horizontal_sync_width_counter == value & 0x0f => {
                self.hsync = false;
                self.hsync_cut = true;
            }
            7 => self.r7_written(),
            _ => {}
        }
    }

    /// R7 written: with the value of C4, the VSYNC starts at once (C0 > 1) or is blocked for that
    /// equality (C0 < 2); a VSYNC under way goes on.
    fn r7_written(&mut self) {
        let equal = self.character_row_counter == self.register(Register::VerticalSyncPosition);
        if self.kind != 0 {
            // CRTC 1 and 2 start a VSYNC at once, counting the line as its first; 3 and 4 only
            // on C4 = R7 with C9 = C0 = 0.
            if equal && !self.vsync && !self.vsync_blocked && self.kind != 4 {
                self.vsync = true;
                self.vsync_lines = 0;
                self.vsync_blocked = true;
                self.vsync_equal = true;
            }
            return;
        }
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

    /// The registers a read returns: R12 to R17 on CRTC 0, R14 to R17 on 1 and 2 (1 answers R31
    /// with 255), the register number's 3 low bits on 3 and 4; 0 for the rest.
    fn read_register(&self) -> u8 {
        let register = self.selected_register;
        match self.kind {
            0 if (12..=17).contains(&register) => self.registers[register],
            1 | 2 if (14..=17).contains(&register) => self.registers[register],
            1 if register == 31 => 0xff,
            4 => match register & 7 {
                // 0, 1: R16 / R17; 2, 3: the status registers R10 / R11 (not modelled yet: 0).
                0 => self.registers[16],
                1 => self.registers[17],
                4 => self.registers[12],
                5 => self.registers[13],
                6 => self.registers[14],
                7 => self.registers[15],
                _ => 0,
            },
            _ => 0,
        }
    }

    fn last_line(&self) -> bool {
        self.character_row_counter == self.register(Register::VerticalTotal) && self.row_end()
    }

    /// R8 = 1 or 3: interlace sync (extra line, mid-line VSYNC); 3: interlace video mode.
    fn interlace(&self) -> bool {
        self.register(Register::InterlaceAndSkew) & 1 != 0
    }

    fn ivm(&self) -> bool {
        self.register(Register::InterlaceAndSkew) & 3 == 3
    }

    /// C9 as the display sees it: in interlace video mode doubled, bit 0 the parity (5 bits).
    fn shown_scan_line(&self) -> u8 {
        if self.ivm_line {
            ((self.scan_line_counter << 1) | self.parity_c9 as u8) & 0x1f
        } else {
            self.scan_line_counter
        }
    }

    /// C9 = R9, the row's last line. The line R8 goes to 3 compares C9 with "R9 or ParityFrame";
    /// in interlace video mode the doubled C9 meets R9 plus the line parity it ends on; the line
    /// R8 goes back to 0, the doubled C9 meets R9 alone.
    fn row_end(&self) -> bool {
        let r9 = self.register(Register::MaximumRasterAddress);
        match (self.ivm_line, self.ivm()) {
            (false, false) => self.scan_line_counter == r9,
            (false, true) => self.scan_line_counter == r9 | self.parity_frame as u8,
            (true, false) => self.shown_scan_line() == r9,
            (true, true) => {
                self.shown_scan_line() == (r9 + (self.parity_c9 as u8 ^ (r9 & 1))) & 0x1f
            }
        }
    }

    /// A row starts (C9 back to 0): with R9 odd, interlace video mode alternates the line parity
    /// from row to row.
    fn row_start(&mut self) {
        if self.register(Register::MaximumRasterAddress) & 1 != 0 {
            self.parity_c9 = (self.character_row_counter & 1 != 0) ^ self.parity_frame;
        }
    }

    /// A line starts (C0 back to 0): C4 and C9 take what the line before decided, the pointer
    /// reloads, and this line's states are armed.
    fn line_start(&mut self) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let row_was = self.character_row_counter;
        let row_end = self.row_end();
        // C0 reached 1 on the line that ends: with R0 = 0 every counter, C3h included, stands still.
        let counted = self.scan_line_managed;
        let mut frame_start = false;
        let was_extra = std::mem::take(&mut self.extra_line);

        self.c4_step_due = false;
        if was_extra {
            frame_start = true;
        } else if std::mem::take(&mut self.c9_goes_on) {
            self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
        } else if self.scan_line_managed {
            if self.vertical_adjust {
                if !self.adjust_stepped && row_was == r4 && row_end {
                    // The adjust's one C4 step, on its first line.
                    self.scan_line_counter = 0;
                    self.character_row_counter = (row_was + 1) & 0x7f;
                    self.adjust_stepped = true;
                    self.row_start();
                } else {
                    self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
                }
                if self.adjust_lines > 0
                    && (self.scan_line_counter == r5 || (r5 == 0 && !self.adjust_to_r5))
                {
                    frame_start = true;
                }
                self.adjust_lines = self.adjust_lines.saturating_add(1);
            } else if self.frame_end_due {
                frame_start = true;
            } else if row_end {
                self.scan_line_counter = 0;
                self.character_row_counter = (row_was + 1) & 0x7f;
                self.row_start();
            } else {
                self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
            }
        } else if self.frame_end_due || row_end {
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
        self.ivm_line = self.ivm();

        // Interlace adds a line to the frame that reached R6 on an even parity (ParityR6 odd).
        if frame_start && !was_extra && self.interlace() && self.parity_r6 {
            self.extra_line = true;
            frame_start = false;
            self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
        }

        if frame_start {
            self.parity_frame = self.parity_r6;
            self.parity_c9 = self.parity_frame;
            self.character_row_counter = 0;
            self.scan_line_counter = 0;
            self.vertical_adjust = false;
            self.adjust_armed = false;
            self.adjust_stepped = false;
            self.adjust_lines = 0;
            self.adjust_to_r5 = false;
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
            } else if counted {
                self.vsync_lines = (self.vsync_lines + 1) & 0x0f;
                if self.vsync_lines == self.register(Register::HorizontalAndVerticalSyncWidths) >> 4
                {
                    if self.vsync_half {
                        // Started half a line in: it ends half a line in.
                        self.vsync_end_due = true;
                    } else {
                        self.end_vsync();
                    }
                }
            }
        }
        // In interlace video mode with R9 odd, a VSYNC on an odd row waits for its line 2 when the
        // row starts on line 0 (the even and odd frames then sync alike).
        let held = self.ivm_line
            && self.register(Register::MaximumRasterAddress) & 1 != 0
            && self.character_row_counter & 1 != 0
            && self.shown_scan_line() == 0;
        if !self.vsync && equal && !self.vsync_blocked && self.vsync_allowed && !held {
            self.vsync_blocked = true;
            if self.interlace() && !self.parity_frame {
                // The even frame's VSYNC starts in the middle of the line.
                self.mid_vsync_due = true;
            } else {
                self.vsync = true;
                self.vsync_lines = 0;
                self.vsync_half = false;
            }
        }
        self.vsync_allowed = false;

        // The last line: the frame ends, or the adjust starts (decided at C0 = 2).
        self.last_line_at_0 = !self.vertical_adjust && self.last_line();
        if self.last_line_at_0 {
            self.adjust_armed = true;
        }
    }

    /// A line starts on CRTC 1, 2 or 4: the line that ended is counted with the registers as they
    /// are now (the last line is C4 = R4 and C9 = R9 at that moment; on CRTC 2 it was decided at
    /// the ended line's start), the adjust lines have their own counter (C5), and the pointer
    /// reloads.
    fn line_start_other(&mut self, hsync_over_line_end: bool) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let r9 = self.register(Register::MaximumRasterAddress);
        let row = self.character_row_counter;
        let row_end = self.scan_line_counter == r9;
        let last = if self.kind == 2 { self.last_line_at_0 } else { row == r4 && row_end };
        let mut frame_start = false;
        if self.vertical_adjust {
            self.adjust_lines = self.adjust_lines.saturating_add(1);
            if self.adjust_lines >= r5 {
                frame_start = true;
            } else if self.kind != 4 && row_end {
                // 1 and 2: C4 steps when C9 meets R9, whatever R4.
                self.scan_line_counter = 0;
                self.character_row_counter = (row + 1) & 0x7f;
            } else {
                self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
            }
        } else if last {
            if r5 > 0 {
                self.vertical_adjust = true;
                self.adjust_lines = 0;
                self.scan_line_counter = 0;
                // 3 and 4 keep C4 at R4 through the adjust.
                if self.kind != 4 {
                    self.character_row_counter = (row + 1) & 0x7f;
                }
            } else {
                frame_start = true;
            }
        } else if row_end {
            self.scan_line_counter = 0;
            self.character_row_counter = (row + 1) & 0x7f;
        } else {
            self.scan_line_counter = (self.scan_line_counter + 1) & 0x1f;
        }

        let start_address = ((self.register(Register::DisplayStartAddressHigh) as u16 & 0x3f) << 8)
            | self.register(Register::DisplayStartAddressLow) as u16;
        if frame_start {
            self.character_row_counter = 0;
            self.scan_line_counter = 0;
            self.vertical_adjust = false;
            self.adjust_lines = 0;
            self.vertical_border = false;
            self.display_start_address = start_address;
        }
        // CRTC 1 reloads the pointer from R12 / R13 on every line of C4 = 0.
        if self.kind == 1 && self.character_row_counter == 0 {
            self.display_start_address = start_address;
        }
        self.address = self.display_start_address;
        self.horizontal_display = true;
        self.r1_reached = false;
        self.last_line_at_0 = !self.vertical_adjust && self.last_line();

        // VSYNC: 16 lines on CRTC 1 and 2 (R3h unused), R3h lines (0: 16) on 3 and 4; 1 and 2
        // start it once per C4 = R7 equality, 3 and 4 whenever C4 = R7 with C9 = 0.
        let r7 = self.register(Register::VerticalSyncPosition);
        let equal = self.character_row_counter == r7;
        if equal != self.vsync_equal {
            self.vsync_equal = equal;
            self.vsync_blocked = false;
        }
        if self.vsync {
            self.vsync_lines = (self.vsync_lines + 1) & 0x0f;
            let length = if self.kind == 4 {
                self.register(Register::HorizontalAndVerticalSyncWidths) >> 4
            } else {
                0
            };
            if self.vsync_lines == length {
                self.vsync = false;
            }
        }
        let start = if self.kind == 4 {
            equal && self.scan_line_counter == 0
        } else {
            equal && !self.vsync_blocked
        };
        if !self.vsync && start {
            // CRTC 2: a VSYNC due while an HSYNC runs over C0 = 0 does not come for this
            // C4 = R7 (CRTC Compendium 28.1.2).
            self.vsync = !(self.kind == 2 && hsync_over_line_end);
            self.vsync_lines = 0;
            self.vsync_blocked = true;
        }
    }

    fn end_vsync(&mut self) {
        self.vsync = false;
        self.vsync_end_due = false;
        self.vsync_blocked = !std::mem::take(&mut self.vsync_rearm);
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        if self.horizontal_counter == self.register(Register::HorizontalTotal) / 2 {
            if std::mem::take(&mut self.mid_vsync_due) {
                self.vsync = true;
                self.vsync_lines = 0;
                self.vsync_half = true;
            } else if self.vsync_end_due {
                self.end_vsync();
            }
        }
        // CRTC 0's C0 = 1 and C0 = 2 states (the other types decide at the line's end).
        match if self.kind == 0 { self.horizontal_counter } else { u8::MAX } {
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
                self.c4_step_due =
                    self.register(Register::HorizontalTotal) == 1 && self.row_end();
            }
            2 => {
                self.vsync_allowed = true;
                if std::mem::take(&mut self.c4_step_due) {
                    // R0 grew after C0 met R0 = 1 on C9 = R9: C4 steps now; on the frame's last
                    // line the adjust goes on from C9, elsewhere C9 just counts on.
                    self.character_row_counter = (self.character_row_counter + 1) & 0x7f;
                    if self.vertical_adjust {
                        self.adjust_stepped = true;
                        self.adjust_to_r5 = true;
                    } else {
                        self.c9_goes_on = true;
                    }
                }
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
        if self.kind == 0
            && self.horizontal_counter == self.register(Register::HorizontalTotal)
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
            if self.row_end() {
                self.display_start_address = self.address;
            }
        }
        let r6 = self.register(Register::VerticalDisplayed);
        match self.kind {
            0 => {
                if self.character_row_counter == r6 {
                    self.parity_r6 = !self.parity_frame;
                    let first_line = self.character_row_counter == 0 && self.scan_line_counter == 0;
                    if !first_line || !self.horizontal_display {
                        self.vertical_border = true;
                    }
                }
            }
            // R6 met on any character: the border holds to the frame's end.
            1 | 2 if self.character_row_counter == r6 => self.vertical_border = true,
            // 3 and 4 test R6 at the line's start only.
            4 if self.horizontal_counter == 0 && self.character_row_counter == r6 => {
                self.vertical_border = true
            }
            _ => {}
        }
        // CRTC 1: R6 = 0 shows border while it stays 0.
        let r6_zero = self.kind == 1 && r6 == 0;

        // HSYNC from C0 = R2, for R3l characters (none for 0).
        if !self.hsync && self.horizontal_counter == self.register(Register::HorizontalSyncPosition)
        {
            self.horizontal_sync_width_counter = 0;
            self.hsync = self.hsync_starts();
            self.hsync_cut = false;
        }

        let first_line_r6 = self.character_row_counter == 0
            && self.scan_line_counter == 0
            && self.register(Register::VerticalDisplayed) == 0;
        let shown = self.horizontal_display && !self.vertical_border && !r6_zero;
        self.display_history = [shown, self.display_history[0], self.display_history[1]];
        // Half a character of border: R6 = 0 on the first line, and the line's last character
        // when C0 never met R1 (C0 = R0 takes its place).
        let last_without_r1 =
            self.horizontal_counter == self.register(Register::HorizontalTotal) && !self.r1_reached;
        // CRTC 0 and 2 send that half border; 1, 3 and 4 do not (CRTC 2 has no R6 = 0 case).
        self.half_border = match self.kind {
            0 => shown && (first_line_r6 || last_without_r1),
            2 => shown && last_without_r1,
            _ => false,
        };
    }
}

impl Snapshottable for HitachiHd6845s {
    type View = CrtcDebugView;

    fn debug_view(&self) -> Self::View {
        CrtcDebugView {
            registers: self.registers,
            selected_register: Register::try_from(self.selected_register).unwrap_or(Register::Unused),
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
            // CRTC 1's status register: bit 5, R6's border condition; 3 and 4 read the registers
            // on both ports; 0 and 2 have no status register.
            2 => match self.kind {
                1 => (self.status_border as u8) << 5,
                4 => self.read_register(),
                _ => 0xff,
            },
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
        self.hsync_previous = self.hsync;

        let horizontal_counter_was = self.horizontal_counter;
        let scan_line_was = self.scan_line_counter;
        let character_row_was = self.character_row_counter;
        // The HSYNC runs over the line's last character into the next line's C0 = 0.
        let hsync_over_line_end =
            self.hsync && self.horizontal_counter == self.register(Register::HorizontalTotal);

        if self.hsync {
            self.horizontal_sync_width_counter = (self.horizontal_sync_width_counter + 1) & 0x0f;
            let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
            // CRTC 1 stops an HSYNC when R3l is 0; the others count 16 characters to reach 0.
            if self.horizontal_sync_width_counter == r3l || (self.kind == 1 && r3l == 0) {
                self.hsync = false;
            }
        }
        if self.kind == 1 && self.horizontal_counter == self.register(Register::HorizontalTotal) {
            self.status_border = self.vertical_border;
        }
        self.address = (self.address + 1) & 0x3fff;
        if self.horizontal_counter == self.register(Register::HorizontalTotal) {
            self.horizontal_counter = 0;
            if self.kind == 0 {
                self.line_start();
            } else {
                self.line_start_other(hsync_over_line_end);
            }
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
            | (((self.shown_scan_line() & 0b111) as usize) << 11)
            | ((vma & 0x3ff) << 1)
    }

    /// DISPEN, delayed by R8's skew (1 or 2 characters; 3 keeps the border on).
    fn read_display_enabled(&self) -> bool {
        // CRTC 1 and 2 have no skew.
        if self.kind == 1 || self.kind == 2 {
            return self.display_history[0];
        }
        match (self.register(Register::InterlaceAndSkew) >> 4) & 0x03 {
            3 => false,
            skew => self.display_history[skew as usize],
        }
    }

    fn set_type(&mut self, kind: u8) {
        self.kind = if kind == 3 { 4 } else { kind };
    }

    fn late_out(&self) -> bool {
        self.kind == 4
    }

    fn read_horizontal_sync(&self) -> bool {
        self.hsync
    }

    /// CRTC 3 and 4 interrupt a microsecond later than CRTC 0, 1 and 2 with the same R2 and R3
    /// (CRTC Compendium 27.6.5).
    fn read_interrupt_hsync(&self) -> bool {
        if self.kind == 4 { self.hsync_previous } else { self.hsync }
    }

    fn read_vertical_sync(&self) -> bool {
        self.vsync
    }

    fn read_half_border(&self) -> bool {
        self.half_border
    }

    fn read_hsync_cut(&self) -> bool {
        self.hsync_cut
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

    fn read_hsync_cut(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_hsync_cut(),
        }
    }

    fn read_interrupt_hsync(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.read_interrupt_hsync(),
        }
    }

    fn set_type(&mut self, kind: u8) {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.set_type(kind),
        }
    }

    fn late_out(&self) -> bool {
        match self {
            AnyCrtController::HitachiHd6845s(crtc) => crtc.late_out(),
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

    /// (C4, C9, C9 as shown) at the start of each of the next `count` lines.
    fn lines(crtc: &mut HitachiHd6845s, count: usize, mut at: impl FnMut(&mut HitachiHd6845s)) -> Vec<(u8, u8, u8)> {
        let mut seen = Vec::new();
        while seen.len() < count {
            at(crtc);
            crtc.step(MasterClockTick::default());
            if crtc.horizontal_counter == 0 {
                seen.push((crtc.character_row_counter, crtc.scan_line_counter, crtc.shown_scan_line()));
            }
        }
        seen
    }

    /// CRTC Compendium 14.6: R3l = 0 gives no HSYNC on CRTC 0 and 1, one of 16 characters on
    /// CRTC 2, 3 and 4.
    #[test]
    fn an_hsync_width_of_0_is_none_on_crtc_0_and_1_and_16_characters_on_the_others() {
        for (kind, width) in [(0, 0), (1, 0), (2, 16), (4, 16)] {
            let mut c = crtc(38, 0);
            c.set_type(kind);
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

    /// CRTC Compendium 27.6.5: with the same R2 and R3, the interrupt comes a microsecond later
    /// on CRTC 3 and 4 than on CRTC 0, 1 and 2; the HSYNC itself does not move.
    #[test]
    fn crtc_4_interrupts_a_microsecond_later() {
        fn end(kind: u8, read: fn(&HitachiHd6845s) -> bool) -> Option<u32> {
            let mut c = crtc(38, 0);
            c.set_type(kind);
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
            assert_eq!(end(kind, |c| c.read_interrupt_hsync()), hsync.map(|e| e + late), "CRTC {kind}");
        }
    }

    /// CRTC Compendium 17.5: R1 = 0 written on the microsecond of C0 = 0 turns that line to
    /// border, on every CRTC type; written a microsecond later it comes too late.
    #[test]
    fn r1_0_written_on_c0_0_gives_a_border_line() {
        for kind in [0, 1, 2, 4] {
            for (written_at, border) in [(0, true), (1, false)] {
                let mut c = crtc(38, 0);
                c.set_type(kind);
                frame(&mut c, |_| {});
                // The first line: steps to C0 = written_at, then R1 = 0 lands in that microsecond.
                for _ in 0..written_at {
                    c.step(MasterClockTick::default());
                }
                set(&mut c, 1, 0);
                let mut shown = 0;
                for _ in written_at..63 {
                    c.step(MasterClockTick::default());
                    shown += c.read_display_enabled() as u32;
                }
                assert_eq!(shown == 0, border, "CRTC {kind}, R1 written at C0 = {written_at}");
            }
        }
    }

    /// CRTC Compendium 28.1.2: on CRTC 2 an HSYNC that runs over C0 = 0 when C4 meets R7 drops
    /// that VSYNC; one ending a character earlier, or CRTC 1, keeps it.
    #[test]
    fn crtc_2_drops_a_vsync_due_during_an_hsync() {
        for (kind, r2, vsync) in [(2, 50, false), (2, 49, true), (1, 50, true)] {
            let mut c = crtc(38, 0);
            c.set_type(kind);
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
            if !written && c.scan_line_counter == 3 && c.horizontal_counter == 10 {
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

    #[test]
    fn r0_grown_after_c0_met_r0_1_on_c9_r9_steps_c4_and_c9_goes_on() {
        // Compendium 13.7.2: on C9 = R9 = 7, C0 = 0 and 1 with R0 = 1, then R0 = 63: C4 steps at
        // C0 = 2 and C9 counts on to 8.
        let mut c = crtc(10, 0);
        frame(&mut c, |_| {});
        let mut stage = 0;
        let seen = lines(&mut c, 17, |c| {
            if stage == 0 && c.character_row_counter == 1 && c.scan_line_counter == 7 && c.horizontal_counter == 0 {
                set(c, 0, 1);
                stage = 1;
            } else if stage == 1 && c.horizontal_counter == 1 {
                set(c, 0, 63);
                stage = 2;
            }
        });
        let rows: Vec<(u8, u8)> = seen.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(&rows[14..17], &[(1, 7), (2, 8), (2, 9)]);
        assert_eq!(c.character_row_counter, 2);
    }

    fn typed(kind: u8, r4: u8, r5: u8) -> HitachiHd6845s {
        let mut c = crtc(r4, r5);
        c.set_type(kind);
        c
    }

    /// The lines VSYNC lasts in a frame.
    fn vsync_lines(c: &mut HitachiHd6845s) -> u32 {
        let mut steps = 0;
        frame(c, |c| {
            if c.vsync {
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
            if !written && c.scan_line_counter == 3 && c.horizontal_counter == 10 {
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
            if !written && c.scan_line_counter == 3 && c.horizontal_counter == 10 {
                set(c, 13, 0x20);
                written = true;
            }
            if written && seen.is_none() && c.scan_line_counter == 4 && c.horizontal_counter == 0 {
                seen = Some(c.address);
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
            if c.vertical_adjust {
                rows.push(c.character_row_counter);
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
