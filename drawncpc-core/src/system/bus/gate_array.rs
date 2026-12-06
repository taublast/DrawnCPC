use serde::{Deserialize, Serialize};

use crate::VideoSink;
use crate::debug::DebugSource;
use crate::debug::Debuggable;
use crate::debug::Snapshottable;
use crate::debug::event::GateArrayDebugEvent;
use crate::debug::view::GateArrayDebugView;
use crate::system::bus::crtc;
use crate::system::bus::screen;
use crate::system::clock::MasterClockTick;
use crate::system::memory::MemManage;
use crate::system::memory::MemRead;

pub trait GateArray: Default {
    fn write_byte(&mut self, memory: &mut impl MemManage, port: u16, value: u8);
    fn acknowledge_interrupt(&mut self);
    fn step(
        &mut self,
        crtc: &impl crtc::CrtController,
        memory: &mut (impl MemRead + MemManage),
        screen: &mut screen::Screen,
        video: &mut impl VideoSink,
        master_clock: MasterClockTick,
    ) -> bool;
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Amstrad40007 {
    current_screen_mode: u8,
    requested_screen_mode: Option<u8>,
    hsync_active: bool,
    vsync_active: bool,
    hsyncs_since_last_vsync: u16,
    interrupt_counter: u8,
    hold_interrupt: bool,
    /// The interrupt request on the CPU's INT line: held until the CPU acknowledges it, or a
    /// write with bit 4 set clears it.
    #[serde(default)]
    interrupt_pending: bool,
    selected_pen: usize,
    pen_colors: [u8; 17], // 16 colors + border
    master_clock: MasterClockTick,
    /// The Gate Array's own VSYNC: from the CRTC's VSYNC start for 26 HSYNC ends (V26), black,
    /// whatever the CRTC's VSYNC length (R3h on CRTC 0).
    #[serde(default)]
    ga_vsync: bool,
    #[serde(default)]
    ga_vsync_hsyncs: u8,
    /// The microseconds the C-VSYNC was active so far: from the 2nd to the 6th HSYNC end of the
    /// VSYNC-GA, outside the C-HSYNC pulses (C-SYNC is HSYNC XNOR VSYNC, CRTC Compendium 16.2.3).
    #[serde(default)]
    c_vsync_us: u16,
    /// The microseconds of the CRTC's HSYNC so far (the Gate Array's HSYNC-GA count).
    #[serde(default)]
    hsync_us: u8,
    /// This HSYNC's C-HSYNC has gone to the monitor.
    #[serde(default)]
    c_hsync_sent: bool,
    /// Microseconds since the last HSYNC started, whether it still runs or not.
    #[serde(default)]
    since_hsync: u8,
    /// The mode before the one applied in this microsecond.
    #[serde(default)]
    mode_switch_from: Option<u8>,
    /// The pens of the last three microseconds (oldest first), and whether HSYNC or VSYNC blacked
    /// them: the pixels go out `PIXEL_DELAY` after the CRTC's character.
    #[serde(default)]
    pen_history: [[u8; 16]; 3],
    #[serde(default)]
    black_history: [bool; 3],
    /// The last microsecond's pixels before border: its DISPEN may still change (a CRTC write
    /// within the character) until they go out.
    #[serde(default)]
    character_pixels: [u8; 16],
    /// The two bytes behind `character_pixels`, decoded again when the mode changes on them.
    #[serde(default)]
    character_bytes: [usize; 2],
}

/// How many mode 2 pixels (16 a µs) the Gate Array shows a character's pixels after the CRTC's
/// character starts. An ink change shows at the same place among the pixels on every CRTC type
/// (CRTC Compendium 9.2.2, p.49-51: an OUT (n),A or OUT (C),r colour change from the 10th pixel of
/// the character the GA displays in the instruction's 3rd µs, the one before the CRTC's), so the
/// pixels lag the ink by this much on all of them; the HSYNC black zone lags `black_lead` less.
const PIXEL_DELAY: usize = 24;
/// The microseconds of active C-VSYNC the monitor needs to take a VSYNC (CRTC Compendium 16.2.4).
const C_VSYNC_LOCK: u16 = 12;

impl Amstrad40007 {
    fn update_interrupt_counter(&mut self, crtc: &impl crtc::CrtController) -> bool {
        let mut generate_interrupt = false;
        if self.hsync_active && !crtc.read_ga_hsync() {
            self.interrupt_counter += 1;
            self.hsyncs_since_last_vsync += 1;

            if self.interrupt_counter == 52 {
                self.interrupt_counter = 0;
                generate_interrupt = true;
            }
        }

        if !self.vsync_active && crtc.read_vertical_sync() {
            self.hsyncs_since_last_vsync = 0;
            self.hold_interrupt = true;
        }

        // Two lines into the vertical sync the counter restarts; an interrupt comes then only if
        // it had counted 32 lines or more (else the next one would come too soon after the last).
        if self.hold_interrupt && self.hsyncs_since_last_vsync == 2 {
            if self.interrupt_counter & 0x20 != 0 {
                generate_interrupt = true;
            }
            self.interrupt_counter = 0;
            self.hold_interrupt = false;
        }

        if generate_interrupt {
            self.emit_debug_event(GateArrayDebugEvent::InterruptGenerated, self.master_clock);
        }

        generate_interrupt
    }

    /// The Gate Array takes a mode written before or during its HSYNC-GA (at most 6 µs) at the end
    /// of each of its microseconds from the 2nd: a mode written by then takes effect on the 3rd µs,
    /// one written in the HSYNC-GA's 3rd to 6th µs on the next. An HSYNC under 2 µs, or one cut by
    /// R3.JIT in its 2nd µs, changes nothing. The new mode starts at the `mode_switch_pixel`th
    /// pixel of the character the Gate Array displays then (see `write_to_screen`).
    /// microsecond.
    fn update_screen_mode(&mut self, crtc: &impl crtc::CrtController) {
        self.mode_switch_from = None;
        // The HSYNC-GA ran through the previous microsecond.
        let taken = (3..=7).contains(&self.since_hsync)
            && self.hsync_us >= self.since_hsync - 1
            && !(self.hsync_us == 2 && crtc.read_hsync_cut());
        if taken
            && let Some(requested) = self.requested_screen_mode.take()
        {
            let was = self.current_screen_mode;
            self.current_screen_mode = requested;
            self.mode_switch_from = Some(was);
            log::trace!("New screen mode: {}", self.current_screen_mode);
            self.emit_debug_event(
                GateArrayDebugEvent::ScreenModeChanged {
                    is: self.current_screen_mode,
                    was,
                    applied: true,
                },
                self.master_clock,
            );
        }
    }

    /// An HSYNC an R2 write started within the CRTC's last character (R2.JIT) began in that
    /// microsecond, after the Gate Array sampled it: the Gate Array counts that microsecond as the
    /// HSYNC's first (C-HSYNC, mode change, R52) and blacks it from a quarter µs in, 4 pixels after
    /// where an HSYNC started on its compare blacks it (CRTC Compendium 9.3.4.1, 16.2.3).
    fn take_late_hsync(&mut self, crtc: &impl crtc::CrtController) {
        if self.hsync_active || crtc.read_previous_ga_hsync() != Some(true) {
            return;
        }
        self.hsync_active = true;
        self.hsync_us = 1;
        self.since_hsync = 1;
        self.c_hsync_sent = false;
        self.black_history[2] = true;
    }

    /// Counts the HSYNC's microseconds; when its C-HSYNC ends (the HSYNC ends, or 6 µs in), the
    /// monitor locks to it: the pulse runs from the 3rd µs to that end, none when the HSYNC is
    /// 2 µs or shorter.
    fn update_hsync(&mut self, crtc: &impl crtc::CrtController, screen: &mut screen::Screen) {
        if crtc.read_ga_hsync() {
            if !self.hsync_active {
                self.hsync_us = 0;
                self.c_hsync_sent = false;
                self.since_hsync = 0;
            } else if crtc.read_hsync_restart() {
                // The HSYNC ended and started again within the character: the second C-HSYNC
                // runs from the restart's 2nd µs (CRTC Compendium 15.3.4).
                self.hsync_us = 1;
                self.c_hsync_sent = false;
                self.since_hsync = 1;
            }
            self.hsync_us = self.hsync_us.saturating_add(1);
        }
        self.since_hsync = self.since_hsync.saturating_add(1);
        let ended = (self.hsync_active && !crtc.read_ga_hsync()) || self.hsync_us == 7;
        if ended && !self.c_hsync_sent {
            self.c_hsync_sent = true;
            let length = if crtc.read_ga_hsync() { 6 } else { self.hsync_us.min(6) as usize };
            if length > 2 {
                // An HSYNC cut by R3.JIT makes a C-HSYNC a quarter µs longer: its middle, where
                // the monitor locks, comes 2 pixels later.
                let cut = length < 6 && crtc.read_hsync_cut();
                let since_middle = (length - 2) * 8 - if cut { 2 } else { 0 };
                let width = (length - 2) * 16 + if cut { 4 } else { 0 };
                screen.c_hsync_end(
                    since_middle as isize - PIXEL_DELAY as isize
                        + crtc.monitor_calibration() as isize,
                    width as isize,
                );
            }
        }
    }

    /// The VSYNC-GA and its C-VSYNC: the monitor takes a VSYNC whose C-VSYNC lasts long enough
    /// (CRTC Compendium 16.2.4: under 11 to 12 µs it cannot anchor the picture).
    fn update_ga_vsync(&mut self, crtc: &impl crtc::CrtController, screen: &mut screen::Screen) {
        if !self.vsync_active && crtc.read_vertical_sync() {
            self.ga_vsync = true;
            self.ga_vsync_hsyncs = 0;
            self.c_vsync_us = 0;
        }
        if self.ga_vsync && self.hsync_active && !crtc.read_ga_hsync() {
            self.ga_vsync_hsyncs += 1;
            if self.ga_vsync_hsyncs == 6 {
                screen.c_vsync_end();
            }
            if self.ga_vsync_hsyncs == 26 {
                self.ga_vsync = false;
            }
        }
        let c_hsync = crtc.read_ga_hsync() && (3..=6).contains(&self.hsync_us);
        if self.ga_vsync && (2..6).contains(&self.ga_vsync_hsyncs) && !c_hsync {
            self.c_vsync_us = self.c_vsync_us.saturating_add(1);
            if self.c_vsync_us == C_VSYNC_LOCK {
                screen.catch_vsync();
            }
        }
    }

    fn write_to_screen(
        &mut self,
        crtc: &impl crtc::CrtController,
        memory: &mut (impl MemRead + MemManage),
        screen: &mut screen::Screen,
        video: &mut impl VideoSink,
    ) {
        if !self.vsync_active && crtc.read_vertical_sync() {
            screen.mark_vsync(video);
        }

        // The last character's pixels have not gone out yet: they take its DISPEN as it ended.
        if let Some((display, half_border)) = crtc.read_previous_display() {
            self.pen_history[2] = Self::with_border(self.character_pixels, display, half_border);
        }
        // A mode change takes effect on the pixels going out, within the character the Gate
        // Array displays (the CRTC's previous one): from its 6th mode 2 pixel on CRTC 0, 1 and 2,
        // its 4th on CRTC 4. On CRTC 1 that is where an HSYNC of 2 µs gives the display back, on
        // the others a pixel later (CRTC Compendium 9.3.4.1).
        if self.mode_switch_from.is_some() {
            let mut now = [0; 16];
            self.decode(self.current_screen_mode, self.character_bytes, &mut now);
            let from = crtc.mode_switch_pixel();
            for (pen, now) in self.pen_history[2][from..].iter_mut().zip(&now[from..]) {
                if *pen != 0x10 {
                    *pen = *now;
                }
            }
        }
        (self.character_pixels, self.character_bytes) = self.character_pixels(crtc, memory);
        let pens = Self::with_border(
            self.character_pixels,
            crtc.read_display_enabled(),
            crtc.read_half_border(),
        );
        let [_, previous, current] = self.pen_history;
        self.pen_history = [previous, current, pens];
        let [_, previous, current] = self.black_history;
        self.black_history = [previous, current, self.ga_vsync || crtc.read_ga_hsync()];
        // The pixels go out `PIXEL_DELAY` after the CRTC's character, in the inks set now. HSYNC
        // and the GA's VSYNC black what goes out while they run, from `black_lead` pixels before
        // the CRTC's character on CRTC 0, 1 and 2 (CRTC Compendium 14.7.1).
        let black_delay = PIXEL_DELAY - crtc.black_lead();
        let mut out = [20; 16]; // black
        for (pixel, colour) in out.iter_mut().enumerate() {
            let at = 32 + pixel;
            if !self.black_history[(at - black_delay) / 16] {
                let at = at - PIXEL_DELAY;
                *colour = self.pen_colors[self.pen_history[at / 16][at % 16] as usize];
            }
        }
        screen.write(&out);
        screen.take_frame(video);
    }

    /// The pens (16: the border) of a character's pixels: border without DISPEN, its second half
    /// with the half border.
    fn with_border(mut pixels: [u8; 16], display: bool, half_border: bool) -> [u8; 16] {
        if !display {
            return [0x10; 16];
        }
        if half_border {
            pixels[8..].fill(0x10);
        }
        pixels
    }

    /// The pens of the 16 pixels of the two bytes the CRTC's character points at, and the bytes.
    fn character_pixels(
        &self,
        crtc: &impl crtc::CrtController,
        memory: &mut (impl MemRead + MemManage),
    ) -> ([u8; 16], [usize; 2]) {
        // Both bytes are decoded into one 16-pixel batch, so the screen only
        // does its gun arithmetic once per gate array step.
        let mut colors = [0; 16];
        memory.force_base_ram_read(true);
        let mut packed = [0; 2];
        for (offset, byte) in packed.iter_mut().enumerate() {
            *byte = memory.read_byte(crtc.read_address() + offset) as usize;
        }
        memory.force_base_ram_read(false);
        self.decode(self.current_screen_mode, packed, &mut colors);
        (colors, packed)
    }

    /// The two bytes of a microsecond as the pens of 16 pixels in `mode`.
    fn decode(&self, mode: u8, packed: [usize; 2], colors: &mut [u8; 16]) {
        for (offset, &packed) in packed.iter().enumerate() {
            let colors = &mut colors[offset * 8..][..8];
            match mode {
                0 => {
                    for (index, color) in colors.iter_mut().enumerate() {
                        *color = MODE0_PEN_LUT[packed][index / 4];
                    }
                }
                1 => {
                    for (index, color) in colors.iter_mut().enumerate() {
                        *color = MODE1_PEN_LUT[packed][index / 2];
                    }
                }
                2 => {
                    for (index, color) in colors.iter_mut().enumerate() {
                        *color = MODE2_PEN_LUT[packed][index];
                    }
                }
                // Mode 3 (not in the firmware): mode 0's wide pixels, with pens 0 to 3 only.
                _ => {
                    for (index, color) in colors.iter_mut().enumerate() {
                        *color = MODE0_PEN_LUT[packed][index / 4] & 0x03;
                    }
                }
            }
        }
    }
}

impl GateArray for Amstrad40007 {
    fn write_byte(&mut self, memory: &mut impl MemManage, _port: u16, value: u8) {
        // TODO: remove port parameter?
        let function = (value >> 6) & 0x03;

        match function {
            0 => {
                if value & 0x10 == 0 {
                    self.selected_pen = (value & 0x0f) as usize; // TODO: what if pen number exceeds max. number of pens for mode?
                } else {
                    self.selected_pen = 0x10; // select border
                }
                self.emit_debug_event(
                    GateArrayDebugEvent::PenSelected {
                        pen: self.selected_pen,
                    },
                    self.master_clock,
                );
            }
            1 => {
                log::trace!(
                    "Gate Array color select (pen {}): {:#04x} ({:#04x})",
                    self.selected_pen,
                    value,
                    value & 0x1f
                );
                let was = self.pen_colors[self.selected_pen];
                self.pen_colors[self.selected_pen] = value & 0x1f;
                self.emit_debug_event(
                    GateArrayDebugEvent::PenColorChanged {
                        pen: self.selected_pen,
                        is: value & 0x1f,
                        was,
                    },
                    self.master_clock,
                );
            }
            2 => {
                let new_mode = value & 0x03;
                let was = self
                    .requested_screen_mode
                    .unwrap_or(self.current_screen_mode);
                self.requested_screen_mode = Some(new_mode);

                // Emit requested event
                self.emit_debug_event(
                    GateArrayDebugEvent::ScreenModeChanged {
                        is: new_mode,
                        was,
                        applied: false,
                    },
                    self.master_clock,
                );

                let lower_rom_enabled = value & 0x04 == 0;
                let upper_rom_enabled = value & 0x08 == 0;

                memory.enable_lower_rom(lower_rom_enabled);
                memory.enable_upper_rom(upper_rom_enabled);

                self.emit_debug_event(
                    GateArrayDebugEvent::RomConfigChanged {
                        lower_rom_enabled,
                        upper_rom_enabled,
                    },
                    self.master_clock,
                );

                if value & 0x10 != 0 {
                    self.interrupt_counter = 0;
                    self.interrupt_pending = false;
                }
            }
            3 => {
                let bank = (value >> 3) & 0x07;
                let config = value & 0x07;
                memory.set_extended_ram_config(bank, config);
            }
            _ => {
                unreachable!();
            }
        }
    }

    fn acknowledge_interrupt(&mut self) {
        self.interrupt_counter &= 0x1f;
        self.interrupt_pending = false;
    }

    fn step(
        &mut self,
        crtc: &impl crtc::CrtController,
        memory: &mut (impl MemRead + MemManage),
        screen: &mut screen::Screen,
        video: &mut impl VideoSink,
        master_clock: MasterClockTick,
    ) -> bool {
        self.master_clock = master_clock;

        self.take_late_hsync(crtc);
        if self.update_interrupt_counter(crtc) {
            self.interrupt_pending = true;
        }
        self.update_hsync(crtc, screen);
        self.update_screen_mode(crtc);
        self.update_ga_vsync(crtc, screen);
        self.write_to_screen(crtc, memory, screen, video);

        self.hsync_active = crtc.read_ga_hsync();
        self.vsync_active = crtc.read_vertical_sync();

        self.interrupt_pending
    }
}

impl Snapshottable for Amstrad40007 {
    type View = GateArrayDebugView;

    fn debug_view(&self) -> Self::View {
        GateArrayDebugView {
            current_screen_mode: self.current_screen_mode,
            requested_screen_mode: self.requested_screen_mode,
            hsync_active: self.hsync_active,
            vsync_active: self.vsync_active,
            hsyncs_since_last_vsync: self.hsyncs_since_last_vsync,
            interrupt_counter: self.interrupt_counter,
            hold_interrupt: self.hold_interrupt,
            selected_pen: self.selected_pen,
            pen_colors: self.pen_colors.to_vec(),
        }
    }
}

impl Debuggable for Amstrad40007 {
    const SOURCE: DebugSource = DebugSource::GateArray;
    type Event = GateArrayDebugEvent;
}

#[derive(Serialize, Deserialize)]
pub enum AnyGateArray {
    Amstrad40007(Amstrad40007),
}

impl Default for AnyGateArray {
    fn default() -> Self {
        AnyGateArray::Amstrad40007(Amstrad40007::default())
    }
}

impl GateArray for AnyGateArray {
    fn write_byte(&mut self, memory: &mut impl MemManage, port: u16, value: u8) {
        match self {
            AnyGateArray::Amstrad40007(gate_array) => gate_array.write_byte(memory, port, value),
        }
    }

    fn acknowledge_interrupt(&mut self) {
        match self {
            AnyGateArray::Amstrad40007(gate_array) => gate_array.acknowledge_interrupt(),
        }
    }

    fn step(
        &mut self,
        crtc: &impl crtc::CrtController,
        memory: &mut (impl MemRead + MemManage),
        screen: &mut screen::Screen,
        video: &mut impl VideoSink,
        master_clock: MasterClockTick,
    ) -> bool {
        match self {
            AnyGateArray::Amstrad40007(gate_array) => {
                gate_array.step(crtc, memory, screen, video, master_clock)
            }
        }
    }
}

impl Snapshottable for AnyGateArray {
    type View = GateArrayDebugView;

    fn debug_view(&self) -> Self::View {
        match self {
            AnyGateArray::Amstrad40007(gate_array) => gate_array.debug_view(),
        }
    }
}

// Lookup tables for decoding packed pixel data into pen numbers.

const fn mode0_pen(b: u8) -> u8 {
    ((b & 0x80) >> 7) | ((b & 0x20) >> 3) | ((b & 0x08) >> 2) | ((b & 0x02) << 2)
}

const fn mode1_pen(b: u8) -> u8 {
    ((b & 0x80) >> 7) | ((b & 0x08) >> 2)
}

const MODE0_PEN_LUT: [[u8; 2]; 256] = {
    let mut t = [[0u8; 2]; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = [mode0_pen(i as u8), mode0_pen((i as u8) << 1)];
        i += 1;
    }
    t
};

const MODE1_PEN_LUT: [[u8; 4]; 256] = {
    let mut t = [[0u8; 4]; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        t[i] = [
            mode1_pen(b),
            mode1_pen(b << 1),
            mode1_pen(b << 2),
            mode1_pen(b << 3),
        ];
        i += 1;
    }
    t
};

const MODE2_PEN_LUT: [[u8; 8]; 256] = {
    let mut t = [[0u8; 8]; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        t[i] = [
            (b & 0x80) >> 7,
            (b & 0x40) >> 6,
            (b & 0x20) >> 5,
            (b & 0x10) >> 4,
            (b & 0x08) >> 3,
            (b & 0x04) >> 2,
            (b & 0x02) >> 1,
            b & 0x01,
        ];
        i += 1;
    }
    t
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::bus::crtc::{AnyCrtController, CrtController};
    use crate::system::bus::screen::Screen;
    use crate::system::memory::{MemWrite, Ram};

    struct NullVideo;

    impl VideoSink for NullVideo {
        fn draw_frame(&mut self, _buffer: &[u8]) {}
    }

    /// The mode shown after the first HSYNC (R2 = 46, R3 = 14) when mode 2 is written over mode 1
    /// `after` µs into that HSYNC (0: before it starts).
    fn mode_after_hsync(after: u8) -> u8 {
        let mut crtc = AnyCrtController::default();
        for (register, value) in [(0, 63), (1, 40), (2, 46), (3, 0x8e), (4, 38), (6, 25), (7, 30), (9, 7)] {
            crtc.write_byte(0xbc00, register);
            crtc.write_byte(0xbd00, value);
        }
        let mut gate_array = Amstrad40007 { current_screen_mode: 1, ..Default::default() };
        let mut memory = Ram::new(0x10000);
        let mut screen = Screen::default();
        let mut written = false;
        let mut hsync_seen = false;
        for _ in 0..64 * 3 {
            crtc.step(MasterClockTick::default());
            gate_array.step(&crtc, &mut memory, &mut screen, &mut NullVideo, MasterClockTick::default());
            if crtc.read_ga_hsync() {
                hsync_seen = true;
            }
            if !written && (after == 0 || (hsync_seen && gate_array.since_hsync == after)) {
                gate_array.write_byte(&mut memory, 0x7f00, 0x8c | 2);
                written = true;
            }
            if hsync_seen && gate_array.since_hsync == 20 {
                return gate_array.current_screen_mode;
            }
        }
        unreachable!("no HSYNC")
    }

    #[test]
    fn a_mode_written_up_to_the_hsync_gas_6th_microsecond_switches_that_line() {
        // CRTC Compendium 9.3.2: with R3 = 14 the HSYNC-GA lasts 6 µs; a write in any of them
        // still changes the mode after this HSYNC, a later one only after the next.
        for after in 0..=6 {
            assert_eq!(mode_after_hsync(after), 2, "written {after} µs into the HSYNC");
        }
        assert_eq!(mode_after_hsync(7), 1, "written 7 µs into the HSYNC");
    }

    #[test]
    fn an_hsync_started_by_r2_jit_counts_from_its_first_microsecond() {
        // CRTC Compendium 9.3.1, 9.3.4.1, 16.2.3: R2 written on C0 = R2 starts the HSYNC a quarter
        // µs late, in that microsecond; a 2 µs HSYNC started so still changes the mode. CRTC 0 and
        // 1 alike (14.7.1).
        for kind in [0, 1] {
            r2_jit_hsync_switches_the_mode(kind);
        }
    }

    #[test]
    fn a_mode_change_shows_within_the_character_the_gate_array_displays() {
        // CRTC Compendium 9.3.4.1: after an HSYNC of 2 µs the new mode starts at the 6th mode 2
        // pixel of the character going out (the 4th on CRTC 4): on CRTC 1 right where the display
        // comes back, on the others a pixel after it.
        for kind in [0, 1, 2, 4] {
            let mut crtc = AnyCrtController::default();
            crtc.set_type(kind);
            for (register, value) in [(0, 63), (1, 60), (2, 30), (3, 2), (4, 38), (6, 25), (7, 30), (9, 7)] {
                crtc.write_byte(0xbc00, register);
                crtc.write_byte(0xbd00, value);
            }
            let mut gate_array = Amstrad40007 { current_screen_mode: 1, ..Default::default() };
            let mut memory = Ram::new(0x10000);
            for address in 0..0x10000 {
                memory.write_byte(address, 0xaa);
            }
            let mut screen = Screen::default();
            let (mut old, mut new) = ([0; 16], [0; 16]);
            gate_array.decode(1, [0xaa, 0xaa], &mut old);
            gate_array.decode(2, [0xaa, 0xaa], &mut new);
            let from = crtc.mode_switch_pixel();
            // The mode is written on the 3rd line, inside the display.
            for step in 0..64 * 4 {
                if step == 64 * 2 {
                    gate_array.write_byte(&mut memory, 0x7f00, 0x8c | 2);
                }
                crtc.step(MasterClockTick::default());
                gate_array.step(&crtc, &mut memory, &mut screen, &mut NullVideo, MasterClockTick::default());
                if gate_array.mode_switch_from.is_some() {
                    // CRTC 2 keeps its border through the HSYNC (DISPEN off): nothing to show.
                    let [_, shown, next] = gate_array.pen_history;
                    if kind != 2 {
                        assert_eq!(shown[..from], old[..from], "CRTC {kind}: before the switch");
                        assert_eq!(shown[from..], new[from..], "CRTC {kind}: from the switch");
                    }
                    assert_eq!(next, new, "CRTC {kind}: the next character");
                    if kind == 1 {
                        assert_eq!(16 - crtc.black_lead(), from, "the display comes back on the switch");
                    }
                    break;
                }
            }
            assert_eq!(gate_array.current_screen_mode, 2, "CRTC {kind}");
        }
    }

    fn r2_jit_hsync_switches_the_mode(kind: u8) {
        let mut crtc = AnyCrtController::default();
        crtc.set_type(kind);
        for (register, value) in [(0, 63), (1, 40), (2, 46), (3, 2), (4, 38), (6, 25), (7, 30), (9, 7)] {
            crtc.write_byte(0xbc00, register);
            crtc.write_byte(0xbd00, value);
        }
        let mut gate_array = Amstrad40007 { current_screen_mode: 1, ..Default::default() };
        let mut memory = Ram::new(0x10000);
        let mut screen = Screen::default();
        // The HSYNC on R2 = 46 (C0 = 46) comes first; R2 = 9 is written on the next line's C0 = 9.
        let mut first = None;
        for step in 0..64 * 2 {
            crtc.step(MasterClockTick::default());
            gate_array.step(&crtc, &mut memory, &mut screen, &mut NullVideo, MasterClockTick::default());
            if first.is_none() && crtc.read_ga_hsync() {
                first = Some(step);
            }
            let Some(at) = first else { continue };
            if step == at + 5 {
                gate_array.write_byte(&mut memory, 0x7f00, 0x8c | 2);
            }
            if step == at + 27 {
                assert!(!crtc.read_ga_hsync());
                crtc.write_byte(0xbc00, 2);
                crtc.write_byte(0xbd00, 9);
                assert!(crtc.read_ga_hsync(), "R2 written on C0 = R2 starts the HSYNC");
            }
            if step == at + 30 {
                assert_eq!(gate_array.current_screen_mode, 2, "CRTC {kind}");
                return;
            }
        }
        unreachable!("no line");
    }
}
