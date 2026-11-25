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

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitachiHd6845s {
    registers: [u8; 18],
    selected_register: usize,
    horizontal_counter: u8,
    horizontal_sync_width_counter: u8,
    character_row_counter: u8,
    scan_line_counter: u8,
    display_start_address: u16,
    master_clock: MasterClockTick,
    previous_hsync: bool,
    previous_vsync: bool,
    previous_display_enabled: bool,
    previous_address: usize,
    /// In the frame's vertical total adjust: R5 extra scan lines after its last row.
    #[serde(default)]
    vertical_adjust: bool,
    /// Decided at the start of a row's last scan line (its characters 1 and 2): the row is the
    /// frame's last (C4 = R4). An R4 written later in that line counts for the next frame only.
    #[serde(default)]
    frame_end_due: bool,
    /// R5 as read with that decision: 0 ends the frame at once, else its adjust lines follow.
    #[serde(default)]
    adjust_due: u8,
}

impl HitachiHd6845s {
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
        // TODO: restrict to writable registers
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
    }

    fn read_register(&self) -> u8 {
        // TODO: restrict to readable registers
        // TODO: handle type 4 reads (see https://www.cpcwiki.eu/index.php/Extra_CPC_Plus_Hardware_Information#CRTC)
        self.registers[self.selected_register]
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

    fn step(&mut self, master_clock: MasterClockTick) {
        self.master_clock = master_clock;

        let horizontal_counter_was = self.horizontal_counter;
        let scan_line_was = self.scan_line_counter;
        let character_row_was = self.character_row_counter;

        // As the 6845 counts: a counter is compared with its register when it ends a unit (a
        // character, a scan line, a row), not at every step, so a register changed mid-frame takes
        // effect at the next end, as split-screen ("rupture") code relies on.
        let mut frame_start = false;
        if self.horizontal_counter == self.registers[Register::HorizontalTotal as usize] {
            self.horizontal_counter = 0;
            let adjust = self.registers[Register::VerticalTotalAdjust as usize] & 0x1F;
            if self.vertical_adjust {
                // R5 lines after the last row, then the next frame.
                if self.scan_line_counter + 1 >= adjust {
                    self.vertical_adjust = false;
                    self.scan_line_counter = 0;
                    self.character_row_counter = 0;
                    frame_start = true;
                } else {
                    self.scan_line_counter += 1;
                }
            } else if self.scan_line_counter == self.registers[Register::MaximumRasterAddress as usize] {
                self.scan_line_counter = 0;
                if std::mem::replace(&mut self.frame_end_due, false) {
                    if self.adjust_due == 0 {
                        self.character_row_counter = 0;
                        frame_start = true;
                    } else {
                        self.vertical_adjust = true;
                        self.character_row_counter = (self.character_row_counter + 1) & 0x7F;
                    }
                } else {
                    self.character_row_counter = (self.character_row_counter + 1) & 0x7F;
                }
            } else {
                self.scan_line_counter = (self.scan_line_counter + 1) & 0x1F;
            }
        } else {
            self.horizontal_counter = self.horizontal_counter.wrapping_add(1);
            // Whether this line ends the frame is settled early in the line: C9 = R9 and C4 = R4
            // at its first character, C4 = R4 and R5 again at its second.
            if !self.vertical_adjust {
                let at_total = self.character_row_counter == self.registers[Register::VerticalTotal as usize];
                match self.horizontal_counter {
                    1 => {
                        self.frame_end_due = at_total
                            && self.scan_line_counter == self.registers[Register::MaximumRasterAddress as usize];
                    }
                    2 => {
                        self.frame_end_due &= at_total;
                        self.adjust_due = self.registers[Register::VerticalTotalAdjust as usize] & 0x1F;
                    }
                    _ => {}
                }
            }
        }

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

        // The screen's start address is read once a frame, as it starts.
        if frame_start {
            self.display_start_address =
                ((self.registers[Register::DisplayStartAddressHigh as usize] as u16) << 8)
                    + self.registers[Register::DisplayStartAddressLow as usize] as u16;
        }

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

    fn read_address(&self) -> usize {
        let refresh_memory_address = self.display_start_address
            + self.registers[Register::HorizontalDisplayed as usize] as u16
                * self.character_row_counter as u16
            + self.horizontal_counter as u16;

        let bits_14_and_15 = (refresh_memory_address & (0b11 << 12)) << 2;
        let bits_11_to_13 = ((self.scan_line_counter & 0b111) as u16) << 11;
        let bits_0_to_10 = (refresh_memory_address & 0b11_1111_1111) << 1;

        (bits_14_and_15 | bits_11_to_13 | bits_0_to_10) as usize
    }

    fn read_display_enabled(&self) -> bool {
        self.horizontal_counter < self.registers[Register::HorizontalDisplayed as usize]
            && self.character_row_counter < self.registers[Register::VerticalDisplayed as usize]
    }

    fn read_horizontal_sync(&self) -> bool {
        // TODO: what happens before registers are initialized?
        let sync_start = self.registers[Register::HorizontalSyncPosition as usize];
        let sync_end = self.registers[Register::HorizontalSyncPosition as usize]
            + (self.registers[Register::HorizontalAndVerticalSyncWidths as usize] & 0b1111);
        self.horizontal_counter >= sync_start && self.horizontal_counter < sync_end
        // this results in NO sync if the horizontal sync width is 0
    }

    fn read_vertical_sync(&self) -> bool {
        // TODO: what happens before registers are initialized?
        let sync_start = self.registers[Register::VerticalSyncPosition as usize] as i32;
        let character_rows_since_start = self.character_row_counter as i32 - sync_start;
        let scan_lines_since_start =
            (self.registers[Register::MaximumRasterAddress as usize] as i32 + 1)
                * character_rows_since_start
                + self.scan_line_counter as i32;
        (0..16).contains(&scan_lines_since_start)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crtc(r4: u8, r5: u8) -> HitachiHd6845s {
        let mut crtc = HitachiHd6845s::default();
        for (register, value) in [(0, 63), (1, 40), (2, 46), (3, 0x8e), (4, r4), (5, r5), (6, 25), (7, 127), (9, 7)] {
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
            if crtc.horizontal_counter == 0 && crtc.scan_line_counter == 0 && crtc.character_row_counter == 0 {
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
            if !written && c.character_row_counter == 7 && c.scan_line_counter == 7 && c.horizontal_counter == 30 {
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
            if c.character_row_counter == 3 && c.scan_line_counter == 6 && c.horizontal_counter == 50 {
                set(c, 4, 3);
            }
        });
        assert_eq!(lines, 4 * 8);
    }
}
