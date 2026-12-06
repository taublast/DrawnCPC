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
}

impl Crtc1 {
    fn register(&self, register: Register) -> u8 {
        self.core.register(register)
    }

    /// `jit`: the write lands within the character, after its compares (R1, R2 and R3.JIT).
    fn write_register_at(&mut self, value: u8, jit: bool) {
        match self.core.store_register(value) {
            Some(1) if jit => {
                let row_end = self.core.row_end();
                self.core.r1_written(row_end);
            }
            // R3l = 0 gives no HSYNC (CRTC Compendium 14.6).
            Some(2) if jit => self.core.r2_written(false),
            Some(3) if jit => self.core.r3_written(),
            Some(7) => self.r7_written(),
            _ => {}
        }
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
        let core = &mut self.core;
        let row = core.character_row_counter;
        let row_end = core.row_end();
        let mut frame_start = false;
        if core.vertical_adjust {
            core.adjust_lines = core.adjust_lines.saturating_add(1);
            if core.adjust_lines >= r5 {
                frame_start = true;
            } else if row_end {
                core.scan_line_counter = 0;
                core.character_row_counter = (row + 1) & 0x7f;
            } else {
                core.scan_line_counter = (core.scan_line_counter + 1) & 0x1f;
            }
        } else if row == r4 && row_end {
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

        if frame_start {
            core.character_row_counter = 0;
            core.scan_line_counter = 0;
            core.vertical_adjust = false;
            core.adjust_lines = 0;
            core.vertical_border = false;
        }
        // The pointer reloads from R12 / R13 on every line of C4 = 0.
        if core.character_row_counter == 0 {
            core.display_start_address = core.start_address();
        }
        core.address = core.display_start_address;
        core.horizontal_display = true;
        core.r1_reached = false;

        // VSYNC: 16 lines (R3h unused), once per C4 = R7 equality.
        let equal = core.character_row_counter == core.register(Register::VerticalSyncPosition);
        if equal != core.vsync_equal {
            core.vsync_equal = equal;
            core.vsync_blocked = false;
        }
        if core.vsync {
            core.vsync_lines = (core.vsync_lines + 1) & 0x0f;
            if core.vsync_lines == 0 {
                core.vsync = false;
            }
        }
        if !core.vsync && equal && !core.vsync_blocked {
            core.vsync = true;
            core.vsync_lines = 0;
            core.vsync_blocked = true;
        }
    }

    /// The character the counters reach: the compares this position makes.
    fn at_character(&mut self) {
        let row_end = self.core.row_end();
        self.core.compare_r1(row_end);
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
        let was = self.core.begin_step(master_clock);
        if self.core.horizontal_counter == self.register(Register::HorizontalTotal) {
            self.status_border = self.core.vertical_border;
        }
        if self.core.next_character() {
            self.line_start();
        }
        land_early_write!(self);
        self.core.count_hsync(true);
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

    /// The HSYNC goes to the Gate Array during the character before C0 = R2: its black zone
    /// starts at that character's 6th mode 2 pixel (CRTC Compendium 14.7.1, 15.1).
    fn black_lead(&self) -> usize {
        11
    }
}
