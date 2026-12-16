//! The memory map: which RAM a program uses, as blocks of 256 bytes coloured by what the CPU did
//! there (ran code, wrote, only read). One panel shows 64 KB in four 16 KB parts, the ones the CPU
//! sees now outlined; the app gives it the blocks every frame and reads `opened` back.

use std::cell::Cell;

use crate::i18n::{tr, trf};
use drawnui::prelude::*;
use drawnui::skia::{FilterMode, Font, Image, MipmapMode, Paint, PaintStyle, SamplingOptions};
use drawncpc_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};
use drawncpc_core::debug::memory_map::{CODE, READ, WRITTEN};

/// Blocks of one panel: 64 KB.
pub const PANEL_BLOCKS: usize = 256;
const COLUMNS: usize = 16;
/// A 16 KB part: 64 blocks, four rows.
const PART_ROWS: usize = 4;
const CELL: f32 = 14.0;
const GAP: f32 = 2.0;
const PART_GAP: f32 = 10.0;
const LABEL: f32 = 104.0;
const HEADER: f32 = 26.0;
const FONT_SIZE: f32 = 12.0;

pub const CODE_COLOR: u32 = 0xFF6EA8FE;
pub const WRITTEN_COLOR: u32 = 0xFF4CC38A;
pub const READ_COLOR: u32 = 0xFFB08CF0;
pub const UNUSED_COLOR: u32 = 0xFF2B3042;
const TEXT: u32 = 0xFFE7EAF3;
const MUTED: u32 = 0xFF9AA1B5;
const SEEN: u32 = 0xFFE0B060;
const CURSOR: u32 = 0xFFFFFFFF;

/// The colour of a block: code first (a program writing its own code still shows code).
pub fn color(kind: u8) -> u32 {
    if kind & CODE != 0 {
        CODE_COLOR
    } else if kind & WRITTEN != 0 {
        WRITTEN_COLOR
    } else if kind & READ != 0 {
        READ_COLOR
    } else {
        UNUSED_COLOR
    }
}

/// What the CPU did in a block, in words.
pub fn kind_text(kind: u8) -> &'static str {
    match (kind & CODE != 0, kind & WRITTEN != 0, kind & READ != 0) {
        (true, true, _) => tr("code, written"),
        (true, false, _) => tr("code"),
        (false, true, true) => tr("written and read"),
        (false, true, false) => tr("written"),
        (false, false, true) => tr("read only"),
        _ => tr("not used"),
    }
}

pub struct MapPanel {
    /// The panel's first block in the 128 KB map: 0 for the main 64 KB, 256 for the extra one.
    pub first: usize,
    pub title: String,
    /// The names of the four 16 KB parts.
    pub parts: [String; 4],
    pub blocks: [u8; PANEL_BLOCKS],
    /// The parts the CPU sees now.
    pub seen: [bool; 4],
    pub cursor: usize,
    pub hover: Option<usize>,
    /// A block clicked or picked with Enter, for the app to open (a block of the 128 KB map).
    pub opened: Option<usize>,
    focused: bool,
    /// The panel's left and top edges and its scale at the last paint (hits need them).
    origin: Cell<(f32, f32, f32)>,
}

impl MapPanel {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(first: usize, title: String, parts: [String; 4]) -> Build<MapPanel> {
        let width = LABEL + COLUMNS as f32 * (CELL + GAP);
        let height = HEADER + 4.0 * PART_ROWS as f32 * (CELL + GAP) + 3.0 * PART_GAP;
        Build::new(MapPanel { first, title, parts, blocks: [0; PANEL_BLOCKS], seen: [false; 4], cursor: 0, hover: None, opened: None, focused: false, origin: Cell::new((0.0, 0.0, 1.0)) })
            .can_be_focused(true)
            .width_request(width)
            .height_request(height)
    }

    /// Where block `i` of the panel is drawn, in unscaled pixels from the panel's corner.
    fn cell_at(i: usize) -> (f32, f32) {
        let (row, column) = (i / COLUMNS, i % COLUMNS);
        let part = row / PART_ROWS;
        (LABEL + column as f32 * (CELL + GAP), HEADER + row as f32 * (CELL + GAP) + part as f32 * PART_GAP)
    }

    /// The block under a gesture point (pixels, the space of the panel's rect).
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        // The gesture point is in the same space as the panel's rect.
        let (left, top, scale) = self.origin.get();
        let (x, y) = ((x - left) / scale, (y - top) / scale);
        (0..PANEL_BLOCKS).find(|i| {
            let (left, top) = Self::cell_at(*i);
            (left..left + CELL + GAP).contains(&x) && (top..top + CELL + GAP).contains(&y)
        })
    }

    /// The addresses of block `i` of the panel and what the CPU did there.
    pub fn describe(&self, i: usize) -> String {
        let start = (i * 256) as u32;
        let part = &self.parts[i / 64];
        let (from, to) = (format!("{start:04X}"), format!("{:04X}", start + 255));
        trf("{panel}, {part}: &{from}–&{to}, {kind}", &[("panel", &self.title), ("part", part), ("from", &from), ("to", &to), ("kind", kind_text(self.blocks[i]))])
    }
}

/// The CPC's screen beside the panels, live: what the program shows while its memory is mapped.
pub struct Thumb {
    pub frame: Option<Image>,
}

impl Thumb {
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> Build<Thumb> {
        Build::new(Thumb { frame: None }).height_request(PANEL_HEIGHT)
    }
}

impl Control for Thumb {
    fn paint(&self, cx: &mut PaintCx) {
        let Some(frame) = &self.frame else { return };
        // Under the panels' header line, so its top meets the map's first row.
        let (w, h) = (SCREEN_BUFFER_WIDTH as f32, SCREEN_BUFFER_HEIGHT as f32);
        let r = cx.rect;
        let top = r.top + HEADER * cx.scale;
        let k = (r.width() / w).min((r.bottom - top) / h);
        let dst = drawnui::skia::Rect::from_xywh(r.left, top, w * k, h * k);
        cx.canvas.draw_image_rect_with_sampling_options(frame, None, dst, SamplingOptions::new(FilterMode::Linear, MipmapMode::None), &Paint::default());
    }

    fn accessibility_role(&self) -> Option<&'static str> {
        Some(Aria::IMG)
    }
}

/// A panel's height, in points.
pub const PANEL_HEIGHT: f32 = HEADER + 4.0 * PART_ROWS as f32 * (CELL + GAP) + 3.0 * PART_GAP;

impl Control for MapPanel {
    fn paint(&self, cx: &mut PaintCx) {
        let s = cx.scale;
        let r = cx.rect;
        self.origin.set((r.left, r.top, s));
        let Some(font): Option<Font> = cx.fonts.font_for(crate::tools::MONO, 0, false, FONT_SIZE * s) else { return };
        let Some(title_font): Option<Font> = cx.fonts.font_for("Default", 0, false, 14.0 * s) else { return };
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(Color::new(TEXT));
        cx.canvas.draw_str(&self.title, (r.left, r.top + 15.0 * s), &title_font, &paint);
        let side = COLUMNS as f32 * (CELL + GAP) - GAP;
        for (part, name) in self.parts.iter().enumerate() {
            let (left, top) = Self::cell_at(part * 64);
            let height = PART_ROWS as f32 * (CELL + GAP) - GAP;
            paint.set_style(PaintStyle::Fill);
            paint.set_color(Color::new(if self.seen[part] { SEEN } else { MUTED }));
            for (line, text) in name.lines().enumerate() {
                cx.canvas.draw_str(text, (r.left, r.top + (top + 11.0 + line as f32 * 15.0) * s), &font, &paint);
            }
            if self.seen[part] {
                // The part the CPU sees now: framed.
                paint.set_style(PaintStyle::Stroke);
                paint.set_stroke_width(1.5 * s);
                cx.canvas.draw_rect(Rect::from_xywh(r.left + (left - 3.0) * s, r.top + (top - 3.0) * s, (side + 6.0) * s, (height + 6.0) * s), &paint);
            }
        }
        paint.set_style(PaintStyle::Fill);
        for (i, kind) in self.blocks.iter().enumerate() {
            let (left, top) = Self::cell_at(i);
            let rect = Rect::from_xywh(r.left + left * s, r.top + top * s, CELL * s, CELL * s);
            paint.set_color(Color::new(color(*kind)));
            cx.canvas.draw_rect(rect, &paint);
            let lit = if self.focused && i == self.cursor { Some(2.0) } else if self.hover == Some(i) { Some(1.5) } else { None };
            if let Some(width) = lit {
                paint.set_style(PaintStyle::Stroke);
                paint.set_stroke_width(width * s);
                paint.set_color(Color::new(CURSOR));
                cx.canvas.draw_rect(rect, &paint);
                paint.set_style(PaintStyle::Fill);
            }
        }
    }

    fn on_gesture(&mut self, cx: &mut GestureCx, gesture: &Gesture) -> Handled {
        match gesture.kind {
            GestureKind::Down => {
                if let Some(i) = self.hit(cx.point.x, cx.point.y) {
                    self.cursor = i;
                }
                cx.focus();
                cx.invalidate(Dirty::DRAW);
                Handled::Yes
            }
            GestureKind::Tapped => {
                if let Some(i) = self.hit(cx.point.x, cx.point.y) {
                    self.opened = Some(self.first + i);
                }
                Handled::Yes
            }
            GestureKind::Pointer => {
                let hover = self.hit(cx.point.x, cx.point.y);
                if hover != self.hover {
                    self.hover = hover;
                    cx.invalidate(Dirty::DRAW);
                }
                Handled::No
            }
            _ => Handled::No,
        }
    }

    fn on_key(&mut self, cx: &mut GestureCx, event: &KeyEvent) -> bool {
        if event.kind != KeyKind::Down {
            return false;
        }
        let step: i32 = match event.key {
            "ArrowLeft" => -1,
            "ArrowRight" => 1,
            "ArrowUp" => -(COLUMNS as i32),
            "ArrowDown" => COLUMNS as i32,
            "Enter" | " " => {
                self.opened = Some(self.first + self.cursor);
                return true;
            }
            _ => return false,
        };
        self.cursor = (self.cursor as i32 + step).clamp(0, PANEL_BLOCKS as i32 - 1) as usize;
        cx.invalidate(Dirty::DRAW);
        true
    }

    fn on_focus_changed(&mut self, cx: &mut GestureCx, focused: bool) {
        self.focused = focused;
        cx.invalidate(Dirty::DRAW);
    }

    fn accessibility_role(&self) -> Option<&'static str> {
        Some(Aria::GRID)
    }
}

/// The map in a few lines: how much code and data, where, and which extra blocks.
pub fn summary(blocks: &[u8], extended: bool) -> String {
    let base = &blocks[..PANEL_BLOCKS];
    let span = |kind: u8| -> Option<String> {
        let used: Vec<usize> = (0..PANEL_BLOCKS).filter(|i| base[*i] & kind != 0 && (kind != READ || base[*i] & (CODE | WRITTEN) == 0)).collect();
        let (first, last) = (*used.first()?, *used.last()?);
        let kb = used.len() as f32 / 4.0;
        Some(trf("{kb} KB, &{from}–&{to}", &[("kb", &kb.to_string()), ("from", &format!("{:04X}", first * 256)), ("to", &format!("{:04X}", last * 256 + 255))]))
    };
    let none = || tr("none").to_owned();
    let mut lines = vec![
        trf("Code: {span}", &[("span", &span(CODE).unwrap_or_else(none))]),
        trf("Written: {span}", &[("span", &span(WRITTEN).unwrap_or_else(none))]),
        trf("Read only: {span}", &[("span", &span(READ).unwrap_or_else(none))]),
    ];
    if extended {
        let used: Vec<String> = (0..4).filter(|b| blocks[PANEL_BLOCKS + b * 64..PANEL_BLOCKS + (b + 1) * 64].iter().any(|k| *k != 0)).map(|b| (b + 4).to_string()).collect();
        lines.push(if used.is_empty() {
            tr("Extra 64K: not used").to_owned()
        } else if used.len() == 1 {
            trf("Extra 64K: block {n} used (1 of 4)", &[("n", &used[0])])
        } else {
            trf("Extra 64K: blocks {blocks} used ({count} of 4)", &[("blocks", &used.join(", ")), ("count", &used.len().to_string())])
        });
    }
    lines.join("\n")
}

/// The memory blocks (0 to 7, 4 to 7 being the extra 64 KB) the CPU sees in each 16 KB slot under
/// RAM configuration `config` (the 6128's standard table).
pub fn seen_blocks(config: u8) -> [usize; 4] {
    match config & 7 {
        0 => [0, 1, 2, 3],
        1 => [0, 1, 2, 7],
        2 => [4, 5, 6, 7],
        3 => [0, 3, 2, 7],
        c => [0, c as usize, 2, 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_where_code_and_data_are() {
        let mut blocks = [0u8; 512];
        blocks[0x40..0x48].fill(CODE | READ);
        blocks[0xC0..0x100].fill(WRITTEN);
        blocks[0x50] = READ;
        blocks[256 + 64 * 2] = WRITTEN;
        let text = summary(&blocks, true);
        assert!(text.contains("Code: 2 KB, &4000–&47FF"), "{text}");
        assert!(text.contains("Written: 16 KB, &C000–&FFFF"), "{text}");
        assert!(text.contains("Read only: 0.25 KB, &5000–&50FF"), "{text}");
        assert!(text.contains("block 6 used (1 of 4)"), "{text}");
        assert!(!summary(&blocks, false).contains("Extra"));
        assert_eq!(seen_blocks(3), [0, 3, 2, 7]);
        assert_eq!(seen_blocks(5), [0, 5, 2, 3]);
    }
}
