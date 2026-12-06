use serde::{Deserialize, Serialize};

use super::{chip_ports, land_early_write, Core, CrtController, Register};
use crate::system::clock::MasterClockTick;

/// CRTC type 0: the Hitachi HD6845S and the UMC UM6845. It decides a line's fate early: C9 and C4
/// count at the line's start from what C0 = 1 and C0 = 2 decided on the line before, the adjust
/// is armed at C0 = 0 and opened at C0 = 2, and R0 < 2 stops the counters. It has interlace sync
/// and interlace video mode, the R8 skew, and reads R12 to R17.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crtc0 {
    pub(super) core: Core,
    /// The line ends the frame: C4 and C9 go to 0 at the next line.
    frame_end_due: bool,
    /// Set at C0 = 0 on a frame's last line (C4 = R4, C9 = R9): the adjust starts unless C0 = 2
    /// finds R5 = 0.
    adjust_armed: bool,
    /// The adjust has made its one C4 step.
    adjust_stepped: bool,
    /// C9 is counted at the next line start: C0 reached 1 on this line.
    scan_line_managed: bool,
    /// The last line state found at C0 = 0 (for the R4 / R9 write at C0 = 1).
    last_line_at_0: bool,
    /// VSYNC started inside a line (R7 written with C4): its line count starts at the next line.
    vsync_mid_line: bool,
    /// C0 reached 2 on the line before: a VSYNC may start at the next C0 = 0.
    vsync_allowed: bool,
    /// The C4 = R7 equality changed during the VSYNC: a new one may follow it.
    vsync_rearm: bool,
    /// The frame's parity (odd = true); ParityR6 the next frame's, set when C4 reaches R6;
    /// ParityC9 bit 0 of C9 as interlace video mode shows it.
    parity_frame: bool,
    parity_r6: bool,
    parity_c9: bool,
    /// This line counts C9 in interlace video mode (R8 = 3 when the line started).
    ivm_line: bool,
    /// The frame's extra interlace line.
    extra_line: bool,
    /// A VSYNC of an even interlaced frame waits for C0 = R0 / 2; one started there ends there.
    mid_vsync_due: bool,
    vsync_half: bool,
    vsync_end_due: bool,
    /// C0 met R0 = 1 on a row's last line (C9 = R9): if R0 grows, C4 steps at C0 = 2 and C9
    /// goes on counting instead of going back to 0.
    c4_step_due: bool,
    c9_goes_on: bool,
    /// The adjust that step opened runs until C9 meets R5 (through 31 when R5 = 0).
    adjust_to_r5: bool,
    /// C9 was counted at the line start before this one (C0 reached 1 on the line before it).
    counted_before: bool,
    /// R0 = 0 froze C9 at R9 after C4 made its step: C9 goes to 0 when it is counted again.
    scan_line_reset_due: bool,
    /// The line's border from the R1 / R0 conditions, as R8's skew moves them (CRTC Compendium
    /// 19.2.3): off at C0 = skew, on skew characters after C0 = R1.
    line_border: bool,
    /// Characters since C0 = R1 (or C0 = R0 when R1 was not met) while its border waits.
    since_r1: Option<u8>,
    /// The line started: its border ends once C0 reaches the skew.
    border_end_due: bool,
    /// This character started the C0 = R1 border, that many characters after C0 = R1, over this
    /// border state.
    border_started: Option<(u8, bool)>,
    /// The C4 = R6 border's DISPEN of the last characters, for the skew.
    rows_shown: [bool; 3],
    /// This character's DISPEN.
    display: bool,
    /// DISPEN and the half border the previous character ended with.
    previous_display: (bool, bool),
    /// The HSYNC the previous character ended with.
    previous_hsync: bool,
    /// The HSYNC ended on its count in this character: C0 = R2 here starts no new one.
    hsync_ended: bool,
    /// This character is C0 = 2 of a last line: the end of the frame (or the adjust) it decided
    /// still follows an R4 written in it.
    #[serde(default)]
    last_line_at_2: bool,
}

impl Crtc0 {
    fn register(&self, register: Register) -> u8 {
        self.core.register(register)
    }

    /// `jit`: the write lands within the character, after its compares (R1, R2 and R3.JIT).
    fn write_register_at(&mut self, value: u8, jit: bool) {
        match self.core.store_register(value) {
            Some(1) if jit => {
                let row_end = self.row_end();
                self.core.r1_written(row_end);
                // C0 = R1 met in this character: its border starts here when not skewed.
                if self.core.horizontal_counter == self.register(Register::HorizontalDisplayed) {
                    self.since_r1 = Some(0);
                    self.border_due(self.skew());
                    self.display &= !self.line_border;
                }
            }
            // R3l = 0 gives no HSYNC (CRTC Compendium 14.6).
            Some(2) if jit && !self.hsync_ended => self.core.r2_written(false),
            Some(3) if jit => self.core.r3_written(false),
            // CRTC 0 decides at the end of C0 = 2 whether the line is the frame's last: an R4 written
            // in that character still counts, and C4 then counts on (CRTC Compendium 13.2.1).
            Some(4) if jit && self.last_line_at_2 && !self.last_line() => {
                self.frame_end_due = false;
                self.core.vertical_adjust = false;
            }
            // R4 or R9 written in C0 = 1 so that the last line is no longer one: the line opens
            // the adjust as its first additional line, with no R5 needed (CRTC Compendium 12.2).
            Some(4 | 9)
                if jit
                    && self.core.horizontal_counter == 1
                    && self.adjust_armed
                    && !self.core.vertical_adjust
                    && !self.last_line() =>
            {
                self.core.vertical_adjust = true;
                self.adjust_armed = false;
                self.adjust_stepped = true;
                self.core.adjust_lines = 1;
            }
            Some(7) => self.r7_written(),
            Some(8) if jit => self.r8_written(),
            _ => {}
        }
    }

    /// R8 written within a character: a skew lowered under the characters counted since C0 = R1
    /// cancels the border that started in it (CRTC Compendium 19.2.5.2); a raised one comes too
    /// late for it (19.2.5.4). The new skew's border end counts at once.
    fn r8_written(&mut self) {
        let skew = self.skew();
        if let Some((count, was)) = self.border_started
            && skew < count
        {
            self.line_border = was;
            self.border_started = None;
        }
        if self.border_end_due && self.core.horizontal_counter >= skew {
            self.line_border = false;
            self.border_end_due = false;
        }
        self.display = !self.line_border && self.rows_shown[skew as usize];
    }

    /// R7 written: with the value of C4, the VSYNC starts at once (C0 > 1) or is blocked for that
    /// equality (C0 < 2); a VSYNC under way goes on.
    fn r7_written(&mut self) {
        let core = &mut self.core;
        let equal = core.character_row_counter == core.register(Register::VerticalSyncPosition);
        if equal != core.vsync_equal {
            core.vsync_blocked = false;
            core.vsync_equal = equal;
        }
        if core.vsync || !equal || core.vsync_blocked {
            return;
        }
        core.vsync_blocked = true;
        if core.horizontal_counter > 1 {
            core.vsync = true;
            self.vsync_mid_line = true;
        }
    }

    /// R12 to R17 read back; the others read 0.
    fn read_register(&self) -> u8 {
        let register = self.core.selected_register;
        if (12..=17).contains(&register) { self.core.registers[register] } else { 0 }
    }

    fn last_line(&self) -> bool {
        self.core.character_row_counter == self.register(Register::VerticalTotal) && self.row_end()
    }

    /// R8 = 1 or 3: interlace sync (extra line, mid-line VSYNC); 3: interlace video mode.
    fn interlace(&self) -> bool {
        self.register(Register::InterlaceAndSkew) & 1 != 0
    }

    fn ivm(&self) -> bool {
        self.register(Register::InterlaceAndSkew) & 3 == 3
    }

    /// C9 as the display sees it: in interlace video mode doubled, bit 0 the parity (5 bits).
    pub(super) fn shown_scan_line(&self) -> u8 {
        if self.ivm_line {
            ((self.core.scan_line_counter << 1) | self.parity_c9 as u8) & 0x1f
        } else {
            self.core.scan_line_counter
        }
    }

    /// C9 = R9, the row's last line. The line R8 goes to 3 compares C9 with "R9 or ParityFrame";
    /// in interlace video mode the doubled C9 meets R9 plus the line parity it ends on; the line
    /// R8 goes back to 0, the doubled C9 meets R9 alone.
    fn row_end(&self) -> bool {
        let r9 = self.register(Register::MaximumRasterAddress);
        match (self.ivm_line, self.ivm()) {
            (false, false) => self.core.scan_line_counter == r9,
            (false, true) => self.core.scan_line_counter == r9 | self.parity_frame as u8,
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
            self.parity_c9 = (self.core.character_row_counter & 1 != 0) ^ self.parity_frame;
        }
    }

    /// A line starts (C0 back to 0): C4 and C9 take what the line before decided, the pointer
    /// reloads, and this line's states are armed.
    fn line_start(&mut self) {
        let r4 = self.register(Register::VerticalTotal);
        let r5 = self.register(Register::VerticalTotalAdjust);
        let row_was = self.core.character_row_counter;
        let row_end = self.row_end();
        // C0 reached 1 on the line that ends: with R0 = 0 every counter, C3h included, stands still.
        let counted = self.scan_line_managed;
        let mut frame_start = false;
        let was_extra = std::mem::take(&mut self.extra_line);

        self.c4_step_due = false;
        if was_extra {
            frame_start = true;
        } else if std::mem::take(&mut self.c9_goes_on) {
            self.core.scan_line_counter = (self.core.scan_line_counter + 1) & 0x1f;
        } else if self.scan_line_managed
            && std::mem::take(&mut self.scan_line_reset_due)
            && self.core.vertical_adjust
        {
            // R0 = 0 froze C9 on a last line: in the additional management C9 is managed with R5,
            // not R9. C9 + 1 = R5 ends the frame, otherwise C9 counts on (CRTC Compendium 13.2.4,
            // 13.2.6). Elsewhere C9 = R9 is still met when C0 counts again: C4 steps a second time
            // and C9 goes to 0, the frozen row is lost (below).
            let next = (self.core.scan_line_counter + 1) & 0x1f;
            if next == r5 {
                frame_start = true;
            } else {
                self.core.scan_line_counter = next;
                self.core.adjust_lines = self.core.adjust_lines.saturating_add(1);
            }
        } else if self.scan_line_managed {
            if self.core.vertical_adjust && self.frame_end_due {
                // C0 = 2 found no adjust line programmed (R5 = 0): the frame ends.
                frame_start = true;
            } else if self.core.vertical_adjust {
                if !self.adjust_stepped && row_was == r4 && row_end {
                    // The adjust's one C4 step, on its first line.
                    self.core.scan_line_counter = 0;
                    self.core.character_row_counter = (row_was + 1) & 0x7f;
                    self.adjust_stepped = true;
                    self.row_start();
                } else {
                    self.core.scan_line_counter = (self.core.scan_line_counter + 1) & 0x1f;
                }
                if self.core.adjust_lines > 0
                    && (self.core.scan_line_counter == r5
                        || (r5 == 0 && self.core.adjust_lines == 1 && !self.adjust_to_r5))
                {
                    frame_start = true;
                }
                self.core.adjust_lines = self.core.adjust_lines.saturating_add(1);
            } else if self.frame_end_due {
                frame_start = true;
            } else if row_end {
                self.core.scan_line_counter = 0;
                self.core.character_row_counter = (row_was + 1) & 0x7f;
                self.row_start();
            } else {
                self.core.scan_line_counter = (self.core.scan_line_counter + 1) & 0x1f;
            }
        } else if self.frame_end_due || row_end {
            // C0 never reached 1 (R0 = 0): C9 stays; at the second C0 = 0 C4 makes the step armed
            // at the first, and C9 waits to be counted again (CRTC Compendium 13.2.4, 13.2.6).
            if self.frame_end_due {
                frame_start = true;
            } else if self.counted_before && row_end {
                self.core.character_row_counter = (row_was + 1) & 0x7f;
                self.adjust_stepped = true;
                self.scan_line_reset_due = true;
            }
            // The additional management armed on a last line is only cancelled at C0 = 2: it stays
            // engaged, its one C4 step made (CRTC Compendium 13.2.1, 13.2.4).
            if std::mem::take(&mut self.adjust_armed) {
                self.core.vertical_adjust = true;
                self.core.adjust_lines = 0;
                // Engaged without C0 = 2: it can no longer be cancelled there, R5 alone ends it.
                self.adjust_to_r5 = true;
            }
        }
        self.frame_end_due = false;
        self.counted_before = counted;
        self.scan_line_managed = false;
        self.ivm_line = self.ivm();

        // Interlace adds a line to the frame that reached R6 on an even parity (ParityR6 odd).
        if frame_start && !was_extra && self.interlace() && self.parity_r6 {
            self.extra_line = true;
            frame_start = false;
            self.core.scan_line_counter = (self.core.scan_line_counter + 1) & 0x1f;
        }

        if frame_start {
            self.parity_frame = self.parity_r6;
            self.parity_c9 = self.parity_frame;
            self.core.character_row_counter = 0;
            self.core.scan_line_counter = 0;
            self.core.vertical_adjust = false;
            self.adjust_armed = false;
            self.adjust_stepped = false;
            self.core.adjust_lines = 0;
            self.adjust_to_r5 = false;
            self.scan_line_reset_due = false;
            self.core.vertical_border = false;
            self.core.display_start_address = self.core.start_address();
        }
        self.core.address = self.core.display_start_address;
        self.core.horizontal_display = true;
        self.core.r1_reached = false;

        // The C4 = R7 equality, and the VSYNC lines.
        let equal = self.core.character_row_counter == self.register(Register::VerticalSyncPosition);
        if equal != self.core.vsync_equal {
            self.core.vsync_equal = equal;
            if self.core.vsync {
                self.vsync_rearm = true;
            } else {
                self.core.vsync_blocked = false;
            }
        }
        if self.core.vsync {
            if std::mem::take(&mut self.vsync_mid_line) {
                self.core.vsync_lines = 0;
            } else if counted {
                self.core.vsync_lines = (self.core.vsync_lines + 1) & 0x0f;
                if self.core.vsync_lines == self.register(Register::HorizontalAndVerticalSyncWidths) >> 4 {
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
            && self.core.character_row_counter & 1 != 0
            && self.shown_scan_line() == 0;
        if !self.core.vsync && equal && !self.core.vsync_blocked && self.vsync_allowed && !held {
            self.core.vsync_blocked = true;
            if self.interlace() && !self.parity_frame {
                // The even frame's VSYNC starts in the middle of the line.
                self.mid_vsync_due = true;
            } else {
                self.core.vsync = true;
                self.core.vsync_lines = 0;
                self.vsync_half = false;
            }
        }
        self.vsync_allowed = false;

        // The last line: the frame ends, or the adjust starts (decided at C0 = 2).
        self.last_line_at_0 = !self.core.vertical_adjust && self.last_line();
        if self.last_line_at_0 {
            self.adjust_armed = true;
        }
    }

    fn end_vsync(&mut self) {
        self.core.vsync = false;
        self.vsync_end_due = false;
        self.core.vsync_blocked = !std::mem::take(&mut self.vsync_rearm);
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        let c0 = self.core.horizontal_counter;
        self.last_line_at_2 = false;
        if c0 == self.register(Register::HorizontalTotal) / 2 {
            if std::mem::take(&mut self.mid_vsync_due) {
                self.core.vsync = true;
                self.core.vsync_lines = 0;
                self.vsync_half = true;
            } else if self.vsync_end_due {
                self.end_vsync();
            }
        }
        match c0 {
            1 => {
                self.scan_line_managed = true;
                if !self.core.vertical_adjust {
                    let last = self.last_line();
                    // R4 or R9 written in C0 = 0 so that the line is no longer the last: the
                    // frame end is cancelled and the counters go on (CRTC Compendium 12.2).
                    self.adjust_armed = last;
                }
                self.c4_step_due = self.register(Register::HorizontalTotal) == 1 && self.row_end();
            }
            2 => {
                self.vsync_allowed = true;
                // The additional management ends where C0 = 2 finds R5 = 0; a later R5 write adds
                // no line (CRTC Compendium 13.2.1).
                if self.core.vertical_adjust
                    && self.core.adjust_lines > 0
                    && !self.adjust_to_r5
                    && self.register(Register::VerticalTotalAdjust) == 0
                {
                    self.frame_end_due = true;
                }
                if std::mem::take(&mut self.c4_step_due) {
                    // R0 grew after C0 met R0 = 1 on C9 = R9: C4 steps now; on the frame's last
                    // line the adjust goes on from C9, elsewhere C9 just counts on.
                    self.core.character_row_counter = (self.core.character_row_counter + 1) & 0x7f;
                    if self.core.vertical_adjust {
                        self.adjust_stepped = true;
                        self.adjust_to_r5 = true;
                    } else {
                        self.c9_goes_on = true;
                    }
                }
                self.last_line_at_2 = self.adjust_armed;
                if std::mem::take(&mut self.adjust_armed) {
                    if self.register(Register::VerticalTotalAdjust) > 0 {
                        self.core.vertical_adjust = true;
                        self.adjust_stepped = false;
                        self.core.adjust_lines = 0;
                    } else {
                        self.frame_end_due = true;
                    }
                }
            }
            _ => {}
        }
        // R0 < 2: the adjust armed at C0 = 0 or 1 is never cancelled.
        if c0 == self.register(Register::HorizontalTotal) && c0 < 2 && self.adjust_armed {
            self.adjust_armed = false;
            self.core.vertical_adjust = true;
            self.adjust_stepped = false;
            self.core.adjust_lines = 0;
        }

        // DISPEN: off from C0 = R1 (the pointer of the row's last line saved there), and from C4 =
        // R6 to the frame's end.
        let row_end = self.row_end();
        self.core.compare_r1(row_end);
        if self.core.character_row_counter == self.register(Register::VerticalDisplayed) {
            self.parity_r6 = !self.parity_frame;
            let first_line = self.core.character_row_counter == 0 && self.core.scan_line_counter == 0;
            // On the frame's first line C4 = R6 = 0 only alternates with the characters until the
            // R1 border comes (C0 = R1, or C0 = R0 when R1 was never met): then it stays until the
            // next frame (CRTC Compendium 18.3.2, 17.6.2).
            if !first_line || !self.core.horizontal_display || self.core.last_without_r1() {
                self.core.vertical_border = true;
            }
        }

        // HSYNC from C0 = R2, for R3l characters (none for 0).
        // Two HSYNCs are never contiguous: C0 = R2 on the character where C3l reaches R3l starts
        // none (CRTC Compendium 15.3.1, 15.3.3).
        if !self.hsync_ended {
            self.core.compare_r2(false);
        }

        let first_line_r6 = self.core.character_row_counter == 0
            && self.core.scan_line_counter == 0
            && self.register(Register::VerticalDisplayed) == 0;
        let shown = self.core.horizontal_display && !self.core.vertical_border;
        self.core.push_display(shown);

        // R8's skew delays the R1 / R0 border conditions, counted on C0, not DISPEN: the border
        // ends at C0 = skew (never, when R0 < skew) and starts skew characters after C0 = R1. With
        // no C0 = R1 on the line, C0 = R0 takes its place: unskewed it gives half a character of
        // border, skewed a whole one (CRTC Compendium 19.2.3, 19.2.4, 17.6.2). The skew is read on
        // each character, so a new R8 counts at once (19.2.5).
        let skew = self.skew();
        self.border_started = None;
        if let Some(count) = &mut self.since_r1 {
            *count = count.saturating_add(1);
        }
        if c0 == 0 {
            self.border_end_due = true;
        }
        // A skew lowered under C0 ends the border on the next character (19.2.5.2).
        if self.border_end_due && c0 >= skew {
            self.line_border = false;
            self.border_end_due = false;
        }
        let without_r1 = self.core.last_without_r1();
        // A border already counting its skew keeps its count (R0 = 0 meets C0 = R0 on every one).
        if self.since_r1.is_none()
            && (c0 == self.register(Register::HorizontalDisplayed) || (without_r1 && skew > 0))
        {
            self.since_r1 = Some(0);
        }
        self.border_due(skew);
        self.rows_shown = [!self.core.vertical_border, self.rows_shown[0], self.rows_shown[1]];
        self.display = !self.line_border && self.rows_shown[skew as usize];
        // Half a character of border: R6 = 0 on the first line, and the line's last character
        // when C0 never met R1.
        self.core.half_border =
            (shown && first_line_r6) || (self.display && skew == 0 && without_r1);
    }

    /// R8's skew in characters; BORDER ON (3) keeps the conditions of no skew (CRTC Compendium
    /// 19.2.1).
    fn skew(&self) -> u8 {
        match (self.register(Register::InterlaceAndSkew) >> 4) & 0x03 {
            3 => 0,
            skew => skew,
        }
    }

    /// The border C0 = R1 asked for starts once its skew has passed; a skew lowered below the
    /// characters already counted cancels it (CRTC Compendium 19.2.5.2).
    fn border_due(&mut self, skew: u8) {
        match self.since_r1 {
            Some(count) if count == skew => {
                self.border_started = Some((count, self.line_border));
                self.line_border = true;
                self.since_r1 = None;
            }
            Some(count) if count > skew => self.since_r1 = None,
            _ => {}
        }
    }
}

impl CrtController for Crtc0 {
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
        // An R1 or R8 write within a character changes its DISPEN at once (CRTC Compendium 17.5,
        // 19.2.1, 19.2.5.2): the Gate Array takes the state the character ended with.
        self.previous_display = (self.read_display_enabled(), self.core.half_border);
        self.previous_hsync = self.read_ga_hsync();
        let was = self.core.begin_step(master_clock);
        if self.core.next_character() {
            self.line_start();
        }
        land_early_write!(self);
        let hsync_was = self.core.hsync;
        self.core.count_hsync(false);
        self.hsync_ended = hsync_was && !self.core.hsync;
        self.at_character();
        let (display, address) = (self.read_display_enabled(), self.read_address());
        self.core.end_step(was, display, address);
    }

    fn read_address(&self) -> usize {
        self.core.address_with(self.shown_scan_line())
    }

    fn read_previous_display(&self) -> Option<(bool, bool)> {
        Some(self.previous_display)
    }

    fn read_previous_ga_hsync(&self) -> Option<bool> {
        Some(self.previous_hsync)
    }

    /// BORDER ON (R8 skew 3) turns DISPEN off at once (CRTC Compendium 19.2.1).
    fn read_display_enabled(&self) -> bool {
        self.display && (self.register(Register::InterlaceAndSkew) >> 4) & 0x03 != 3
    }

    /// The HSYNC goes to the Gate Array during the character before C0 = R2: its black zone
    /// starts at that character's 5th mode 2 pixel (CRTC Compendium 14.7.1, 15.1).
    fn black_lead(&self) -> usize {
        12
    }
}
