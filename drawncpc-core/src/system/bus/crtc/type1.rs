use serde::{Deserialize, Serialize};

use super::{chip_ports, land_early_write, Core, CrtController, Register};
use crate::system::clock::MasterClockTick;

/// CRTC type 1: the UMC UM6845R. It counts a line when the line ends, with the registers as they
/// are then; reloads the pointer from R12 / R13 on every line of row 0; ends an HSYNC at once
/// when R3l is 0; gives a VSYNC of 16 lines; shows border while R6 is 0; has no skew; and has a
/// status register.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crtc1 {
    pub(super) core: Core,
    /// R6's border condition as the status register reports it (set when C0 = R0).
    status_border: bool,
    /// DISPEN the previous character ended with, after an R1 write within it.
    #[serde(default)]
    previous_display: bool,
    /// The Gate Array's HSYNC the previous character ended with, after an R2 write within it
    /// (R2.JIT starts the HSYNC there, CRTC Compendium 14.7.1).
    #[serde(default)]
    previous_hsync: bool,
    /// Interlace (CRTC Compendium 19.5.3): the frame's parity (odd = true), switched at every
    /// frame start, and ParityC9, the parity of C9 in interlace video mode.
    #[serde(default)]
    parity_frame: bool,
    #[serde(default)]
    parity_c9: bool,
    /// The extra line an even interlaced frame ends with (19.6.2).
    #[serde(default)]
    extra_line: bool,
    /// On an even interlaced frame the VSYNC starts and ends at C0 = R0 / 2 (19.7.2).
    #[serde(default)]
    vsync_start_due: bool,
    #[serde(default)]
    vsync_end_due: bool,
    #[serde(default)]
    vsync_half: bool,
    /// VMA takes R12 / R13 at each line start (not VMA'): from the frame start until C0 = R1 on
    /// the row's last line updates VMA' (CRTC Compendium 11.6).
    #[serde(default)]
    pointer_from_r12: bool,
    /// An RFD (R5 written from 0 on C0 = R0) makes that C0 = R1 test take the parity: C9 = R9
    /// counts only when C9's parity is the one ParityC9 had at the RFD, until the frame ends
    /// (11.6, 11.6.1: the RFD tests R9 with the current parity; an IVM ON/OFF after it changes
    /// the parity of the next frames, not of the test).
    #[serde(default)]
    rfd_parity: bool,
    #[serde(default)]
    rfd_parity_c9: bool,
    /// VMA' and the R12 / R13 reload state before this character's C0 = R1 compare, for an R1
    /// write on C0 = R1 that cancels it (CRTC Compendium 17.4.3).
    #[serde(default)]
    before_r1: (u16, bool),
}

impl Crtc1 {
    fn register(&self, register: Register) -> u8 {
        self.core.register(register)
    }

    /// `jit`: the write lands within the character, after its compares (R1, R2 and R3.JIT).
    fn write_register_at(&mut self, value: u8, jit: bool) {
        let ivm_was = self.ivm();
        let r1_was = self.register(Register::HorizontalDisplayed);
        let r5_was = self.register(Register::VerticalTotalAdjust);
        match self.core.store_register(value) {
            // RFD: R5 going from 0 to another value on C0 = R0 (CRTC Compendium 11.6). On the row's
            // last line it ends the R12 / R13 reloads instead.
            Some(5) if r5_was == 0 && value != 0 && self.core.horizontal_counter == self.register(Register::HorizontalTotal) => {
                self.rfd_parity = true;
                self.rfd_parity_c9 = self.parity_c9;
                self.pointer_from_r12 = !self.row_end();
            }
            Some(8) if self.ivm() != ivm_was => self.ivm_switched(),
            // CRTC 1 takes an R1 written on C0 = R1 in time: when C0 no longer equals R1 the
            // compare this character made never happened (CRTC Compendium 17.4.3).
            Some(1) if jit && self.core.horizontal_counter == r1_was && value != r1_was => {
                let core = &mut self.core;
                core.horizontal_display = true;
                core.r1_reached = false;
                core.display_history[0] = !core.vertical_border && core.register(Register::VerticalDisplayed) != 0;
                (core.display_start_address, self.pointer_from_r12) = self.before_r1;
            }
            Some(1) if jit => {
                let vma_test = self.vma_test();
                let fires = self.core.horizontal_display && self.core.horizontal_counter == self.register(Register::HorizontalDisplayed);
                self.core.r1_written(vma_test);
                self.pointer_from_r12 &= !(fires && vma_test);
            }
            // R3l = 0 gives no HSYNC (CRTC Compendium 14.6).
            Some(2) if jit => self.core.r2_written(false),
            Some(3) if jit => self.core.r3_written(false),
            Some(7) => self.r7_written(),
            _ => {}
        }
    }

    /// C0 = R1's test that copies VMA to VMA': the row's last line, and after an RFD only when
    /// C9's parity is ParityC9 as the RFD found it (CRTC Compendium 11.6.1).
    fn vma_test(&self) -> bool {
        self.row_end() && (!self.rfd_parity || self.ivm() || (self.core.scan_line_counter & 1 != 0) == self.rfd_parity_c9)
    }

    /// Interlace video mode: R8 = 3.
    fn ivm(&self) -> bool {
        self.register(Register::InterlaceAndSkew) & 3 == 3
    }

    /// The row's last line. In interlace video mode C9 counts by 2 and the row ends when C9,
    /// plus 1 if R9 is even, meets R9 leaving out bit 0 (CRTC Compendium 19.8.2).
    fn row_end(&self) -> bool {
        let (c9, r9) = (self.core.scan_line_counter, self.register(Register::MaximumRasterAddress));
        if self.ivm() {
            (c9 + (r9 & 1 == 0) as u8) & 0x1e == r9 & 0x1e
        } else {
            c9 == r9
        }
    }

    /// R8 switched interlace video mode on or off (CRTC Compendium 19.5.3, the tables of pages
    /// 211 and 212). Bit 0 of C9 first flips when C4 is odd and R9 even. Switched on in an even
    /// frame, the parity becomes C4's (R9 even) or even (R9 odd); in an odd frame it is that bit
    /// of C9, and the frame stays odd only when it is odd. Switched off, the frame takes the
    /// parity C9 has.
    fn ivm_switched(&mut self) {
        let core = &mut self.core;
        let r9_even = core.register(Register::MaximumRasterAddress) & 1 == 0;
        let flip = r9_even && core.character_row_counter & 1 != 0;
        let bit = (core.scan_line_counter & 1 != 0) ^ flip;
        let on = core.register(Register::InterlaceAndSkew) & 3 == 3;
        let parity = if !on {
            self.parity_frame = bit;
            bit
        } else if self.parity_frame {
            self.parity_frame = bit;
            bit
        } else {
            r9_even && core.character_row_counter & 1 != 0
        };
        self.parity_c9 = parity;
        core.scan_line_counter = (core.scan_line_counter & !1) | parity as u8;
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

    /// R14 to R17 read back, R31 reads 255, the others 0.
    fn read_register(&self) -> u8 {
        match self.core.selected_register {
            register @ 14..=17 => self.core.registers[register],
            31 => 0xff,
            _ => 0,
        }
    }

    /// A line starts: the line that ended is counted with the registers as they are now (the
    /// last line is C4 = R4 and C9 = R9 at that moment), the adjust lines have their own counter
    /// (C5) during which C4 still steps when C9 meets R9, and the pointer reloads.
    fn line_start(&mut self) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let r8 = self.register(Register::InterlaceAndSkew) & 3;
        let r9_even = self.register(Register::MaximumRasterAddress) & 1 == 0;
        let (interlace, ivm) = (r8 & 1 != 0, r8 == 3);
        let row_end = self.row_end();
        let core = &mut self.core;
        let row = core.character_row_counter;
        // A row starts on C9 = 0, or on C9 = ParityC9 in interlace video mode, where ParityC9
        // switches with every C4 when R9 is even; within a row C9 counts by 2 (19.8.2).
        let next_row = |core: &mut super::Core, parity_c9: &mut bool| {
            core.character_row_counter = (row + 1) & 0x7f;
            *parity_c9 ^= r9_even;
            core.scan_line_counter = if ivm { *parity_c9 as u8 } else { 0 };
        };
        let next_line = if ivm { 2 } else { 1 };
        let was_extra = std::mem::take(&mut self.extra_line);
        let mut frame_end = false;
        if was_extra {
            frame_end = true;
        } else if core.vertical_adjust {
            core.adjust_lines = core.adjust_lines.saturating_add(1);
            if core.adjust_lines >= r5 {
                frame_end = true;
            } else if row_end {
                next_row(core, &mut self.parity_c9);
            } else {
                core.scan_line_counter = (core.scan_line_counter + next_line) & 0x1f;
            }
        } else if row == r4 && row_end {
            if r5 > 0 {
                core.vertical_adjust = true;
                core.adjust_lines = 0;
                next_row(core, &mut self.parity_c9);
            } else {
                frame_end = true;
            }
        } else if row_end {
            next_row(core, &mut self.parity_c9);
        } else {
            core.scan_line_counter = (core.scan_line_counter + next_line) & 0x1f;
        }

        // An even interlaced frame ends with one more line (19.6.2).
        let frame_start = frame_end && !(!was_extra && interlace && !self.parity_frame && {
            self.extra_line = true;
            core.scan_line_counter = (core.scan_line_counter + next_line) & 0x1f;
            true
        });
        if frame_start {
            // ParityFrame switches at every frame start, and ParityC9 takes it (19.5.3).
            self.parity_frame = !self.parity_frame;
            self.parity_c9 = self.parity_frame;
            core.character_row_counter = 0;
            core.scan_line_counter = if ivm { self.parity_c9 as u8 } else { 0 };
            core.vertical_adjust = false;
            core.adjust_lines = 0;
            core.vertical_border = false;
            self.pointer_from_r12 = true;
            self.rfd_parity = false;
        }
        // While C4 = 0, every line start loads VMA from R12 / R13 whatever C9 (CRTC Compendium
        // 12.1, 20.3.2): a C9 = R9 met at C0 = R1 that a later R9 write turns into a mid-row line
        // does not end it.
        if core.character_row_counter == 0 {
            self.pointer_from_r12 = true;
        }
        // Until C0 = R1 on C9 = R9 updates VMA' (C4 = 0's last line, normally), VMA takes R12 /
        // R13 on every line; the rows after start from VMA'. With R1 > R0, C9 = R9 alone ends it
        // and VMA' stays frozen: an R12 / R13 change shows on the C4 = 0 row only (CRTC
        // Compendium 17.4.2, 11.6).
        core.address = if self.pointer_from_r12 {
            core.start_address()
        } else {
            core.display_start_address
        };
        core.horizontal_display = true;
        core.r1_reached = false;

        // VSYNC: 16 lines (R3h unused), once per C4 = R7 equality. On an even interlaced frame it
        // starts and ends at C0 = R0 / 2 (19.7.2).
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
            if interlace && !self.parity_frame {
                self.vsync_start_due = true;
            } else {
                core.vsync = true;
                core.vsync_lines = 0;
                self.vsync_half = false;
            }
        }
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
        let vma_test = self.vma_test();
        self.before_r1 = (self.core.display_start_address, self.pointer_from_r12);
        if self.core.horizontal_counter == self.register(Register::HorizontalDisplayed) {
            self.pointer_from_r12 &= !vma_test;
        } else if vma_test && self.core.last_without_r1() {
            self.pointer_from_r12 = false;
        }
        self.core.compare_r1(vma_test);
        // R6 met on any character: the border holds to the frame's end; R6 = 0 shows border
        // while it stays 0.
        let r6 = self.register(Register::VerticalDisplayed);
        if self.core.character_row_counter == r6 {
            self.core.vertical_border = true;
        }
        self.core.compare_r2(false);
        let shown = self.core.horizontal_display && !self.core.vertical_border && r6 != 0;
        self.core.push_display(shown);
    }
}

impl CrtController for Crtc1 {
    chip_ports!();

    /// C3l overflowing on C0 = R2 ends the HSYNC for an instant and starts it again: the Gate
    /// Array starts its HSYNC count over and sends the monitor a second HSYNC (Compendium 15.3.4).
    fn read_hsync_restart(&self) -> bool {
        self.core.hsync_overflowed
    }

    /// Port 2: the status register, bit 5 R6's border condition; port 3: the registers.
    fn read_byte(&mut self, port: u16) -> u8 {
        match (port >> 8) & 0x03 {
            2 => (self.status_border as u8) << 5,
            3 => self.read_register(),
            _ => 0xff, // TODO: properly emulate floating bus
        }
    }

    /// One character (1 µs): the character left behind ends (HSYNC count, pointer), the counters
    /// move on, then the new position's compares.
    fn step(&mut self, master_clock: MasterClockTick) {
        // R1 written on C0 = R1 still ends the display in that character (CRTC Compendium
        // 17.4.3: CRTC 1 takes it in time, CRTC 2 too late): the Gate Array takes the state the
        // character ended with.
        self.previous_display = self.read_display_enabled();
        self.previous_hsync = self.read_ga_hsync();
        let was = self.core.begin_step(master_clock);
        if self.core.next_character() {
            self.line_start();
            // Status bit 5, set when C0 = R0 for the position that follows: 1 on C4 = R6 and
            // C9 = 0, 0 on C4 = C9 = 0, else kept (CRTC Compendium 21.3.3: an IN at C0 = R0 still
            // reads the old value, one on the next C0 = 0 the new one).
            let core = &self.core;
            if core.scan_line_counter == 0 {
                if core.character_row_counter == core.register(Register::VerticalDisplayed) {
                    self.status_border = true;
                } else if core.character_row_counter == 0 {
                    self.status_border = false;
                }
            }
        }
        land_early_write!(self);
        self.core.count_hsync_through_r2(true);
        self.at_character();
        let (display, address) = (self.read_display_enabled(), self.read_address());
        self.core.end_step(was, display, address);
    }

    fn read_address(&self) -> usize {
        self.core.address_with(self.core.scan_line_counter)
    }

    /// No skew.
    fn read_display_enabled(&self) -> bool {
        self.core.display_history[0]
    }

    fn read_previous_display(&self) -> Option<(bool, bool)> {
        Some((self.previous_display, false))
    }

    fn read_previous_ga_hsync(&self) -> Option<bool> {
        Some(self.previous_hsync)
    }

    /// The HSYNC goes to the Gate Array during the character before C0 = R2: its black zone
    /// starts at that character's 6th mode 2 pixel (CRTC Compendium 14.7.1, 15.1).
    fn black_lead(&self) -> usize {
        11
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(c: &mut Crtc1, register: u8, value: u8) {
        c.write_byte(0xbc00, register);
        c.write_byte(0xbd00, value);
    }

    fn chip(r9: u8) -> Crtc1 {
        let mut c = Crtc1::default();
        for (register, value) in [(0, 63), (1, 40), (2, 46), (3, 0x8e), (4, 10), (5, 0), (6, 8), (7, 30), (9, r9)] {
            set(&mut c, register, value);
        }
        c
    }

    fn step_to(c: &mut Crtc1, c4: u8, c9: u8, c0: u8) {
        loop {
            c.step(MasterClockTick::default());
            let k = &c.core;
            if (k.character_row_counter, k.scan_line_counter, k.horizontal_counter) == (c4, c9, c0) {
                return;
            }
        }
    }

    /// CRTC Compendium 19.8.2: in interlace video mode C9 counts by 2 from ParityC9; with R9 even
    /// the parity switches with every C4, so rows alternate 4 and 3 lines of a 7-line character.
    #[test]
    fn interlace_video_mode_counts_c9_by_two() {
        for (r9, odd, want) in [
            (7, false, [0, 2, 4, 6, 0, 2, 4, 6]),
            (7, true, [1, 3, 5, 7, 1, 3, 5, 7]),
            (6, false, [0, 2, 4, 6, 1, 3, 5, 0]),
            (6, true, [1, 3, 5, 0, 2, 4, 6, 1]),
        ] {
            let mut c = chip(r9);
            set(&mut c, 8, 3);
            step_to(&mut c, 3, 0, 0);
            c.parity_frame = !odd; // the next frame start switches it
            let mut seen = Vec::new();
            while seen.len() < 9 {
                c.step(MasterClockTick::default());
                let k = &c.core;
                if k.horizontal_counter == 0 && (k.character_row_counter == 0 || !seen.is_empty()) {
                    if seen.is_empty() && k.scan_line_counter != odd as u8 {
                        continue;
                    }
                    seen.push(k.scan_line_counter);
                }
            }
            assert_eq!(seen[..8], want, "R9 = {r9}, odd frame: {odd}");
        }
    }

    /// CRTC Compendium 17.4.3: an R1 written on C0 = R1 counts for that character's compare, so
    /// R1 moved away on the row's last line leaves VMA' as it was and the next row repeats it.
    #[test]
    fn r1_moved_on_c0_r1_cancels_that_compare() {
        for (write, row3) in [(false, 0x3000 + 120), (true, 0x3000 + 80)] {
            let mut c = chip(7);
            set(&mut c, 12, 0x30);
            set(&mut c, 13, 0);
            step_to(&mut c, 0, 0, 0);
            step_to(&mut c, 2, 7, 40);
            if write {
                set(&mut c, 1, 70);
                assert!(c.read_display_enabled(), "the character stays displayed");
            }
            step_to(&mut c, 3, 0, 0);
            assert_eq!(c.core.address, row3, "R1 written: {write}");
        }
    }

    /// CRTC Compendium 11.6.1: after an RFD (R5 written from 0 on C0 = R0) the C0 = R1 test on
    /// C9 = R9 holds only when C9's parity is ParityC9. With R9 = 7 on an even parity VMA' is
    /// never updated and every line takes R12 / R13 again (rows repeat); on an odd parity the rows
    /// go on as usual.
    #[test]
    fn rfd_on_an_even_parity_with_r9_odd_repeats_the_rows() {
        for (odd, row1, row2) in [(false, 0x3000, 0x3000), (true, 0x3000 + 40, 0x3000 + 80)] {
            let mut c = chip(7);
            set(&mut c, 12, 0x30);
            set(&mut c, 13, 0);
            step_to(&mut c, 0, 0, 0);
            c.parity_c9 = odd;
            step_to(&mut c, 0, 2, 63);
            set(&mut c, 5, 1);
            set(&mut c, 5, 0);
            step_to(&mut c, 1, 0, 0);
            assert_eq!(c.core.address, row1, "row 1, odd {odd}");
            step_to(&mut c, 2, 0, 0);
            assert_eq!(c.core.address, row2, "row 2, odd {odd}");
        }
    }

    /// CRTC Compendium 11.6.2: an IVM ON/OFF after the RFD sets the even parity for the next
    /// frame; the RFD's own test keeps the odd parity it found, so the rows do not repeat.
    #[test]
    fn an_ivm_on_off_after_the_rfd_keeps_its_parity() {
        let mut c = chip(7);
        set(&mut c, 12, 0x30);
        set(&mut c, 13, 0);
        step_to(&mut c, 0, 0, 0);
        c.parity_c9 = true;
        step_to(&mut c, 0, 2, 63);
        set(&mut c, 5, 1);
        set(&mut c, 5, 0);
        step_to(&mut c, 0, 4, 10);
        set(&mut c, 8, 3);
        set(&mut c, 8, 0);
        assert!(!c.parity_c9, "IVM ON/OFF on an even C9 sets the even parity");
        step_to(&mut c, 1, 0, 0);
        assert_eq!(c.core.address, 0x3000 + 40, "row 1");
        step_to(&mut c, 2, 0, 0);
        assert_eq!(c.core.address, 0x3000 + 80, "row 2");
    }

    /// CRTC Compendium 21.3.3: status bit 5 turns 1 for the line where C4 = R6, 0 for C4 = C9 =
    /// 0; read on C0 = R0 it still has the old value, on the next C0 = 0 the new one.
    #[test]
    fn status_bit_5_follows_the_r6_border_of_the_coming_line() {
        let mut c = chip(7);
        let status = |c: &mut Crtc1| c.read_byte(0xbe00);
        step_to(&mut c, 7, 7, 63);
        assert_eq!(status(&mut c), 0, "C4 = 7, C0 = R0");
        c.step(MasterClockTick::default());
        assert_eq!(status(&mut c), 0x20, "C4 = R6 = 8, C0 = 0");
        step_to(&mut c, 10, 7, 63);
        assert_eq!(status(&mut c), 0x20, "last line, C0 = R0");
        c.step(MasterClockTick::default());
        assert_eq!(status(&mut c), 0, "C4 = C9 = C0 = 0");
    }

    /// CRTC Compendium 19.5.3, tables p211-212: OUT R8,3 then OUT R8,0 within a line; bit 0 of
    /// C9 in interlace video mode, after it, and the frame's parity after.
    #[test]
    fn r8_switching_interlace_video_mode_sets_the_parities_as_the_tables_show() {
        // (frame odd, R9, C4, C9.0) -> (C9.0 in IVM, C9.0 after, frame odd after)
        for ((odd, r9, c4, bit), want) in [
            ((false, 6, 1, 0), (1, 0, false)), // D, H
            ((false, 6, 1, 1), (1, 0, false)), // B, F
            ((false, 6, 0, 1), (0, 0, false)), // Q, U
            ((false, 7, 0, 1), (0, 0, false)), // R, V
            ((false, 7, 1, 1), (0, 0, false)), // C, G
            ((true, 6, 1, 0), (1, 0, false)),  // L, N
            ((true, 6, 1, 1), (0, 1, true)),   // A, J2
            ((true, 6, 0, 1), (1, 1, true)),   // P, Y2
            ((true, 6, 0, 0), (0, 0, false)),  // ZA, ZC
            ((true, 7, 0, 0), (0, 0, false)),  // ZB, ZD
            ((true, 7, 1, 0), (0, 0, false)),  // M, O
        ] {
            let mut c = chip(r9);
            step_to(&mut c, c4, 2 + bit, 4);
            c.parity_frame = odd;
            set(&mut c, 8, 3);
            let on = c.core.scan_line_counter & 1;
            set(&mut c, 8, 0);
            let off = c.core.scan_line_counter & 1;
            assert_eq!((on, off, c.parity_frame), want, "frame odd {odd}, R9 = {r9}, C4 = {c4}, C9.0 = {bit}");
        }
    }
}
