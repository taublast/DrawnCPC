use serde::{Deserialize, Serialize};

use crate::VideoSink;
use crate::constants::{HARDWARE_COLORS, SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};

// virtual frame buffer, includes hsync and vsync
const VIRTUAL_BUFFER_WIDTH: usize = 64 * 16;
const VIRTUAL_BUFFER_HEIGHT: usize = 39 * 16;
const BORDER_WIDTH: usize = 4 * 16;
/// The rows from VSYNC's start to the first one a CTM 644 shows: its picture starts on the 34th
/// line (CRTC Compendium 23.3), each line two rows.
const BORDER_HEIGHT: usize = 33 * 2;
const FRAME_LENGTH: usize = VIRTUAL_BUFFER_WIDTH * VIRTUAL_BUFFER_HEIGHT;

// physical frame buffer
const ROW_LENGTH: usize = SCREEN_BUFFER_WIDTH * 4;
const VISIBLE_LENGTH: usize = ROW_LENGTH * SCREEN_BUFFER_HEIGHT;

const PIXELS_PER_WRITE: usize = 16;

/// Where a line is when HSYNC starts, as a monitor locks to it: the CPC's default HSYNC position
/// (CRTC R2 = 46) falls here, so a program that moves HSYNC (to center a narrower screen) moves its
/// picture as on the real monitor.
const HSYNC_X: usize = 46 * PIXELS_PER_WRITE;

/// The monitor locks to the middle of the Gate Array's C-HSYNC pulse, which starts 2 µs into the
/// CRTC's HSYNC: with the usual pulse (4 µs) that is 4 µs after HSYNC's start.
const C_HSYNC_MIDDLE_X: usize = HSYNC_X + 4 * PIXELS_PER_WRITE;

/// How the monitor's line oscillator follows C-HSYNC: the error a pulse can show at most (in
/// pixels, 16 a microsecond), the part of it one pulse corrects, and the error corrected at once.
/// Tuned on Shaker's module D (2 C-HSYNCs a line, R2 moving from line to line).
const SYNC_PULL_MAX: isize = 16;
const SYNC_PULL_DIVISOR: isize = 2;
const SYNC_PULL_SNAP: isize = 2;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    buffer: Vec<u8>,
    gun_position: usize,
    width_counter: usize,
    waiting_for_vsync: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            buffer: vec![0; VISIBLE_LENGTH],
            gun_position: 0,
            width_counter: 0,
            waiting_for_vsync: true,
        }
    }
}

impl Screen {
    #[inline]
    pub fn write(&mut self, colors: &[u8; PIXELS_PER_WRITE]) {
        if self.waiting_for_vsync {
            return;
        }

        let position = self.gun_position + BORDER_WIDTH;
        let x = position % VIRTUAL_BUFFER_WIDTH;
        // A line's tail wraps to the start of the next line's rows: the beam keeps drawing until
        // flyback, so both rows of the next line start with it.
        let y = position / VIRTUAL_BUFFER_WIDTH + usize::from(x < BORDER_WIDTH);

        // A line fills its row and the one under it (lines are drawn twice).
        let visible = BORDER_HEIGHT..BORDER_HEIGHT + SCREEN_BUFFER_HEIGHT;
        if x < SCREEN_BUFFER_WIDTH && y + 1 >= visible.start && y < visible.end {
            // A line locked half a character off writes its last pixels short of the row's end.
            let count = PIXELS_PER_WRITE.min(SCREEN_BUFFER_WIDTH - x);
            let mut pixels = [0u8; PIXELS_PER_WRITE * 4];
            for (pixel, color) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(colors) {
                *pixel = HARDWARE_COLORS[(color & 0x1f) as usize];
            }
            for row in y.max(visible.start)..(y + 2).min(visible.end) {
                let start = ((row - BORDER_HEIGHT) * SCREEN_BUFFER_WIDTH + x) * 4;
                self.buffer[start..start + count * 4].copy_from_slice(&pixels[..count * 4]);
            }
        }

        self.advance();
    }

    #[inline]
    fn advance(&mut self) {
        self.gun_position += PIXELS_PER_WRITE;
        self.width_counter += PIXELS_PER_WRITE;

        if self.width_counter >= VIRTUAL_BUFFER_WIDTH {
            self.gun_position += VIRTUAL_BUFFER_WIDTH;
            self.width_counter -= VIRTUAL_BUFFER_WIDTH;
        }

        if self.gun_position >= FRAME_LENGTH {
            // A line locked half a character off keeps its remainder in both counts.
            self.gun_position -= FRAME_LENGTH;
            self.waiting_for_vsync = true;
        }
    }

    /// The Gate Array's C-HSYNC pulse ended, `since_middle` pixels (16 a µs) after its middle
    /// (a 4 µs pulse: 32): the monitor locks the line to the pulse's middle, so a shorter pulse
    /// (CRTC R3 under 6) moves the picture right by half a character a step.
    ///
    /// The monitor's line oscillator does not jump to a pulse: each pulse pulls it by a part of
    /// the distance, at most `SYNC_PULL_MAX` pixels' worth, so the picture settles over a few lines
    /// when HSYNC moves, and between the two when a line has two pulses.
    pub fn c_hsync_end(&mut self, since_middle: usize) {
        let x = (C_HSYNC_MIDDLE_X + since_middle) as isize;
        if self.waiting_for_vsync {
            return;
        }
        let width = VIRTUAL_BUFFER_WIDTH as isize;
        let at = self.width_counter as isize;
        let error = (x - at + width / 2).rem_euclid(width) - width / 2;
        let pull = error.clamp(-SYNC_PULL_MAX, SYNC_PULL_MAX);
        let step = if pull.abs() <= SYNC_PULL_SNAP { pull } else { pull / SYNC_PULL_DIVISOR };
        if step == 0 {
            return;
        }
        // A pull past the line's start or end makes that line longer or shorter (a scan line
        // takes two rows of the buffer: crossing one skips the doubled row too).
        let new = at + step;
        let rows = if new < 0 { -width } else if new >= width { width } else { 0 };
        let gun = (self.gun_position as isize + step + rows).max(0);
        self.gun_position = gun as usize;
        self.width_counter = new.rem_euclid(width) as usize;
    }

    /// HSYNC starts: the line continues from where the monitor puts the start of HSYNC (the usual
    /// 4 µs C-HSYNC, for tests).
    #[cfg(test)]
    pub fn horizontal_sync(&mut self) {
        if self.waiting_for_vsync || self.width_counter == HSYNC_X {
            return;
        }
        self.gun_position = self.gun_position - self.width_counter + HSYNC_X;
        self.width_counter = HSYNC_X;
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
                    screen.c_hsync_end((hsync.min(6) - 2) * 8);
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

        for step in 0..(FRAME_LENGTH / PIXELS_PER_WRITE) {
            assert_eq!(
                screen.gun_position % 16,
                0,
                "gun position is unaligned at step {step}"
            );
            assert_eq!(
                screen.width_counter % 16,
                0,
                "width counter is unaligned at step {step}"
            );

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
        let lines = VIRTUAL_BUFFER_HEIGHT / 2;
        for line in 0..lines {
            // Each line in the color of its number since VSYNC (1 to 26 cycling, 0 never).
            let color = (line % 26 + 1) as u8;
            for _ in 0..VIRTUAL_BUFFER_WIDTH / PIXELS_PER_WRITE {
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
