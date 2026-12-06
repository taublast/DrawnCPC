use serde::{Deserialize, Serialize};

use super::{chip_ports, land_early_write, Core, CrtController, Register};
use crate::system::clock::MasterClockTick;

/// CRTC type 2: the Motorola MC6845. It counts a line when the line ends, but whether it was the
/// frame's last line was decided during it ("Last Line", CRTC Compendium 12.4.1); gives an HSYNC of 16 characters when R3l
/// is 0 and a VSYNC of 16 lines, which it drops when it falls during an HSYNC; has no skew and no
/// status register. In interlace it keeps C4 / C9 as they are and shows the lines through its own
/// counter C9.IVM (CRTC Compendium 19.4.3, 19.8.3).
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crtc2 {
    pub(super) core: Core,
    /// "Last Line": the line was found to be the frame's last (C4 = R4, C9 = R9), at its C0 = 0 or
    /// by an R4 / R9 write; once set it holds to the line's end.
    last_line: bool,
    /// "Previous Last Line": C4 = R4 and C9 = R9 on the last character of the latest HSYNC.
    previous_last_line: bool,
    /// "Last Line Management": an R4 / R9 write outside HSYNC may still set "Last Line".
    last_line_management: bool,
    /// The characters were on when the line ended: an HSYNC on C0 = 0 keeps that state.
    display_before_line: bool,
    /// Interlace parity (CRTC Compendium 19.5.4): ParityFrame (odd = true) takes ParityR6 at every
    /// frame start; ParityR6 becomes the other parity when C4 reaches R6, whatever R8.
    #[serde(default)]
    parity_frame: bool,
    #[serde(default)]
    parity_r6: bool,
    /// C9.IVM, the line the display shows in interlace video mode: back to 0 when C9 meets R9 and
    /// when C9 meets R9 / 2, counted all the time (19.8.3).
    #[serde(default)]
    c9_ivm: u8,
    /// This line is the frame's additional interlace line (19.6.3).
    #[serde(default)]
    extra_line: bool,
    /// On an even interlaced frame the VSYNC starts and ends at C0 = R0 / 2 (19.7.2).
    #[serde(default)]
    vsync_start_due: bool,
    #[serde(default)]
    vsync_end_due: bool,
    #[serde(default)]
    vsync_half: bool,
    /// The line that ended was the frame's last.
    #[serde(default)]
    line_was_last: bool,
    /// C0 met R1 on the frame's last line: VMA' takes R12 / R13 as they are at that character's
    /// end, an OUT landing on it included (20.3.3).
    #[serde(default)]
    latch_due: bool,
}

impl Crtc2 {
    fn register(&self, register: Register) -> u8 {
        self.core.register(register)
    }

    /// `jit`: the write lands within the character, after its compares (R1, R2 and R3.JIT).
    fn write_register_at(&mut self, value: u8, jit: bool) {
        let r8_was = self.register(Register::InterlaceAndSkew) & 3;
        let written = self.core.store_register(value);
        match written {
            Some(1) if jit => {
                let end = self.frame_end();
                let met = self.core.horizontal_display
                    && self.core.horizontal_counter == self.register(Register::HorizontalDisplayed);
                let loads = end || self.loads_vma();
                self.core.r1_written(loads);
                if met && end {
                    self.latch_start();
                }
            }
            // Interlace video mode switched on on the first line of an odd frame: the line becomes
            // the additional line and a new line 0 follows (CRTC Compendium 19.6.3).
            Some(8) => {
                let core = &self.core;
                if core.register(Register::InterlaceAndSkew) & 3 == 3
                    && r8_was != 3
                    && self.parity_frame
                    && core.character_row_counter == 0
                    && core.scan_line_counter == 0
                    && !core.vertical_adjust
                {
                    self.extra_line = true;
                    self.c9_ivm = 0;
                }
            }
            // R3l = 0 gives 16 characters (CRTC Compendium 14.6).
            Some(2) if jit => self.core.r2_written(true),
            Some(3) if jit => self.core.r3_written(true),
            Some(7) => self.r7_written(),
            _ => {}
        }
        if matches!(written, Some(4 | 9)) {
            self.r4_r9_written(written == Some(4));
        }
    }

    /// VMA' takes VMA at C0 = R1 on the row's last line, and in interlace video mode with R9 odd
    /// also on the line C9 = R9 / 2: with R9 even, C9 meets R9 first (CRTC Compendium 19.8.3).
    fn loads_vma(&self) -> bool {
        let core = &self.core;
        let r9 = core.register(Register::MaximumRasterAddress);
        core.row_end()
            || (core.register(Register::InterlaceAndSkew) & 3 == 3 && r9 & 1 != 0 && core.scan_line_counter == r9 / 2)
    }

    /// The "end of frame" state C0 = R1 sees: on C0 = 0 still the line before's (20.3.3).
    /// With adjust lines (R5 > 0) the frame's last line is the last of them, not the line C4 = R4,
    /// C9 = R9 before them.
    fn frame_end(&self) -> bool {
        if self.core.horizontal_counter == 0 {
            self.line_was_last
        } else if self.core.vertical_adjust {
            self.last_adjust_line()
        } else {
            self.last_line && self.register(Register::VerticalTotalAdjust) == 0
        }
    }

    /// This adjust line is the frame's last.
    fn last_adjust_line(&self) -> bool {
        self.core.vertical_adjust && self.core.adjust_lines + 1 >= self.register(Register::VerticalTotalAdjust)
    }

    /// C0 = R1 on the frame's last line: VMA' = R12 / R13, read now; the frame start takes VMA'
    /// as it is, so a frame whose last line never meets R1 starts where VMA' last was (20.3.3).
    fn latch_start(&mut self) {
        self.latch_due = true;
    }

    /// C4 = R4 and C9 = R9.
    fn last_line_condition(&self) -> bool {
        self.core.last_line()
    }

    /// R4 or R9 written (CRTC Compendium 12.4.1). On C0 = 0 the line's own evaluation takes the
    /// new R4 but still the old R9. Elsewhere, outside HSYNC and while "Last Line Management" is
    /// on, a write that makes C4 = R4 and C9 = R9 sets "Last Line"; nothing clears it.
    fn r4_r9_written(&mut self, r4: bool) {
        if self.core.vertical_adjust {
            return;
        }
        if self.core.horizontal_counter == 0 {
            if r4 {
                self.evaluate_last_line(self.core.hsync);
            }
        } else if !self.core.hsync && self.last_line_management && self.last_line_condition() {
            self.last_line = true;
        }
    }

    /// The evaluation at C0 = 0: "Last Line" when C4 = R4 and C9 = R9, unless the line before
    /// was a last line already ("Previous Last Line") or an HSYNC is on at this C0 = 0.
    fn evaluate_last_line(&mut self, hsync_on_0: bool) {
        self.last_line = self.last_line_condition() && !self.previous_last_line && !hsync_on_0;
    }

    /// R7 written with the value of C4 starts the VSYNC at once, counting the line as its first,
    /// once per C4 = R7 equality.
    fn r7_written(&mut self) {
        let core = &mut self.core;
        let equal = core.character_row_counter == core.register(Register::VerticalSyncPosition);
        if equal && !core.vsync && !core.vsync_blocked {
            core.vsync = true;
            core.vsync_lines = 0;
            core.vsync_blocked = true;
            core.vsync_equal = true;
        }
    }

    /// R14 to R17 read back, the others 0.
    fn read_register(&self) -> u8 {
        match self.core.selected_register {
            register @ 14..=17 => self.core.registers[register],
            _ => 0,
        }
    }

    /// A line starts: the line that ended is counted with the registers as they are now, its
    /// being the last line decided during it ("Last Line"); the adjust lines have their own counter (C5)
    /// during which C4 still steps when C9 meets R9, and the pointer reloads.
    /// `hsync_over_line_end`: an HSYNC runs over the line's end into C0 = 0.
    fn line_start(&mut self, hsync_over_line_end: bool) {
        let r5 = self.register(Register::VerticalTotalAdjust);
        let r6 = self.register(Register::VerticalDisplayed);
        let r9 = self.register(Register::MaximumRasterAddress);
        let interlace = self.register(Register::InterlaceAndSkew) & 1 != 0;
        let last = std::mem::take(&mut self.last_line);
        self.line_was_last = (last && r5 == 0) || self.last_adjust_line();
        let was_extra = std::mem::take(&mut self.extra_line);
        let core = &mut self.core;
        let row = core.character_row_counter;
        let row_end = core.row_end();
        let mut frame_start = false;
        // C9.IVM: 0 when C9 meets R9 or R9 / 2, else one more (19.8.3).
        self.c9_ivm = if row_end || core.scan_line_counter == r9 / 2 { 0 } else { (self.c9_ivm + 1) & 0x1f };
        if was_extra {
            // The additional line ends the frame; with interlace switched off during it, C4 is
            // not reset and counts on (19.6.3).
            if interlace {
                frame_start = true;
            } else if row_end {
                core.scan_line_counter = 0;
                core.character_row_counter = (row + 1) & 0x7f;
            } else {
                core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
            }
        } else if core.vertical_adjust {
            core.adjust_lines = core.adjust_lines.saturating_add(1);
            if core.adjust_lines >= r5 {
                frame_start = true;
            } else if row_end {
                core.scan_line_counter = 0;
                core.character_row_counter = (row + 1) & 0x7f;
            } else {
                core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
            }
        } else if last {
            if r5 > 0 {
                core.vertical_adjust = true;
                core.adjust_lines = 0;
                core.scan_line_counter = 0;
                core.character_row_counter = (row + 1) & 0x7f;
            } else {
                frame_start = true;
            }
        } else if row_end {
            core.scan_line_counter = 0;
            core.character_row_counter = (row + 1) & 0x7f;
        } else {
            core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
        }

        // An interlaced frame whose ParityR6 is odd ends with one more line, C9 = 0 (19.6.3).
        if frame_start && !was_extra && interlace && self.parity_r6 {
            frame_start = false;
            self.extra_line = true;
            core.character_row_counter = (core.character_row_counter + 1) & 0x7f;
            core.scan_line_counter = 0;
            self.c9_ivm = 0;
        }
        if frame_start {
            self.parity_frame = self.parity_r6;
            self.c9_ivm = 0;
            core.character_row_counter = 0;
            core.scan_line_counter = 0;
            core.vertical_adjust = false;
            core.adjust_lines = 0;
            core.vertical_border = false;
        }
        if core.character_row_counter == r6 && (frame_start || core.character_row_counter != row) {
            self.parity_r6 = !self.parity_frame;
        }
        core.address = core.display_start_address;
        self.display_before_line = core.horizontal_display;
        core.horizontal_display = true;
        core.r1_reached = false;
        // A frame's first line (C4 = C9 = 0) takes no "Last Line" from R4 / R9 writes.
        self.last_line_management = !(core.character_row_counter == 0 && core.scan_line_counter == 0);

        // VSYNC: 16 lines (R3h unused), once per C4 = R7 equality.
        let equal = core.character_row_counter == core.register(Register::VerticalSyncPosition);
        if equal != core.vsync_equal {
            core.vsync_equal = equal;
            core.vsync_blocked = false;
        }
        if core.vsync {
            core.vsync_lines = (core.vsync_lines + 1) & 0x0f;
            if core.vsync_lines == 0 {
                if self.vsync_half {
                    self.vsync_end_due = true;
                } else {
                    core.vsync = false;
                }
            }
        }
        if !core.vsync && !self.vsync_start_due && equal && !core.vsync_blocked {
            core.vsync_blocked = true;
            core.vsync_lines = 0;
            if interlace && !self.parity_frame {
                // An even interlaced frame starts its VSYNC at C0 = R0 / 2 (19.7.2).
                self.vsync_start_due = true;
            } else {
                // A VSYNC due while an HSYNC runs over C0 = 0 does not come for this C4 = R7 (CRTC
                // Compendium 28.1.2).
                core.vsync = !hsync_over_line_end;
                self.vsync_half = false;
            }
        }
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        if self.core.horizontal_counter == self.register(Register::HorizontalTotal) / 2 {
            if std::mem::take(&mut self.vsync_start_due) {
                // During an HSYNC the VSYNC does not come (28.1.2).
                self.core.vsync = !self.core.hsync;
                self.core.vsync_lines = 0;
                self.vsync_half = true;
            }
            if std::mem::take(&mut self.vsync_end_due) {
                self.core.vsync = false;
            }
        }
        let end = self.frame_end();
        let met = self.core.horizontal_counter == self.register(Register::HorizontalDisplayed);
        let loads = end || self.loads_vma();
        self.core.compare_r1(loads);
        if met && end {
            self.latch_start();
        }
        // R6 met on any character: the border holds to the frame's end. On the frame's first
        // line R6 = 0 only gives half characters of border while it lasts, and holds only once
        // C0 meets R1 with R6 still 0 (CRTC Compendium 18.3.2).
        let mut r6_conflict = false;
        if self.core.character_row_counter == self.register(Register::VerticalDisplayed) {
            let core = &self.core;
            let first_line = core.character_row_counter == 0 && core.scan_line_counter == 0 && !core.vertical_adjust;
            r6_conflict = first_line;
            if !first_line || core.horizontal_counter == self.register(Register::HorizontalDisplayed) {
                self.core.vertical_border = true;
            }
        }
        self.core.compare_r2(true);
        if self.core.horizontal_counter == 0 {
            if !self.core.vertical_adjust {
                self.evaluate_last_line(self.core.hsync);
            }
            // During an HSYNC the C0 = 0 test that ends the border is not made: the border of the
            // line before stays on (CRTC Compendium 15.5.2, 15.6). An HSYNC whose last character
            // is this C0 = 0 lets it through (real CRTC 2, Shaker 2 CSYNC relative, R2 = R0 - 4,
            // R3 = 6).
            let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
            let ends_here = (self.core.horizontal_sync_width_counter + 1) & 0x0f == r3l;
            if self.core.hsync && !ends_here && !self.display_before_line {
                self.core.horizontal_display = false;
            }
        }
        // The HSYNC's last character (C0 = R2 + R3 - 1, on the next line if it runs over R0):
        // "Previous Last Line" takes C4 = R4 and C9 = R9; when they differ, "Last Line Management"
        // is on again.
        let r3l = self.register(Register::HorizontalAndVerticalSyncWidths) & 0x0f;
        if self.core.hsync && (self.core.horizontal_sync_width_counter + 1) & 0x0f == r3l {
            self.previous_last_line = self.last_line_condition();
            if !self.previous_last_line {
                self.last_line_management = true;
            }
        }
        let shown = self.core.horizontal_display && !self.core.vertical_border;
        self.core.push_display(shown);
        // Half a character of border on the line's last character when C0 never met R1.
        self.core.half_border = shown && (r6_conflict || self.core.last_without_r1());
    }
}

impl CrtController for Crtc2 {
    chip_ports!();

    /// No status register; the registers read on port 3.
    fn read_byte(&mut self, port: u16) -> u8 {
        match (port >> 8) & 0x03 {
            3 => self.read_register(),
            _ => 0xff, // TODO: properly emulate floating bus
        }
    }

    /// One character (1 µs): the character left behind ends (HSYNC count, pointer), the counters
    /// move on, then the new position's compares.
    fn step(&mut self, master_clock: MasterClockTick) {
        let was = self.core.begin_step(master_clock);
        if std::mem::take(&mut self.latch_due) {
            self.core.display_start_address = self.core.start_address();
        }
        let hsync_over_line_end =
            self.core.hsync && self.core.horizontal_counter == self.register(Register::HorizontalTotal);
        if self.core.next_character() {
            self.line_start(hsync_over_line_end);
        }
        land_early_write!(self);
        self.core.count_hsync_through_r2(false);
        self.at_character();
        let (display, address) = (self.read_display_enabled(), self.read_address());
        self.core.end_step(was, display, address);
    }

    /// In interlace video mode the line shown is C9.IVM × 2 plus the frame's parity (19.8.3).
    fn read_address(&self) -> usize {
        let c9 = if self.register(Register::InterlaceAndSkew) & 3 == 3 {
            (self.c9_ivm << 1 | self.parity_frame as u8) & 0x1f
        } else {
            self.core.scan_line_counter
        };
        self.core.address_with(c9)
    }

    /// No skew.
    fn read_display_enabled(&self) -> bool {
        self.core.display_history[0]
    }

    /// The HSYNC goes to the Gate Array during the character before C0 = R2: its black zone
    /// starts at that character's 4th mode 2 pixel (CRTC Compendium 14.7.1, 15.1).
    fn black_lead(&self) -> usize {
        13
    }
}
