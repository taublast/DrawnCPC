use serde::{Deserialize, Serialize};

use crate::VideoSink;
use crate::constants::{HARDWARE_COLORS, SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};

/// A scan line's time in pixels, 16 a microsecond: the monitor's line oscillator runs at 64 µs.
const LINE_LENGTH: usize = 64 * 16;
/// The lines the monitor scans before it waits for VSYNC (its vertical oscillator's longest frame).
const FRAME_LINES: usize = 312;
/// The lines from VSYNC's start to the first one a CTM 644 shows: its picture starts on the 34th
/// line (CRTC Compendium 23.3).
const TOP_LINES: usize = 33;

const ROW_LENGTH: usize = SCREEN_BUFFER_WIDTH * 4;
const VISIBLE_LENGTH: usize = ROW_LENGTH * SCREEN_BUFFER_HEIGHT;

const PIXELS_PER_WRITE: usize = 16;

/// Where the beam is in its line when HSYNC starts, counted from the screen's left edge: the CPC's
/// default HSYNC (CRTC R2 = 46, 64 characters a line) leaves a 4 µs border on the left of its 40
/// characters, so a program that moves HSYNC moves its picture as on the real monitor.
const HSYNC_PHASE: usize = (46 + 4) * PIXELS_PER_WRITE;

/// The monitor locks to the middle of the Gate Array's C-HSYNC pulse, which starts 2 µs into the
/// CRTC's HSYNC: with the usual pulse (4 µs) that is 4 µs after HSYNC's start.
const C_HSYNC_MIDDLE_PHASE: usize = HSYNC_PHASE + 4 * PIXELS_PER_WRITE;

/// How the monitor's line oscillator follows C-HSYNC: the error a pulse can show at most (in
/// pixels, 16 a microsecond), the part of it one pulse corrects, and the error corrected at once.
/// Tuned on Shaker's module D (2 C-HSYNCs a line, R2 moving from line to line).
const SYNC_PULL_MAX: isize = 16;
const SYNC_PULL_DIVISOR: isize = 2;
const SYNC_PULL_SNAP: isize = 2;
/// A pull that comes this early in the line (in pixels from the screen's left edge) still moves
/// the line it comes in; a later one waits for the flyback. Tuned on Shaker's D3 (two C-HSYNCs a
/// line, the second 7 to 11 µs into it) and AT (HSYNC moved into the middle of the picture).
const SYNC_EARLY_PULL: isize = 12 * PIXELS_PER_WRITE as isize;

/// The monitor as a beam: `line` is the scan line since the frame started (VSYNC), `phase` the
/// beam's place in it in pixels from the screen's left edge. Each line is drawn twice (two rows).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    buffer: Vec<u8>,
    #[serde(default)]
    line: usize,
    #[serde(default)]
    phase: usize,
    waiting_for_vsync: bool,
    /// A C-HSYNC pull that came while the beam was in the picture, waiting for the flyback.
    #[serde(default)]
    pending_pull: isize,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            buffer: vec![0; VISIBLE_LENGTH],
            line: 0,
            phase: 0,
            waiting_for_vsync: true,
            pending_pull: 0,
        }
    }
}

impl Screen {
    #[inline]
    pub fn write(&mut self, colors: &[u8; PIXELS_PER_WRITE]) {
        if self.pending_pull != 0 && self.in_flyback(self.phase as isize + self.pending_pull) {
            self.phase = (self.phase as isize + std::mem::take(&mut self.pending_pull)) as usize;
        }
        // A batch the line's end splits (the oscillator locked half a character off) goes on at
        // the start of the next line.
        let first = PIXELS_PER_WRITE.min(LINE_LENGTH - self.phase);
        self.draw(&colors[..first]);
        self.advance(first);
        if first < PIXELS_PER_WRITE {
            self.draw(&colors[first..]);
            self.advance(PIXELS_PER_WRITE - first);
        }
    }

    /// Draws `colors` where the beam is, on both rows of its line, as far as the screen shows.
    #[inline]
    fn draw(&mut self, colors: &[u8]) {
        if self.waiting_for_vsync {
            return;
        }
        let Some(line) = self.line.checked_sub(TOP_LINES) else { return };
        let x = self.phase;
        if x >= SCREEN_BUFFER_WIDTH || line * 2 >= SCREEN_BUFFER_HEIGHT {
            return;
        }
        let count = colors.len().min(SCREEN_BUFFER_WIDTH - x);
        let mut pixels = [0u8; PIXELS_PER_WRITE * 4];
        for (pixel, color) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&colors[..count]) {
            *pixel = HARDWARE_COLORS[(color & 0x1f) as usize];
        }
        for row in line * 2..line * 2 + 2 {
            let start = (row * SCREEN_BUFFER_WIDTH + x) * 4;
            self.buffer[start..start + count * 4].copy_from_slice(&pixels[..count * 4]);
        }
    }

    #[inline]
    fn advance(&mut self, pixels: usize) {
        self.phase += pixels;
        if self.phase >= LINE_LENGTH {
            self.phase -= LINE_LENGTH;
            // Waiting for VSYNC, the line oscillator runs on (and follows C-HSYNC) without drawing.
            if self.waiting_for_vsync {
                return;
            }
            self.line += 1;
            if self.line == FRAME_LINES {
                self.line = 0;
                self.waiting_for_vsync = true;
            }
        }
    }

    /// The Gate Array's C-HSYNC pulse ended, `since_middle` pixels (16 a µs) after its middle
    /// (a 4 µs pulse: 32): the monitor locks the line to the pulse's middle, so a shorter pulse
    /// (CRTC R3 under 6) moves the picture right by half a character a step.
    ///
    /// The monitor's line oscillator does not jump to a pulse: each pulse pulls it by a part of
    /// the distance, at most `SYNC_PULL_MAX` pixels' worth, so the picture settles over a few lines
    /// when HSYNC moves, and between the two when a line has two pulses.
    /// `since_middle` counts from the pulse's middle to where the beam is in the Gate Array's
    /// output, which runs 1.5 µs behind the CRTC.
    pub fn c_hsync_end(&mut self, since_middle: isize) {
        let width = LINE_LENGTH as isize;
        let target = C_HSYNC_MIDDLE_PHASE as isize + since_middle;
        let at = self.phase as isize + self.pending_pull;
        let error = (target - at + width / 2).rem_euclid(width) - width / 2;
        let pull = error.clamp(-SYNC_PULL_MAX, SYNC_PULL_MAX);
        let step = if pull.abs() <= SYNC_PULL_SNAP { pull } else { pull / SYNC_PULL_DIVISOR };
        // A pulse in the middle of the picture (HSYNC moved into the screen) leaves the beam's line
        // unbroken until the flyback. One in the flyback or early in the line moves the beam at
        // once, back into the previous line or on into the next one if it crosses the line's
        // start.
        if self.pending_pull != 0 || !self.outside_picture(at) || !self.outside_picture(at + step)
        {
            self.pending_pull += step;
        } else if step >= 0 {
            self.advance(step as usize);
        } else if at + step >= 0 {
            self.phase = (at + step) as usize;
        } else {
            if !self.waiting_for_vsync {
                self.line = self.line.saturating_sub(1);
            }
            self.phase = (at + step + width) as usize;
        }
    }

    /// The beam at `phase` is past the picture's right edge and before the line's end.
    fn in_flyback(&self, phase: isize) -> bool {
        (SCREEN_BUFFER_WIDTH as isize..LINE_LENGTH as isize).contains(&phase)
    }

    /// The beam at `phase` (which may run past the line's start or end) is early in the line
    /// (`SYNC_EARLY_PULL`) or past the picture.
    fn outside_picture(&self, phase: isize) -> bool {
        phase < SYNC_EARLY_PULL || phase >= SCREEN_BUFFER_WIDTH as isize
    }

    /// HSYNC starts: the line continues from where the monitor puts the start of HSYNC (the usual
    /// 4 µs C-HSYNC, for tests).
    #[cfg(test)]
    pub fn horizontal_sync(&mut self) {
        self.phase = HSYNC_PHASE;
    }

    pub fn trigger_vsync(&mut self, video: &mut impl VideoSink) {
        video.draw_frame(&self.buffer);
        self.waiting_for_vsync = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NullVideo;

    impl VideoSink for NullVideo {
        fn draw_frame(&mut self, _buffer: &[u8]) {}
    }

    /// Draws `lines` lines of 64 characters with HSYNC starting at character `r2`, the first
    /// character of each line white, and returns where the white pixels are in visible row 20.
    fn white_in_row_20(r2: usize) -> Vec<usize> {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);
        for _line in 0..60 {
            for char in 0..64 {
                if char == r2 {
                    screen.horizontal_sync();
                }
                screen.write(&[if char == 0 { 11 } else { 20 }; 16]);
            }
        }
        let row = &screen.buffer[20 * ROW_LENGTH..21 * ROW_LENGTH];
        let white = HARDWARE_COLORS[11];
        (0..SCREEN_BUFFER_WIDTH)
            .filter(|x| row[x * 4..x * 4 + 4] == white)
            .collect()
    }

    /// A picture wider than the screen (HSYNC late, as in overscan demos): the start of each
    /// visible line is the tail of the previous counter period, and both rows of the line show it.
    #[test]
    fn both_rows_of_a_line_start_with_its_tail() {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);
        for line in 0..60u8 {
            for char in 0..64 {
                if char == 54 {
                    screen.horizontal_sync();
                }
                screen.write(&[if line % 2 == 0 { 11 } else { 20 }; 16]);
            }
        }
        for row in (20..40).step_by(2) {
            let first = &screen.buffer[row * ROW_LENGTH..row * ROW_LENGTH + 4];
            let second = &screen.buffer[(row + 1) * ROW_LENGTH..(row + 1) * ROW_LENGTH + 4];
            assert_eq!(first, second, "row {row}");
        }
    }

    #[test]
    fn the_picture_follows_hsync_as_on_a_monitor() {
        let default = white_in_row_20(46);
        assert_eq!(default.len(), 16);
        // HSYNC 6 characters earlier: the picture moves 6 characters (96 pixels) right.
        let early = white_in_row_20(40);
        assert_eq!(early[0], default[0] + 96);
    }

    /// Like `white_in_row_20`, the monitor locked at the end of a C-HSYNC of `hsync` µs of HSYNC
    /// starting at character 46.
    fn white_in_row_20_locked(hsync: usize) -> Vec<usize> {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);
        for _line in 0..60 {
            for char in 0..64 {
                if char == 46 + hsync.min(6) {
                    screen.c_hsync_end(((hsync.min(6) - 2) * 8) as isize);
                }
                screen.write(&[if char == 0 { 11 } else { 20 }; 16]);
            }
        }
        let row = &screen.buffer[20 * ROW_LENGTH..21 * ROW_LENGTH];
        let white = HARDWARE_COLORS[11];
        (0..SCREEN_BUFFER_WIDTH)
            .filter(|x| row[x * 4..x * 4 + 4] == white)
            .collect()
    }

    #[test]
    fn a_shorter_c_hsync_moves_the_picture_half_a_character_right() {
        let usual = white_in_row_20_locked(14);
        assert_eq!(usual, white_in_row_20(46), "a 4 µs C-HSYNC puts the picture where HSYNC did");
        let five = white_in_row_20_locked(5);
        assert_eq!(five[0], usual[0] + 8);
        let four = white_in_row_20_locked(4);
        assert_eq!(four[0], usual[0] + 16);
    }

    #[test]
    fn the_gun_stays_aligned_to_the_gate_arrays_16_pixel_batches() {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);

        for step in 0..(FRAME_LINES * LINE_LENGTH / PIXELS_PER_WRITE) {
            assert_eq!(screen.phase % 16, 0, "the beam is unaligned at step {step}");

            screen.write(&[0; 16]);
            if screen.waiting_for_vsync {
                screen.trigger_vsync(&mut NullVideo);
            }
        }
    }

    /// The picture is the 272 lines from the 34th after VSYNC's start (CRTC Compendium 23.3),
    /// every pixel of them written: the lines just before VSYNC stay off screen.
    #[test]
    fn the_picture_is_the_272_lines_a_ctm_644_shows() {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);
        let lines = FRAME_LINES;
        for line in 0..lines {
            // Each line in the color of its number since VSYNC (1 to 26 cycling, 0 never).
            let color = (line % 26 + 1) as u8;
            for _ in 0..LINE_LENGTH / PIXELS_PER_WRITE {
                screen.write(&[color; 16]);
            }
        }
        assert_eq!(SCREEN_BUFFER_HEIGHT / 2, 272);
        let row = |r: usize| &screen.buffer[r * ROW_LENGTH..(r + 1) * ROW_LENGTH];
        let x = 100 * 4;
        assert_eq!(row(0)[x..x + 4], HARDWARE_COLORS[33 % 26 + 1], "the first line shown is the 34th");
        assert_eq!(row(SCREEN_BUFFER_HEIGHT - 1)[x..x + 4], HARDWARE_COLORS[(33 + 271) % 26 + 1]);
        assert!(screen.buffer.chunks_exact(4).all(|p| p != [0, 0, 0, 0]), "a pixel is never written");
    }
}
