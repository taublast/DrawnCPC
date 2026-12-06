use serde::{Deserialize, Serialize};

use super::{chip_ports, land_early_write, Core, CrtController, Register};
use crate::system::clock::MasterClockTick;

/// CRTC type 4: the CRTC of the AMS40489 (CPC Plus ASIC); type 3, the AMS40226, behaves alike.
/// It counts a line when the line ends, with the registers as they are then; keeps C4 at R4
/// through the adjust; starts a VSYNC of R3h lines whenever C4 = R7 at C9 = 0, never on an R7
/// write; tests R6 at the line's start only; gives an HSYNC of 16 characters when R3l is 0 and
/// hands it to the Gate Array a microsecond late; takes an OUT (C),r on its 4th microsecond; has
/// the R8 skew and reads its registers on both read ports.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crtc4 {
    pub(super) core: Core,
    /// Interlace (CRTC Compendium 19.5.5): the frame's parity (odd = true), switched at every
    /// frame start, and ParityC9, bit 0 of C9 in interlace video mode.
    #[serde(default)]
    parity_frame: bool,
    #[serde(default)]
    parity_c9: bool,
    /// The extra line an even interlaced frame ends with (19.6.4).
    #[serde(default)]
    extra_line: bool,
    /// Lines since C9 last went back to 0 (a VSYNC starts on the first, or the second when
    /// delayed).
    #[serde(default)]
    lines_since_reset: u8,
    /// On an even interlaced frame the VSYNC starts and ends at C0 = R0 / 2 (19.5.5).
    #[serde(default)]
    vsync_start_due: bool,
    #[serde(default)]
    vsync_end_due: bool,
    #[serde(default)]
    vsync_half: bool,
}

impl Crtc4 {
    fn register(&self, register: Register) -> u8 {
        self.core.register(register)
    }

    /// `jit`: the write lands within the character, after its compares (R1, R2 and R3.JIT).
    fn write_register_at(&mut self, value: u8, jit: bool) {
        let r8_was = self.register(Register::InterlaceAndSkew) & 3;
        match self.core.store_register(value) {
            // R8 going to 1 or 3: ParityC9 takes the parity of the current C9 (CRTC Compendium
            // 19.5.5).
            Some(8) => {
                let r8 = self.register(Register::InterlaceAndSkew) & 3;
                if r8 & 1 != 0 && r8 != r8_was {
                    self.parity_c9 = self.core.scan_line_counter & 1 != 0;
                }
            }
            // No R1.JIT: an R1 written within a character counts from the next one, so R1 = 0
            // landing on C0 = 0 comes too late, only on C0 = R0 it is in time (CRTC Compendium
            // 17.5.2).
            // R3l = 0 gives 16 characters (CRTC Compendium 14.6).
            Some(2) if jit => self.core.r2_written(true),
            Some(3) if jit => self.core.r3_written(),
            _ => {}
        }
    }

    /// The register number's 3 low bits pick what reads back: R16, R17, the status registers R10
    /// and R11 (not modelled yet: 0), then R12 to R15.
    fn read_register(&self) -> u8 {
        let registers = &self.core.registers;
        match self.core.selected_register & 7 {
            0 => registers[16],
            1 => registers[17],
            4 => registers[12],
            5 => registers[13],
            6 => registers[14],
            7 => registers[15],
            _ => 0,
        }
    }

    /// A line starts: the line that ended is counted with the registers as they are now (the
    /// last line is C4 = R4 and C9 = R9 at that moment), the adjust lines have their own counter
    /// (C5) while C4 stays at R4, and the pointer reloads.
    fn line_start(&mut self) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let r8 = self.register(Register::InterlaceAndSkew) & 3;
        let r9_odd = self.register(Register::MaximumRasterAddress) & 1 != 0;
        let (interlace, ivm) = (r8 & 1 != 0, r8 == 3);
        let row_end = self.row_end();
        let core = &mut self.core;
        let row = core.character_row_counter;
        let mut frame_end = false;
        let mut reset = false;
        let was_extra = std::mem::take(&mut self.extra_line);
        if was_extra {
            frame_end = true;
        } else if core.vertical_adjust {
            core.adjust_lines = core.adjust_lines.saturating_add(1);
            if core.adjust_lines >= r5 {
                frame_end = true;
            } else {
                core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
            }
        } else if row == r4 && row_end {
            if r5 > 0 {
                core.vertical_adjust = true;
                core.adjust_lines = 0;
                core.scan_line_counter = 0;
                reset = true;
            } else {
                frame_end = true;
            }
        } else if row_end {
            // CRTC Compendium 19.8.4: with R9 odd ParityC9 switches with every C4; in interlace
            // video mode a row starts on C9 = ParityC9.
            core.character_row_counter = (row + 1) & 0x7f;
            if r9_odd {
                self.parity_c9 = !self.parity_c9;
            }
            core.scan_line_counter = if ivm { self.parity_c9 as u8 } else { 0 };
            reset = true;
        } else if ivm {
            core.scan_line_counter = ((core.scan_line_counter + 2) | self.parity_c9 as u8) & 0x1f;
        } else {
            core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
        }

        // An even interlaced frame ends with one more line: C4 stays, C9 is 0 (19.6.4).
        let frame_start = frame_end && !(!was_extra && interlace && !self.parity_frame && {
            self.extra_line = true;
            core.scan_line_counter = 0;
            true
        });
        if frame_start {
            // ParityFrame switches at every frame start, whatever R8 (19.5.5).
            self.parity_frame = !self.parity_frame;
            self.parity_c9 = self.parity_frame;
            core.character_row_counter = 0;
            core.scan_line_counter = if ivm { self.parity_c9 as u8 } else { 0 };
            core.vertical_adjust = false;
            core.adjust_lines = 0;
            core.vertical_border = false;
            core.display_start_address = core.start_address();
            reset = true;
        }
        self.lines_since_reset = if reset { 0 } else { self.lines_since_reset.saturating_add(1) };
        core.address = core.display_start_address;
        core.horizontal_display = true;
        core.r1_reached = false;

        // VSYNC: R3h lines (0: 16), started whenever C4 = R7 on the row's first line. On an even
        // interlaced frame it starts and ends at C0 = R0 / 2; in interlace video mode with R9 odd
        // it comes a line later on an odd C4 of an odd frame (CRTC Compendium 19.5.5).
        if core.vsync {
            core.vsync_lines = (core.vsync_lines + 1) & 0x0f;
            if core.vsync_lines == core.register(Register::HorizontalAndVerticalSyncWidths) >> 4 {
                if self.vsync_half {
                    self.vsync_end_due = true;
                } else {
                    core.vsync = false;
                }
            }
        }
        let r7 = core.register(Register::VerticalSyncPosition);
        let delay = (ivm && r9_odd && self.parity_frame && r7 & 1 != 0) as u8;
        if !core.vsync && !self.vsync_start_due && core.character_row_counter == r7 && self.lines_since_reset == delay {
            if interlace && !self.parity_frame {
                self.vsync_start_due = true;
            } else {
                core.vsync = true;
                core.vsync_lines = 0;
                self.vsync_half = false;
            }
        }
    }

    /// The row's last line: C9 at or past R9 (CRTC Compendium 19.8.4: an R9 below C9 ends the
    /// row too).
    fn row_end(&self) -> bool {
        self.core.scan_line_counter >= self.register(Register::MaximumRasterAddress)
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        if self.core.horizontal_counter == self.register(Register::HorizontalTotal) / 2 {
            if std::mem::take(&mut self.vsync_start_due) {
                self.core.vsync = true;
                self.core.vsync_lines = 0;
                self.vsync_half = true;
            }
            if std::mem::take(&mut self.vsync_end_due) {
                self.core.vsync = false;
            }
        }
        let row_end = self.row_end();
        self.core.compare_r1(row_end);
        // R6 is tested at the line's start only.
        if self.core.horizontal_counter == 0
            && self.core.character_row_counter == self.register(Register::VerticalDisplayed)
        {
            self.core.vertical_border = true;
        }
        self.core.compare_r2(true);
        let shown = self.core.horizontal_display && !self.core.vertical_border;
        self.core.push_display(shown);
    }
}

impl CrtController for Crtc4 {
    chip_ports!();

    /// The registers read on ports 2 and 3.
    fn read_byte(&mut self, port: u16) -> u8 {
        match (port >> 8) & 0x03 {
            2 | 3 => self.read_register(),
            _ => 0xff, // TODO: properly emulate floating bus
        }
    }

    /// One character (1 µs): the character left behind ends (HSYNC count, pointer), the counters
    /// move on, then the new position's compares.
    fn step(&mut self, master_clock: MasterClockTick) {
        let was = self.core.begin_step(master_clock);
        if self.core.next_character() {
            self.line_start();
        }
        land_early_write!(self);
        self.core.count_hsync(false);
        self.at_character();
        let (display, address) = (self.read_display_enabled(), self.read_address());
        self.core.end_step(was, display, address);
    }

    fn read_address(&self) -> usize {
        self.core.address_with(self.core.scan_line_counter)
    }

    fn read_display_enabled(&self) -> bool {
        self.core.skewed_display()
    }

    /// The HSYNC reaches the Gate Array a microsecond after the compare, on the character it
    /// displays then (CRTC Compendium 15.1, p.146): an R2.JIT does not make it later (14.7.2)
    /// and the interrupt comes a microsecond later (27.6.5).
    fn read_ga_hsync(&self) -> bool {
        self.core.hsync_previous
    }

    /// The black zone starts at the 19th mode 2 pixel after the displayed R2 - 1 character
    /// starts, 2 pixels into C0 = R2 (CRTC Compendium 14.7.2).
    fn black_lead(&self) -> usize {
        14
    }

    /// A mode change shows from the 4th mode 2 pixel (CRTC Compendium 9.3.4.1).
    fn mode_switch_pixel(&self) -> usize {
        3
    }

    /// The CTM sold with a CRTC 4 CPC is calibrated for its HSYNC, a microsecond later than CRTC
    /// 0's, so the picture sits where it does on the others (CRTC Compendium 15.1, p.146).
    fn monitor_calibration(&self) -> usize {
        16
    }

    /// An OUT (C),r reaches it on its 4th microsecond, not the 3rd (CRTC Compendium 4.4.3).
    fn late_out(&self) -> bool {
        true
    }
}
