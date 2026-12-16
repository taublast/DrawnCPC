//! The hex editor's grid: memory as rows of 16 bytes in hex and as text, edited in place. Click a
//! byte or move with the arrows, type two hex digits and the byte is written; Tab moves the cursor
//! between the hex and the text column, where a typed character writes its code. The app reads
//! the writes (`writes`) and gives the grid the bytes to show (`bytes`) every frame.

use crate::i18n::trf;
use std::cell::Cell;
use std::collections::HashSet;

use drawnui::prelude::*;
use drawnui::skia::{Font, Paint};

/// Rows of 16 bytes shown.
pub const ROWS: u16 = 16;
const PAGE_BYTES: u16 = ROWS * 16;
const FONT_SIZE: f32 = 14.0;
const LINE: f32 = 1.5;

/// Columns, in characters: the address, its gap, 16 bytes of "XX " with one more space after the
/// eighth, then the text.
const HEX_COLUMN: f32 = 6.0;
const TEXT_COLUMN: f32 = 57.0;
const COLUMNS: f32 = 73.0;
/// The grid's width, in points.
pub const WIDTH: f32 = COLUMNS * FONT_SIZE * 0.6;

const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const ACCENT: u32 = 0xFF6EA8FE;
const CURSOR: u32 = 0xFF1E3A66;
const HOVER: u32 = 0xFF2B3042;
const ROM: u32 = 0xFFE0B060;

pub struct HexGrid {
    /// The first address shown.
    pub start: u16,
    /// The bytes from `start` on, as the app read them, and which of them come from a ROM.
    pub bytes: Vec<u8>,
    pub rom: Vec<bool>,
    /// A ROM or the CPU's view shows: nothing can be typed in.
    pub read_only: bool,
    pub cursor: u16,
    /// The high digit of the cursor's byte was typed: the next digit is the low one.
    low: bool,
    /// The cursor is in the text column.
    pub text_side: bool,
    /// Bytes changed here: drawn in the accent color.
    edited: HashSet<u16>,
    /// Bytes typed since the app last took them: (address, value).
    pub writes: Vec<(u16, u8)>,
    hover: Option<u16>,
    focused: bool,
    /// Character width and line height in pixels, from the last paint (hits need them).
    cell: Cell<(f32, f32)>,
    /// The grid's top left corner at the last paint: gesture points are in the same space.
    origin: Cell<(f32, f32)>,
}

impl HexGrid {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(start: u16, read_only: bool) -> Build<HexGrid> {
        Build::new(HexGrid { read_only, ..Self::at(start) }).can_be_focused(true).height_request(ROWS as f32 * FONT_SIZE * LINE).width_request(COLUMNS * FONT_SIZE * 0.6)
    }

    fn at(start: u16) -> HexGrid {
        HexGrid {
            start,
            bytes: Vec::new(),
            rom: Vec::new(),
            read_only: false,
            cursor: start,
            low: false,
            text_side: false,
            edited: HashSet::new(),
            writes: Vec::new(),
            hover: None,
            focused: false,
            cell: Cell::new((0.0, 0.0)),
            origin: Cell::new((0.0, 0.0)),
        }
    }

    /// Shows `address` first, the cursor on it.
    pub fn go_to(&mut self, address: u16) {
        (self.start, self.cursor, self.low) = (address, address, false);
    }

    /// What a screen reader says: where the cursor is and the byte there.
    pub fn describe(&self) -> String {
        let address = format!("&{:04X}", self.cursor);
        match (self.byte(self.cursor), self.text_side) {
            (Some(b), true) => trf("Hex editor, {address} is {byte}, text column", &[("address", &address), ("byte", &format!("&{b:02X}"))]),
            (Some(b), false) => trf("Hex editor, {address} is {byte}, hex column", &[("address", &address), ("byte", &format!("&{b:02X}"))]),
            (None, true) => trf("Hex editor, {address}, text column", &[("address", &address)]),
            (None, false) => trf("Hex editor, {address}, hex column", &[("address", &address)]),
        }
    }

    fn byte(&self, address: u16) -> Option<u8> {
        self.bytes.get(address.wrapping_sub(self.start) as usize).copied()
    }

    fn write(&mut self, address: u16, value: u8) {
        if let Some(b) = self.bytes.get_mut(address.wrapping_sub(self.start) as usize) {
            *b = value;
        }
        self.writes.push((address, value));
        self.edited.insert(address);
    }

    /// The cursor moves `step` bytes; the view follows it a row at a time, a page with Page Up and
    /// Page Down.
    fn move_by(&mut self, step: i32) {
        self.low = false;
        if step.unsigned_abs() == PAGE_BYTES as u32 {
            self.start = self.start.wrapping_add(step as u16);
        }
        self.cursor = self.cursor.wrapping_add(step as u16);
        while self.cursor.wrapping_sub(self.start) >= PAGE_BYTES {
            self.start = if step < 0 { self.start.wrapping_sub(16) } else { self.start.wrapping_add(16) };
        }
    }

    /// The byte under a gesture point (pixels, the space of the grid's rect), and whether it is in
    /// the text.
    fn hit(&self, x: f32, y: f32) -> Option<(u16, bool)> {
        let (w, h) = self.cell.get();
        let (left, top) = self.origin.get();
        let (x, y) = (x - left, y - top);
        if w <= 0.0 || x < 0.0 || y < 0.0 {
            return None;
        }
        let row = (y / h) as u16;
        let column = x / w;
        if row >= ROWS {
            return None;
        }
        let (i, text) = if (TEXT_COLUMN..TEXT_COLUMN + 16.0).contains(&column) {
            ((column - TEXT_COLUMN) as u16, true)
        } else if (HEX_COLUMN..TEXT_COLUMN - 1.0).contains(&column) {
            let c = column - HEX_COLUMN;
            // The extra space after the eighth byte.
            let c = if c >= 24.0 { c - 1.0 } else { c };
            (((c / 3.0) as u16).min(15), false)
        } else {
            return None;
        };
        Some((self.start.wrapping_add(row * 16 + i), text))
    }
}

/// Where byte `i` of a row starts, in characters: in hex, or in the text.
fn hex_x(i: u16) -> f32 {
    HEX_COLUMN + i as f32 * 3.0 + if i >= 8 { 1.0 } else { 0.0 }
}

fn printable(b: u8) -> char {
    if (0x20..0x7F).contains(&b) { b as char } else { '·' }
}

impl Control for HexGrid {
    fn paint(&self, cx: &mut PaintCx) {
        let Some(font): Option<Font> = cx.fonts.font_for(crate::tools::MONO, 0, false, FONT_SIZE * cx.scale) else { return };
        let w = font.measure_str("0", None).0;
        let h = FONT_SIZE * LINE * cx.scale;
        self.cell.set((w, h));
        let r = cx.rect;
        self.origin.set((r.left, r.top));
        let baseline = (h + FONT_SIZE * cx.scale * 0.7) / 2.0;
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        let focused = self.focused;
        let box_at = |x: f32, row: u16, chars: f32| Rect::from_xywh(r.left + x * w - w * 0.2, r.top + row as f32 * h, chars * w + w * 0.4, h);
        for row in 0..ROWS {
            let start = self.start.wrapping_add(row * 16);
            let y = r.top + row as f32 * h + baseline;
            paint.set_color(Color::new(MUTED));
            cx.canvas.draw_str(format!("{start:04X}"), (r.left, y), &font, &paint);
            for i in 0..16u16 {
                let address = start.wrapping_add(i);
                let Some(b) = self.byte(address) else { continue };
                // The hovered byte, then the cursor: its own column strong, the other one faint.
                if self.hover == Some(address) {
                    paint.set_color(Color::new(HOVER));
                    cx.canvas.draw_rect(box_at(hex_x(i), row, 2.0), &paint);
                    cx.canvas.draw_rect(box_at(TEXT_COLUMN + i as f32, row, 1.0), &paint);
                }
                if address == self.cursor {
                    let (strong, faint) = if self.text_side {
                        (box_at(TEXT_COLUMN + i as f32, row, 1.0), box_at(hex_x(i), row, 2.0))
                    } else {
                        (box_at(hex_x(i), row, 2.0), box_at(TEXT_COLUMN + i as f32, row, 1.0))
                    };
                    paint.set_color(Color::new(CURSOR));
                    cx.canvas.draw_rect(strong, &paint);
                    paint.set_color(Color::new(HOVER));
                    cx.canvas.draw_rect(faint, &paint);
                    if focused {
                        // The digit or character the next key changes.
                        let x = if self.text_side { TEXT_COLUMN + i as f32 } else { hex_x(i) + if self.low { 1.0 } else { 0.0 } };
                        paint.set_color(Color::new(ACCENT));
                        cx.canvas.draw_rect(Rect::from_xywh(r.left + x * w, r.top + (row + 1) as f32 * h - 2.0 * cx.scale, w, 2.0 * cx.scale), &paint);
                    }
                }
                let from_rom = self.rom.get(address.wrapping_sub(self.start) as usize).copied().unwrap_or(false);
                paint.set_color(Color::new(if self.edited.contains(&address) { ACCENT } else if from_rom { ROM } else { TEXT }));
                cx.canvas.draw_str(format!("{b:02X}"), (r.left + hex_x(i) * w, y), &font, &paint);
                cx.canvas.draw_str(printable(b).to_string(), (r.left + (TEXT_COLUMN + i as f32) * w, y), &font, &paint);
            }
        }
    }

    fn on_gesture(&mut self, cx: &mut GestureCx, gesture: &Gesture) -> Handled {
        match gesture.kind {
            GestureKind::Down => {
                if let Some((address, text)) = self.hit(cx.point.x, cx.point.y) {
                    (self.cursor, self.text_side, self.low) = (address, text, false);
                }
                cx.focus();
                cx.invalidate(Dirty::DRAW);
                Handled::Yes
            }
            GestureKind::Tapped => Handled::Yes,
            GestureKind::Pointer => {
                let hover = self.hit(cx.point.x, cx.point.y).map(|(a, _)| a);
                if hover != self.hover {
                    self.hover = hover;
                    cx.invalidate(Dirty::DRAW);
                }
                Handled::No
            }
            GestureKind::Wheel if !gesture.wheel_horizontal => {
                // Three rows a notch; the cursor stays where it is.
                let rows = (-gesture.wheel).round() as i32 * 3;
                self.start = self.start.wrapping_add((rows * 16) as u16);
                cx.invalidate(Dirty::DRAW);
                Handled::Yes
            }
            _ => Handled::No,
        }
    }

    fn on_key(&mut self, cx: &mut GestureCx, event: &KeyEvent) -> bool {
        let modifiers = event.modifiers();
        if modifiers.ctrl || modifiers.alt || modifiers.meta {
            return false;
        }
        let used = match event.kind {
            KeyKind::Down => {
                let step = match event.key {
                    "ArrowLeft" | "Backspace" => Some(-1),
                    "ArrowRight" => Some(1),
                    "ArrowUp" => Some(-16),
                    "ArrowDown" => Some(16),
                    "PageUp" => Some(-(PAGE_BYTES as i32)),
                    "PageDown" => Some(PAGE_BYTES as i32),
                    _ => None,
                };
                match (step, event.key) {
                    (Some(step), _) => {
                        self.move_by(step);
                        true
                    }
                    (_, "Home") => {
                        self.move_by(-((self.cursor.wrapping_sub(self.start) % 16) as i32));
                        true
                    }
                    (_, "End") => {
                        self.move_by(15 - (self.cursor.wrapping_sub(self.start) % 16) as i32);
                        true
                    }
                    (_, "Tab") => {
                        (self.text_side, self.low) = (!self.text_side, false);
                        true
                    }
                    _ => false,
                }
            }
            KeyKind::Char if self.read_only => false,
            KeyKind::Char => {
                let Some(c) = event.text.chars().next() else { return false };
                let old = self.byte(self.cursor).unwrap_or(0);
                if self.text_side {
                    if !(' '..='~').contains(&c) {
                        return false;
                    }
                    self.write(self.cursor, c as u8);
                    self.move_by(1);
                } else {
                    let Some(digit) = c.to_digit(16) else { return false };
                    let digit = digit as u8;
                    if self.low {
                        self.write(self.cursor, (old & 0xF0) | digit);
                        self.move_by(1);
                    } else {
                        self.write(self.cursor, (digit << 4) | (old & 0x0F));
                        self.low = true;
                    }
                }
                true
            }
            _ => false,
        };
        if used {
            cx.invalidate(Dirty::DRAW);
        }
        used
    }

    fn on_focus_changed(&mut self, cx: &mut GestureCx, focused: bool) {
        self.focused = focused;
        cx.invalidate(Dirty::DRAW);
    }

    fn accessibility_role(&self) -> Option<&'static str> {
        Some(Aria::TEXT_BOX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> HexGrid {
        let mut g = HexGrid::at(0x4000);
        g.bytes = vec![0; PAGE_BYTES as usize];
        g
    }

    #[test]
    fn the_view_follows_the_cursor() {
        let mut g = grid();
        g.move_by(-1);
        assert_eq!((g.cursor, g.start), (0x3FFF, 0x3FF0));
        g.move_by(PAGE_BYTES as i32);
        assert_eq!((g.cursor, g.start), (0x40FF, 0x40F0));
        g.go_to(0x4000);
        for _ in 0..ROWS {
            g.move_by(16);
        }
        assert_eq!((g.cursor, g.start), (0x4100, 0x4010));
    }
}
