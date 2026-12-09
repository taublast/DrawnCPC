use serde::{Deserialize, Serialize};

use crate::VideoSink;
use crate::constants::{HARDWARE_COLORS, SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};

/// A scan line's time in pixels, 16 a microsecond: the monitor's line oscillator runs at 64 µs.
const LINE_LENGTH: usize = 64 * 16;
/// The lines the monitor scans before it waits for VSYNC (its vertical oscillator's longest frame).
const FRAME_LINES: usize = 312;
/// The lines from VSYNC's start to the first one shown: a CTM 644's picture starts around the
/// 34th line (CRTC Compendium 23.3), its exact place a setting of the monitor.
const TOP_LINES: usize = 32;
/// How long the vertical oscillator waits for VSYNC after `FRAME_LINES` before it starts a frame
/// by itself, in sixteenths of a line (its free-running frame: 337 lines, 46.4 Hz). A VSYNC it
/// does not take rolls the picture (CRTC Compendium 16.7). Measured on Shaker: DT_J2 (C-VSYNCs
/// too short to anchor, the picture scrolls), B4_B to B4_G (picture steady again within 24 frames
/// after VSYNC moved by 112 then 240 lines) and B4_H (VSYNC 172 lines early, not caught: the
/// picture shows the frame before, still rolling).
const SYNC_HOLD: usize = 400;
/// How many lines before `FRAME_LINES` a VSYNC is still caught (it starts the frame there): DT_B2
/// moves VSYNC 8 lines earlier for a frame and the picture stays; B4_H's 172 lines earlier rolls it.
const SYNC_CATCH: usize = 32;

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

/// How the monitor's line oscillator follows C-HSYNC (pixels, 16 a microsecond), as a split-gate
/// phase detector: a pulse of `w` pixels pulls by its error up to `w / 2`; farther away it pulls
/// less, down to `(20 w - 176) / 48` (23 for a 4 µs pulse) when late and `(11 w - 80) / 48` (13)
/// when early, from `SYNC_FAR` on (early pulses 12 µs or more away pull as much as late ones and
/// half the difference more, from `SYNC_EARLY_FAR` over 4 µs), and nothing within a microsecond of
/// half a line away, fading over `SYNC_PULL_FADE`. The pulls of a line add up; the oscillator takes
/// `1 / SYNC_PULL_DIVISOR` of the mean of the last two lines' pulls, in the flyback. Measured on
/// Shaker:
/// - D3 (two C-HSYNCs a line, the second 7 to 31 µs from the first, R3 3 to 6): the picture moves
///   23 pixels left for a second pulse after the first and 13 right for one before it with R3 = 6,
///   3 and 2 with R3 = 3, nothing with the pulse half a line away.
/// - D4 (8 pulses a line, 8 µs apart): the pulls on both sides cancel, the picture stays.
/// - D7 (R2 switching between 46 and 48 or 50 every line): no zigzag, the picture follows the
///   mean position within two lines.
const SYNC_PULL_DIVISOR: isize = 2;
/// From here on (12 µs) an early pulse pulls more, up to its full value 4 µs farther.
const SYNC_EARLY_FAR: isize = 12 * 16;
const SYNC_FAR: isize = 86;
const SYNC_PULL_FADE: isize = 96;
const SYNC_PULL_NONE: isize = LINE_LENGTH as isize / 2 - PIXELS_PER_WRITE as isize;
/// Where in the flyback (pixels from the screen's left edge) the line oscillator takes the pulls of
/// the pulses since it last got there: its phase changes slowly, so every pulse of a line meets the
/// same phase, whatever their order.
const SYNC_TAKE: usize = SCREEN_BUFFER_WIDTH + 2 * PIXELS_PER_WRITE;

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
    /// Waited for VSYNC since `FRAME_LINES`, in sixteenths of a line (what is left after the
    /// oscillator started a frame by itself goes on to the next wait).
    #[serde(default)]
    held: usize,
    /// The oscillator started a frame by itself: the picture goes out.
    #[serde(default)]
    frame_due: bool,
    /// A VSYNC the oscillator would take started that many lines ago: the frame starts there
    /// once its C-VSYNC proves long enough.
    #[serde(default)]
    vsync_mark: Option<usize>,
    /// That VSYNC started after its line's HSYNC: the beam's line ends at the flyback, so VSYNC
    /// belongs to the next one.
    #[serde(default)]
    mark_late: bool,
    /// The lines of the frame that VSYNC ends.
    #[serde(default)]
    marked_lines: usize,
    /// How many rows down the picture sits. The CTM 644's vertical ramp has a fixed slope and
    /// drives the coil through capacitors (C424, C426), so its current averages to zero: a frame
    /// shorter than `FRAME_LINES` sits lower by half the missing lines, a longer one higher by half
    /// the extra lines (one row each, two rows a line).
    #[serde(default)]
    center: isize,
    /// The pulls of the C-HSYNC pulses since the beam last passed `SYNC_TAKE`, in sixteenths of a
    /// pixel (what is left under a pixel stays for the next line).
    #[serde(default)]
    pending_pull: isize,
    /// The previous line's pulls (sixteenths of a pixel): the oscillator takes the mean of two
    /// lines, so pulses that alternate from line to line leave it still.
    #[serde(default)]
    previous_pull: isize,
    /// What is left under a pixel of the moves taken so far (sixteenths of a pixel).
    #[serde(default)]
    pull_rest: isize,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            buffer: vec![0; VISIBLE_LENGTH],
            line: 0,
            phase: 0,
            waiting_for_vsync: true,
            held: 0,
            frame_due: false,
            vsync_mark: None,
            mark_late: false,
            marked_lines: FRAME_LINES,
            center: 0,
            pending_pull: 0,
            previous_pull: 0,
            pull_rest: 0,
        }
    }
}

impl Screen {
    #[inline]
    pub fn write(&mut self, colors: &[u8; PIXELS_PER_WRITE]) {
        if self.phase >= SYNC_TAKE && self.phase < SYNC_TAKE + PIXELS_PER_WRITE {
            let line_pull = std::mem::take(&mut self.pending_pull);
            let taken = (line_pull + std::mem::replace(&mut self.previous_pull, line_pull)) / 2
                / SYNC_PULL_DIVISOR
                + self.pull_rest;
            let pull = taken / 16;
            self.pull_rest = taken - pull * 16;
            if pull >= 0 {
                self.advance(pull as usize);
            } else {
                self.phase = (self.phase as isize + pull) as usize;
            }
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
        let top = (self.line as isize - TOP_LINES as isize) * 2 + self.center as isize;
        let x = self.phase;
        if x >= SCREEN_BUFFER_WIDTH || top < -1 || top >= SCREEN_BUFFER_HEIGHT as isize {
            return;
        }
        // A line half out of the picture (an odd `center`) shows the row that is in.
        let rows = top.max(0) as usize..((top + 2) as usize).min(SCREEN_BUFFER_HEIGHT);
        let count = colors.len().min(SCREEN_BUFFER_WIDTH - x);
        let mut pixels = [0u8; PIXELS_PER_WRITE * 4];
        for (pixel, color) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&colors[..count]) {
            *pixel = HARDWARE_COLORS[(color & 0x1f) as usize];
        }
        for row in rows {
            let start = (row * SCREEN_BUFFER_WIDTH + x) * 4;
            // A whole batch is a fixed-size copy (no memcpy call).
            if let Ok(whole) = <&mut [u8; PIXELS_PER_WRITE * 4]>::try_from(&mut self.buffer[start..][..count * 4]) {
                *whole = pixels;
            } else {
                self.buffer[start..start + count * 4].copy_from_slice(&pixels[..count * 4]);
            }
        }
    }

    #[inline]
    fn advance(&mut self, pixels: usize) {
        self.phase += pixels;
        if self.phase >= LINE_LENGTH {
            self.phase -= LINE_LENGTH;
            // Waiting for VSYNC, the line oscillator runs on (and follows C-HSYNC) without drawing.
            if let Some(lines) = &mut self.vsync_mark {
                *lines += 1;
            }
            if self.waiting_for_vsync {
                if self.vsync_mark.is_some() {
                    return;
                }
                self.held += 16;
                if self.held >= SYNC_HOLD {
                    self.waiting_for_vsync = false;
                    self.held -= SYNC_HOLD;
                    self.frame_due = true;
                    self.center = -((SYNC_HOLD / 16) as isize);
                }
                return;
            }
            self.line += 1;
            if self.line == FRAME_LINES {
                self.line = 0;
                self.waiting_for_vsync = true;
            }
        }
    }

    /// The Gate Array's C-HSYNC pulse of `width` pixels ended, `since_middle` pixels (16 a µs)
    /// after its middle (a 4 µs pulse: 32): the monitor locks the line to the pulse's middle, so a
    /// shorter pulse (CRTC R3 under 6) moves the picture right by half a character a step.
    ///
    /// The monitor's line oscillator does not jump to a pulse: each pulse pulls it by a part of
    /// the distance, at most a pull that grows with the pulse's width, so the picture settles over
    /// a few lines when HSYNC moves, and between the two when a line has two pulses.
    /// `since_middle` counts from the pulse's middle to where the beam is in the Gate Array's
    /// output, which runs 1.5 µs behind the CRTC.
    pub fn c_hsync_end(&mut self, since_middle: isize, width: isize) {
        let line = LINE_LENGTH as isize;
        let target = C_HSYNC_MIDDLE_PHASE as isize + since_middle;
        let at = self.phase as isize;
        let error = (target - at + line / 2).rem_euclid(line) - line / 2;
        let near = width / 2;
        let distance = error.abs();
        let late = ((20 * width - 176) / 48).max(0);
        let far = if error < 0 {
            late
        } else {
            // Early, it pulls more from 12 µs on: the 8 pulses of D4 then leave the picture still.
            let near_early = ((11 * width - 80) / 48).max(0);
            let far_early = late + (late - near_early) / 2;
            near_early + (far_early - near_early) * (distance - SYNC_EARLY_FAR).clamp(0, 64) / 64
        };
        let most = if distance <= near {
            distance
        } else {
            let past = (distance.min(SYNC_FAR) - near).max(0);
            near - past * (near - far) / (SYNC_FAR - near).max(1)
        };
        let pull = most * error.signum();
        let step = pull * 16;
        let step = step * (SYNC_PULL_NONE - error.abs()).clamp(0, SYNC_PULL_FADE) / SYNC_PULL_FADE;
        self.pending_pull += step;
    }

    /// HSYNC starts: the line continues from where the monitor puts the start of HSYNC (the usual
    /// 4 µs C-HSYNC, for tests).
    #[cfg(test)]
    pub fn horizontal_sync(&mut self) {
        self.phase = HSYNC_PHASE;
    }

    /// A VSYNC starts: the picture goes out. The oscillator takes it when it waits for one or is
    /// at most `SYNC_CATCH` lines from the frame's end; an earlier one is not caught and the
    /// oscillator runs on. The frame starts here once the C-VSYNC proves long enough
    /// (`catch_vsync`).
    pub fn mark_vsync(&mut self, video: &mut impl VideoSink) {
        video.draw_frame(&self.buffer);
        self.vsync_mark = (self.waiting_for_vsync || self.line >= FRAME_LINES - SYNC_CATCH).then_some(0);
        self.mark_late = self.phase >= HSYNC_PHASE;
        self.marked_lines = if self.waiting_for_vsync { FRAME_LINES + self.held / 16 } else { self.line } + self.mark_late as usize;
    }

    /// The C-VSYNC lasted long enough: a VSYNC the oscillator takes starts the frame where it
    /// started.
    pub fn catch_vsync(&mut self) {
        if let Some(lines) = self.vsync_mark.take() {
            self.line = lines.saturating_sub(self.mark_late as usize);
            self.center = FRAME_LINES as isize - self.marked_lines as isize;
            self.held = 0;
            self.frame_due = false;
            self.waiting_for_vsync = false;
        }
    }

    /// The C-VSYNC ended: a VSYNC not caught by then is lost.
    pub fn c_vsync_end(&mut self) {
        self.vsync_mark = None;
    }

    /// A VSYNC with a full C-VSYNC.
    #[cfg(test)]
    pub fn trigger_vsync(&mut self, video: &mut impl VideoSink) {
        self.mark_vsync(video);
        self.catch_vsync();
    }

    /// Sends the picture of a frame the oscillator started without VSYNC.
    pub fn take_frame(&mut self, video: &mut impl VideoSink) {
        if std::mem::take(&mut self.frame_due) {
            video.draw_frame(&self.buffer);
        }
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
                    let width = (hsync.min(6) - 2) as isize * 16;
                    screen.c_hsync_end(width / 2, width);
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

    /// A frame 8 lines shorter sits 4 lines (8 rows) lower, one 8 lines longer 4 lines higher; a
    /// full frame is back in place.
    #[test]
    fn a_shorter_frame_is_centered() {
        let mut screen = Screen::default();
        screen.trigger_vsync(&mut NullVideo);
        let frame = |screen: &mut Screen, lines: usize| {
            for _ in 0..lines * LINE_LENGTH / PIXELS_PER_WRITE {
                screen.write(&[1; 16]);
            }
            screen.trigger_vsync(&mut NullVideo);
        };
        frame(&mut screen, FRAME_LINES - 8);
        assert_eq!(screen.center, 8);
        frame(&mut screen, FRAME_LINES + 8);
        assert_eq!(screen.center, -8);
        frame(&mut screen, FRAME_LINES);
        assert_eq!(screen.center, 0);
    }

    /// The picture is the 272 lines from `TOP_LINES` after VSYNC's start,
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
        assert_eq!(row(0)[x..x + 4], HARDWARE_COLORS[TOP_LINES % 26 + 1], "the first line shown");
        assert_eq!(row(SCREEN_BUFFER_HEIGHT - 1)[x..x + 4], HARDWARE_COLORS[(TOP_LINES + 271) % 26 + 1]);
        assert!(screen.buffer.chunks_exact(4).all(|p| p != [0, 0, 0, 0]), "a pixel is never written");
    }
}
