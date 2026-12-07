use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::debug::Snapshottable;
use crate::debug::view::{CrtcDebugView, FdcDebugView, GateArrayDebugView};
use crate::system::clock::MasterClockTick;
use crate::system::memory::{MemManage, MemRead};
use crate::system::{CrtcType, DiskDrives};
use crate::{AudioSink, VideoSink};

pub mod crtc;
pub mod fdc;
pub mod gate_array;
pub mod keyboard; // TODO: refactor to not use pub
mod ppi;
mod psg;
pub mod screen; // TODO: refactor to not use pub
pub mod tape;

use crtc::CrtController;
use fdc::FloppyDiskController;
use gate_array::GateArray;
use keyboard::Keyboard;
use ppi::PeripheralInterface;
use psg::SoundGenerator;
use screen::Screen;
use tape::TapeController;

pub struct BusDebugView {
    pub gate_array: GateArrayDebugView,
    pub crtc: CrtcDebugView,
    pub fdc: FdcDebugView,
}

pub trait Bus: Default {
    // TODO: replace by BusDevice
    fn read_byte(&mut self, port: u16) -> u8;
    fn write_byte(&mut self, memory: &mut impl MemManage, port: u16, value: u8);
    fn step(
        &mut self,
        memory: &mut (impl MemRead + MemManage),
        video: &mut impl VideoSink,
        audio: &mut impl AudioSink,
        master_clock: MasterClockTick,
    ) -> bool;
    fn acknowledge_interrupt(&mut self);
    fn set_key(&mut self, line: usize, bit: u8);
    fn unset_key(&mut self, line: usize, bit: u8);
    fn load_disk(&mut self, drive: usize, rom: Vec<u8>, path: PathBuf);
    /// The disk in `drive` as a DSK image, when the CPC wrote to it since the last call.
    fn take_written_disk(&mut self, _drive: usize) -> Option<Vec<u8>> {
        None
    }
    /// Puts a tape (its pulses, see `tape::read_cdt`) in the deck, at its start; an empty one
    /// takes the tape out.
    fn insert_tape(&mut self, _pulses: Vec<u32>) {}
    fn rewind_tape(&mut self) {}
    /// How far the tape has played (0 to 1); None with no tape in the deck.
    fn tape_progress(&self) -> Option<f32> {
        None
    }
    /// Whether the CPC runs the tape motor (the tape plays).
    fn tape_motor_on(&self) -> bool {
        false
    }
    /// The CRTC is an ASIC (types 3 and 4): it takes an OUT (C),r a microsecond later.
    fn crtc_late_out(&self) -> bool {
        false
    }
    /// The next port write lands early in its microsecond (see `Cpu::io_early`).
    fn set_io_early(&mut self, _early: bool) {}
    /// Whether the floppy disk controller processed a command since the last call.
    fn take_disk_activity(&mut self) -> bool {
        false
    }
    /// Whether the disk drive motors are switched on.
    fn disk_motor_on(&self) -> bool {
        false
    }
    /// The disk drive head steps since the last call.
    fn take_head_steps(&mut self) -> u32 {
        0
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandardBus<C, G>
where
    C: CrtController,
    G: GateArray,
{
    crtc: C,
    fdc: FloppyDiskController,
    gate_array: G,
    keyboard: Keyboard,
    ppi: PeripheralInterface,
    psg: SoundGenerator,
    screen: Screen,
    tape: TapeController,
    /// The port write under way is an early one (`Cpu::io_early`).
    #[serde(skip)]
    io_early: bool,
}

impl<C, G> StandardBus<C, G>
where
    C: CrtController,
    G: GateArray,
{
    pub fn new(crtc_type: CrtcType, disk_drives: DiskDrives) -> Self {
        let fdc = match disk_drives {
            DiskDrives::None => FloppyDiskController::new(0),
            DiskDrives::One => FloppyDiskController::new(1),
            DiskDrives::Two => FloppyDiskController::new(2),
        };

        let mut bus = Self {
            fdc,
            ..Default::default()
        };
        bus.crtc.set_type(match crtc_type {
            CrtcType::Type0 => 0,
            CrtcType::Type1 => 1,
            CrtcType::Type2 => 2,
            CrtcType::Type4 => 4,
        });
        bus
    }
}

impl<C, G> Bus for StandardBus<C, G>
where
    C: CrtController,
    G: GateArray,
{
    fn read_byte(&mut self, port: u16) -> u8 {
        match port {
            _ if port & 0x4000 == 0 => self.crtc.read_byte(port),
            _ if port & 0x0800 == 0 => self.ppi.read_byte(&self.crtc, &self.psg, &self.tape, port),
            0xfb7e | 0xfb7f => self.fdc.read_byte(port),
            // Nothing drives the data bus: it reads all ones, as on the CPC (programs probing
            // for expansion hardware read such ports).
            _ => {
                log::debug!("Read from unconnected port {port:#06X}");
                0xff
            }
        }
    }

    fn write_byte(&mut self, memory: &mut impl MemManage, port: u16, value: u8) {
        // TODO: do we need "value" or is it always the lower half of "port"?
        match port {
            _ if port & 0x8000 == 0 && port & 0x4000 != 0 => {
                self.gate_array.write_byte(memory, port, value)
            }
            _ if port & 0x4000 == 0 && self.io_early => self.crtc.write_byte_early(port, value),
            _ if port & 0x4000 == 0 => self.crtc.write_byte(port, value),
            _ if port & 0xdf00 == 0xdf00 => memory.select_upper_rom(value),
            _ if port & 0xef00 == 0xef00 => (), // printer port (unsupported)
            _ if port & 0x0800 == 0 => self.ppi.write_byte(
                &mut self.keyboard,
                &mut self.psg,
                &mut self.tape,
                port,
                value,
            ),
            0xfa7e | 0xfb7f => self.fdc.write_byte(port, value),
            0xf8ff => (), // peripheral soft reset (ignored)
            _ => {
                log::error!("Unhandled write to port {port:#06X}: {value:#010b}");
            }
        }
    }

    fn step(
        &mut self,
        memory: &mut (impl MemRead + MemManage),
        video: &mut impl VideoSink,
        audio: &mut impl AudioSink,
        master_clock: MasterClockTick,
    ) -> bool {
        self.fdc.step(master_clock);
        self.tape.step();
        self.psg.step(audio);
        // The CRTC and the Gate Array run on the chip in the socket, picked once a microsecond:
        // their many calls to it are then direct.
        struct Step<'a, G, M, V> {
            gate_array: &'a mut G,
            memory: &'a mut M,
            screen: &'a mut Screen,
            video: &'a mut V,
            master_clock: MasterClockTick,
        }
        impl<G: GateArray, M: MemRead + MemManage, V: VideoSink> crtc::ChipWork for Step<'_, G, M, V> {
            type Out = bool;
            fn run<C: CrtController>(self, crtc: &mut C) -> bool {
                crtc.step(self.master_clock);
                self.gate_array.step(crtc, self.memory, self.screen, self.video, self.master_clock)
            }
        }
        self.crtc.with_chip(Step {
            gate_array: &mut self.gate_array,
            memory,
            screen: &mut self.screen,
            video,
            master_clock,
        })
    }

    fn acknowledge_interrupt(&mut self) {
        self.gate_array.acknowledge_interrupt();
    }

    fn set_key(&mut self, line: usize, bit: u8) {
        self.keyboard.set_key(line, bit)
    }

    fn unset_key(&mut self, line: usize, bit: u8) {
        self.keyboard.unset_key(line, bit)
    }

    fn load_disk(&mut self, drive: usize, rom: Vec<u8>, path: PathBuf) {
        self.fdc.load_disk(drive, rom, path);
    }

    fn take_written_disk(&mut self, drive: usize) -> Option<Vec<u8>> {
        self.fdc.take_written_disk(drive)
    }

    fn insert_tape(&mut self, pulses: Vec<u32>) {
        self.tape.insert(pulses);
    }

    fn rewind_tape(&mut self) {
        self.tape.rewind();
    }

    fn tape_progress(&self) -> Option<f32> {
        self.tape.progress()
    }

    fn tape_motor_on(&self) -> bool {
        self.tape.motor_on()
    }

    fn crtc_late_out(&self) -> bool {
        self.crtc.late_out()
    }

    fn set_io_early(&mut self, early: bool) {
        self.io_early = early;
    }

    fn take_disk_activity(&mut self) -> bool {
        self.fdc.take_activity()
    }

    fn disk_motor_on(&self) -> bool {
        self.fdc.motors_on()
    }

    fn take_head_steps(&mut self) -> u32 {
        self.fdc.take_head_steps()
    }
}

impl<C, G> Snapshottable for StandardBus<C, G>
where
    C: CrtController + Snapshottable<View = CrtcDebugView>,
    G: GateArray + Snapshottable<View = GateArrayDebugView>,
{
    type View = BusDebugView;

    fn debug_view(&self) -> Self::View {
        BusDebugView {
            gate_array: self.gate_array.debug_view(),
            crtc: self.crtc.debug_view(),
            fdc: self.fdc.debug_view(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::bus::crtc::AnyCrtController;
    use crate::system::bus::gate_array::AnyGateArray;

    #[test]
    fn a_port_nothing_answers_reads_all_ones() {
        let mut bus = StandardBus::<AnyCrtController, AnyGateArray>::default();
        // A14 and A11 set, not the FDC's ports: no device of the CPC answers.
        assert_eq!(bus.read_byte(0xf8ff), 0xff);
        assert_eq!(bus.read_byte(0xfbee), 0xff);
    }
}
