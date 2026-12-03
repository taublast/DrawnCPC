use serde::{Deserialize, Serialize};

use crate::system::bus::crtc::CrtController;
use crate::system::bus::keyboard::Keyboard;
use crate::system::bus::psg::SoundGenerator;
use crate::system::bus::tape::TapeController;

#[derive(PartialEq, Serialize, Deserialize)]
enum Direction {
    Input,
    Output,
}

#[derive(Serialize, Deserialize)]
enum Mode {
    Basic,
    Strobed,
    Bidirectional,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralInterface {
    // Peripheral input/output
    direction_a: Direction,
    direction_b: Direction,
    direction_c_lower: Direction,
    direction_c_upper: Direction,
    mode_a_and_c_upper: Mode,
    mode_b_and_c_lower: Mode,
    /// Port C's output latch: the control port's bit set/reset mode changes one bit of it.
    #[serde(default)]
    port_c: u8,
}

impl Default for PeripheralInterface {
    fn default() -> Self {
        Self {
            direction_a: Direction::Input,
            direction_b: Direction::Input,
            direction_c_lower: Direction::Input,
            direction_c_upper: Direction::Input,
            mode_a_and_c_upper: Mode::Basic,
            mode_b_and_c_lower: Mode::Basic,
            port_c: 0,
        }
    }
}

impl PeripheralInterface {
    pub fn read_byte(
        &self,
        crtc: &impl CrtController,
        psg: &SoundGenerator,
        tape: &TapeController,
        port: u16,
    ) -> u8 {
        let function = (port >> 8) & 0x03;

        match function {
            0 => {
                if self.direction_a == Direction::Input {
                    psg.read_byte()
                } else {
                    0
                }
            }
            1 => {
                if self.direction_b == Direction::Input {
                    let mut value = 0x07 << 1 | 0x01 << 4; // distributor ID: Amstrad, 50 Hz monitor

                    if crtc.read_vertical_sync() {
                        value |= 0x01;
                    }

                    if tape.read_sample() {
                        value |= 0x01 << 7;
                    }

                    value
                } else {
                    0
                }
            }
            2 => 0,
            3 => 0,
            _ => unreachable!(),
        }
    }

    pub fn write_byte(
        &mut self,
        keyboard: &mut Keyboard,
        psg: &mut SoundGenerator,
        tape: &mut TapeController,
        port: u16,
        value: u8,
    ) {
        let function = (port >> 8) & 0x03;

        match function {
            0 => {
                if self.direction_a == Direction::Output {
                    psg.write_byte(value);
                    // The PSG's latches follow its bus while port C holds it in "latch address"
                    // or "write": a value put on port A after the mode was set still counts.
                    let function = (self.port_c >> 6) & 0x03;
                    if self.direction_c_upper == Direction::Output && function >= 2 {
                        psg.perform_function(keyboard, function);
                    }
                }
            }
            1 => (),
            2 => self.write_port_c(keyboard, psg, tape, value),
            3 => {
                if value & 0x80 == 0 {
                    // Bit set/reset: bits 1-3 pick a bit of port C, bit 0 sets or clears it.
                    // Programs drive the PSG's control lines (bits 6 and 7) this way.
                    let bit = 1 << ((value >> 1) & 0x07);
                    let port_c = if value & 0x01 != 0 {
                        self.port_c | bit
                    } else {
                        self.port_c & !bit
                    };
                    self.write_port_c(keyboard, psg, tape, port_c);
                } else {
                    if value & 0x01 != 0 {
                        self.direction_c_lower = Direction::Input;
                    } else {
                        self.direction_c_lower = Direction::Output;
                    }

                    if value & 0x02 != 0 {
                        self.direction_b = Direction::Input;
                    } else {
                        self.direction_b = Direction::Output;
                    }

                    if value & 0x04 != 0 {
                        self.mode_b_and_c_lower = Mode::Strobed;
                    } else {
                        self.mode_b_and_c_lower = Mode::Basic;
                    }

                    if value & 0x08 != 0 {
                        self.direction_c_upper = Direction::Input;
                    } else {
                        self.direction_c_upper = Direction::Output;
                    }

                    if value & 0x10 != 0 {
                        self.direction_a = Direction::Input;
                    } else {
                        self.direction_a = Direction::Output;
                    }

                    self.mode_a_and_c_upper = match (value & 0x60) >> 5 {
                        0 => Mode::Basic,
                        1 => Mode::Strobed,
                        _ => Mode::Bidirectional,
                    };

                    // A mode change clears the output latches.
                    self.write_port_c(keyboard, psg, tape, 0);
                }
            }
            _ => unreachable!(),
        }
    }

    /// Port C's latch changed: its lower half selects the keyboard line, its upper half drives
    /// the PSG's bus control lines, the tape write signal and the tape motor.
    fn write_port_c(
        &mut self,
        keyboard: &mut Keyboard,
        psg: &mut SoundGenerator,
        tape: &mut TapeController,
        value: u8,
    ) {
        self.port_c = value;

        if self.direction_c_lower == Direction::Output {
            keyboard.set_active_line(value as usize & 0x0f);
        }

        if self.direction_c_upper == Direction::Output {
            psg.perform_function(keyboard, (value >> 6) & 0x03);
            tape.write_sample((value >> 5) & 0x01 != 0);
            tape.switch_motor(value & 0x10 != 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_set_reset_drives_the_psg_control_lines() {
        let mut ppi = PeripheralInterface::default();
        let (mut keyboard, mut psg, mut tape) = (
            Keyboard::default(),
            SoundGenerator::default(),
            TapeController::default(),
        );
        let mut write = |ppi: &mut PeripheralInterface, port: u16, value: u8| {
            ppi.write_byte(&mut keyboard, &mut psg, &mut tape, port, value)
        };
        // Port A, port C (both halves) out, port B in.
        write(&mut ppi, 0xf700, 0x82);
        // Select PSG register 7: its number on port A, then bits 7 and 6 of port C set (latch
        // address), then both cleared (inactive), one bit at a time.
        write(&mut ppi, 0xf400, 0x07);
        write(&mut ppi, 0xf700, 0x0f);
        write(&mut ppi, 0xf700, 0x0d);
        write(&mut ppi, 0xf700, 0x0c);
        write(&mut ppi, 0xf700, 0x0e);
        // Write 0x3e into it: the value on port A, then bit 7 alone set (write), then cleared.
        write(&mut ppi, 0xf400, 0x3e);
        write(&mut ppi, 0xf700, 0x0f);
        write(&mut ppi, 0xf700, 0x0e);
        assert_eq!(psg.register(7), 0x3e);
    }

    #[test]
    fn a_register_number_put_on_port_a_after_latch_address_is_set_selects_it() {
        let mut ppi = PeripheralInterface::default();
        let (mut keyboard, mut psg, mut tape) = (
            Keyboard::default(),
            SoundGenerator::default(),
            TapeController::default(),
        );
        let mut write = |ppi: &mut PeripheralInterface, port: u16, value: u8| {
            ppi.write_byte(&mut keyboard, &mut psg, &mut tape, port, value)
        };
        write(&mut ppi, 0xf700, 0x82);
        // A music player's order: latch address first, then the register's number on port A,
        // inactive, the value on port A, write, and straight to latch address for the next one.
        for (register, value) in [(3u8, 0x0fu8), (9, 0x0e), (0, 0x55)] {
            write(&mut ppi, 0xf600, 0xc0);
            write(&mut ppi, 0xf400, register);
            write(&mut ppi, 0xf600, 0x00);
            write(&mut ppi, 0xf400, value);
            write(&mut ppi, 0xf600, 0x80);
        }
        write(&mut ppi, 0xf600, 0xc0);
        write(&mut ppi, 0xf600, 0x00);
        assert_eq!((psg.register(3), psg.register(9), psg.register(0)), (0x0f, 0x0e, 0x55));
    }
}
