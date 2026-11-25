//! The cassette deck: a tape image (.cdt, the TZX format) played into the PPI's tape input while
//! the CPC runs the motor.

use serde::{Deserialize, Serialize};

/// A pulse: how long the signal holds, in half T-states of the 3.5 MHz clock TZX files count in
/// (7 per microsecond), in the low 30 bits; the top two bits say what happens at its start.
const LENGTH: u32 = (1 << 30) - 1;
/// The signal flips (an ordinary pulse).
const FLIP: u32 = 0;
/// The signal goes low (a pause), or stays low.
const LOW: u32 = 2 << 30;
/// The signal goes high, or stays high.
const HIGH: u32 = 3 << 30;
/// Half T-states per microsecond: one CPC NOP, the step the bus runs in.
const PER_MICROSECOND: u32 = 7;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TapeController {
    /// The tape in the deck, as its pulses. Not part of a snapshot.
    #[serde(skip)]
    pulses: Vec<u32>,
    #[serde(skip)]
    position: usize,
    /// What is left of the pulse now playing.
    #[serde(skip)]
    left: u32,
    #[serde(skip)]
    level: bool,
    #[serde(default)]
    motor: bool,
}

impl TapeController {
    pub fn switch_motor(&mut self, on: bool) {
        self.motor = on;
    }

    pub fn motor_on(&self) -> bool {
        self.motor
    }

    pub fn read_sample(&self) -> bool {
        self.level
    }

    pub fn write_sample(&mut self, _high_amplitude: bool) {
        // Recording to tape is not supported.
    }

    /// Puts a tape in the deck, at its start; the deck plays whenever the CPC runs the motor.
    pub fn insert(&mut self, pulses: Vec<u32>) {
        self.pulses = pulses;
        self.rewind();
    }

    pub fn eject(&mut self) {
        self.insert(Vec::new());
    }

    pub fn rewind(&mut self) {
        self.position = 0;
        self.left = 0;
        self.level = false;
    }

    /// How far the tape has played (0 to 1), or None with no tape in the deck.
    pub fn progress(&self) -> Option<f32> {
        (!self.pulses.is_empty()).then(|| self.position as f32 / self.pulses.len() as f32)
    }

    /// One microsecond (a NOP) of tape under the head.
    pub fn step(&mut self) {
        if !self.motor {
            return;
        }
        let mut time = PER_MICROSECOND;
        while time > 0 {
            if self.left == 0 {
                let Some(&pulse) = self.pulses.get(self.position) else {
                    return;
                };
                self.position += 1;
                self.level = match pulse & !LENGTH {
                    LOW => false,
                    HIGH => true,
                    _ => !self.level,
                };
                self.left = pulse & LENGTH;
                continue;
            }
            let run = time.min(self.left);
            self.left -= run;
            time -= run;
        }
    }
}

/// The pulses of a .cdt / .tzx tape image.
pub fn read_cdt(file: &[u8]) -> Result<Vec<u32>, String> {
    if file.len() < 10 || &file[..8] != b"ZXTape!\x1a" {
        return Err("not a CDT / TZX tape image".into());
    }
    let mut tape = Pulses::default();
    let mut at = 10;
    // Loops (blocks 0x24 / 0x25): where the loop's first block starts and the rounds left.
    let mut repeat: Option<(usize, u32)> = None;
    while at < file.len() {
        let id = file[at];
        let body = at + 1;
        let byte = |o: usize| -> Result<u32, String> {
            file.get(body + o)
                .map(|b| *b as u32)
                .ok_or_else(|| format!("block {id:#04X} is cut short"))
        };
        let word = |o: usize| -> Result<u32, String> { Ok(byte(o)? | byte(o + 1)? << 8) };
        let triple = |o: usize| -> Result<u32, String> { Ok(word(o)? | byte(o + 2)? << 16) };
        let long = |o: usize| -> Result<u32, String> { Ok(word(o)? | word(o + 2)? << 16) };
        let data = |o: usize, len: u32| -> Result<&[u8], String> {
            file.get(body + o..body + o + len as usize)
                .ok_or_else(|| format!("block {id:#04X} is cut short"))
        };
        let size = match id {
            // Standard speed data: the ROM loader's timings.
            0x10 => {
                let (pause, len) = (word(0)?, word(2)?);
                let bytes = data(4, len)?;
                let pilots = if bytes.first().is_some_and(|flag| *flag < 0x80) {
                    8063
                } else {
                    3223
                };
                tape.tone(2168, pilots);
                tape.pulse(667);
                tape.pulse(735);
                tape.bits(bytes, 8, 855, 1710);
                tape.pause(pause);
                4 + len
            }
            // Turbo speed data: the CPC's own loaders.
            0x11 => {
                let len = triple(15)?;
                tape.tone(word(0)?, word(10)?);
                tape.pulse(word(2)?);
                tape.pulse(word(4)?);
                tape.bits(data(18, len)?, byte(12)?, word(6)?, word(8)?);
                tape.pause(word(13)?);
                18 + len
            }
            0x12 => {
                tape.tone(word(0)?, word(2)?);
                4
            }
            0x13 => {
                let n = byte(0)?;
                for i in 0..n as usize {
                    tape.pulse(word(1 + 2 * i)?);
                }
                1 + 2 * n
            }
            0x14 => {
                let len = triple(7)?;
                tape.bits(data(10, len)?, byte(4)?, word(0)?, word(2)?);
                tape.pause(word(5)?);
                10 + len
            }
            // Direct recording: one sample per bit, a set bit high.
            0x15 => {
                let len = triple(5)?;
                tape.samples(data(8, len)?, byte(4)?, word(0)?);
                tape.pause(word(2)?);
                8 + len
            }
            // A pause; 0 stops the tape on a Spectrum, here the tape plays on.
            0x20 => {
                tape.pause(word(0)?);
                2
            }
            0x21 => 1 + byte(0)?,
            0x24 => {
                repeat = Some((body + 2, word(0)?));
                2
            }
            0x25 => {
                if let Some((start, rounds)) = repeat.take()
                    && rounds > 1
                {
                    repeat = Some((start, rounds - 1));
                    at = start;
                    continue;
                }
                0
            }
            0x22 | 0x27 => 0,
            0x23 => 2,
            0x26 => 2 + 2 * word(0)?,
            0x28 => 2 + word(0)?,
            0x2A => 4 + long(0)?,
            0x2B => {
                tape.level(byte(4)? != 0);
                4 + long(0)?
            }
            0x30 => 1 + byte(0)?,
            0x31 => 2 + byte(1)?,
            0x32 => 2 + word(0)?,
            0x33 => 1 + 3 * byte(0)?,
            0x35 => 20 + long(16)?,
            0x5A => 9,
            // CSW (0x18), generalized data (0x19) and any later block: their length follows the
            // id. Their signal is not played.
            _ => 4 + long(0)?,
        };
        at = body + size as usize;
    }
    Ok(tape.pulses)
}

#[derive(Default)]
struct Pulses {
    pulses: Vec<u32>,
}

impl Pulses {
    /// A pulse of `t` T-states.
    fn pulse(&mut self, t: u32) {
        self.pulses.push(FLIP | (t * 2).min(LENGTH));
    }

    fn tone(&mut self, t: u32, count: u32) {
        for _ in 0..count {
            self.pulse(t);
        }
    }

    /// Two pulses per bit, from the high bit; `last` bits of the last byte are used.
    fn bits(&mut self, bytes: &[u8], last: u32, zero: u32, one: u32) {
        for (i, byte) in bytes.iter().enumerate() {
            let used = if i + 1 == bytes.len() {
                last.clamp(1, 8)
            } else {
                8
            };
            for bit in 0..used {
                let t = if byte & (0x80 >> bit) != 0 { one } else { zero };
                self.pulse(t);
                self.pulse(t);
            }
        }
    }

    /// Samples of `t` T-states each, a set bit high: each run of one level becomes one pulse.
    fn samples(&mut self, bytes: &[u8], last: u32, t: u32) {
        let mut run: Option<(bool, u32)> = None;
        for (i, byte) in bytes.iter().enumerate() {
            let used = if i + 1 == bytes.len() {
                last.clamp(1, 8)
            } else {
                8
            };
            for bit in 0..used {
                let high = byte & (0x80 >> bit) != 0;
                run = match run {
                    Some((level, length)) if level == high => Some((level, length + t)),
                    Some((level, length)) => {
                        self.set(level, length);
                        Some((high, t))
                    }
                    None => Some((high, t)),
                };
            }
        }
        if let Some((level, length)) = run {
            self.set(level, length);
        }
    }

    fn set(&mut self, high: bool, t: u32) {
        self.pulses
            .push(if high { HIGH } else { LOW } | (t * 2).min(LENGTH));
    }

    fn level(&mut self, high: bool) {
        self.set(high, 0);
    }

    /// `ms` milliseconds of silence. As the TZX format has it, the signal first holds 1 ms at the
    /// level opposite to the last pulse's, so that pulse ends with an edge (a loader times its last
    /// bit up to that edge), then goes low.
    fn pause(&mut self, ms: u32) {
        if ms > 0 {
            self.pulse(3500);
            self.set(false, (ms - 1) * 3500);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cdt(blocks: &[u8]) -> Vec<u8> {
        let mut file = b"ZXTape!\x1a\x01\x14".to_vec();
        file.extend_from_slice(blocks);
        file
    }

    #[test]
    fn turbo_data_becomes_pilot_syncs_bits_and_a_pause() {
        // Pilot 1000 T x 3, syncs 300 / 400, bit 0 = 500 T, bit 1 = 1000 T, 2 bits of one byte,
        // then 1 ms.
        let block = [
            0x11,
            0xE8,
            0x03,
            0x2C,
            0x01,
            0x90,
            0x01,
            0xF4,
            0x01,
            0xE8,
            0x03,
            3,
            0,
            2,
            1,
            0,
            1,
            0,
            0,
            0b1000_0000,
        ];
        let pulses = read_cdt(&cdt(&block)).unwrap();
        let lengths: Vec<u32> = pulses.iter().map(|p| p & LENGTH).collect();
        // The pause: 1 ms at the opposite level (the last bit's closing edge), then low.
        assert_eq!(
            lengths,
            [2000, 2000, 2000, 600, 800, 2000, 2000, 1000, 1000, 7000, 0]
        );
        assert_eq!(pulses[9] & !LENGTH, FLIP);
        assert_eq!(pulses.last().unwrap() & !LENGTH, LOW);
    }

    #[test]
    fn the_deck_plays_only_with_the_motor_on_and_flips_on_each_pulse() {
        let mut deck = TapeController::default();
        // Pure tone: 2 pulses of 7 T-states (2 microseconds each).
        deck.insert(read_cdt(&cdt(&[0x12, 7, 0, 2, 0])).unwrap());
        deck.step();
        assert!(!deck.read_sample(), "the motor is off");
        deck.switch_motor(true);
        deck.step();
        assert!(deck.read_sample());
        deck.step();
        assert!(deck.read_sample());
        deck.step();
        assert!(!deck.read_sample());
        assert_eq!(deck.progress(), Some(1.0));
    }

    #[test]
    fn the_last_pulse_before_a_pause_ends_with_an_edge() {
        // Pure tone of one pulse (the level goes high), then a pause: the level comes down at the
        // pause's start, as a loader timing that pulse needs.
        let mut deck = TapeController::default();
        deck.insert(read_cdt(&cdt(&[0x12, 7, 0, 1, 0, 0x20, 2, 0])).unwrap());
        deck.switch_motor(true);
        deck.step();
        assert!(deck.read_sample(), "the pulse");
        for _ in 0..3 {
            deck.step();
        }
        assert!(!deck.read_sample(), "no edge after the last pulse");
        // Two pulses (the level ends low), then a pause: 1 ms high first, the edge that ends them.
        let mut deck = TapeController::default();
        deck.insert(read_cdt(&cdt(&[0x12, 7, 0, 2, 0, 0x20, 2, 0])).unwrap());
        deck.switch_motor(true);
        // Two pulses of 2 microseconds: 4 steps; the pause's edge comes with the 5th.
        for _ in 0..5 {
            deck.step();
        }
        assert!(
            deck.read_sample(),
            "the low pulse ends with no edge before the pause"
        );
    }

    #[test]
    fn a_file_that_is_no_tape_is_refused() {
        assert!(read_cdt(b"EXTENDED CPC DSK File").is_err());
    }
}
