pub mod bus;
pub mod clock;
pub mod cpu;
pub mod instruction;
pub mod memory;

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::debug::view::{CpuDebugView, MemoryDebugView, SystemDebugView};
use crate::debug::{Snapshottable, record_debug_events};
use crate::system::bus::BusDebugView;
use crate::system::clock::{MasterClock, MasterClockTick};
use crate::system::instruction::DecodedInstruction;
use crate::system::memory::RomSlot;
use crate::{AudioSink, VideoSink};

use bus::crtc::AnyCrtController;
use bus::gate_array::AnyGateArray;
use bus::{Bus, StandardBus};
use cpu::Cpu;
use instruction::{AlgorithmicDecoder, Decoder};
use memory::{AnyMemory, MemManage, MemRead, MemWrite, MemoryCpc6128, MemoryCpcX64};

#[derive(Default, Serialize, Deserialize)]
#[serde(bound(
    serialize = "C: Serialize, M: Serialize, B: Serialize",
    deserialize = "C: Deserialize<'de>, M: Deserialize<'de>, B: Deserialize<'de>"
))]
#[serde(rename_all = "camelCase")]
pub struct AmstradCpc<C, M, B>
where
    C: Cpu,
    M: MemRead + MemWrite + MemManage,
    B: Bus,
{
    cpu: C,
    memory: M,
    #[serde(flatten)]
    bus: B,
    master_clock: MasterClock,
    disk_drives: DiskDrives,
    last_instruction: Option<DecodedInstruction>,
}

impl<C, M, B> AmstradCpc<C, M, B>
where
    C: Cpu,
    M: MemRead + MemWrite + MemManage,
    B: Bus,
{
    /// The SSM codes (ScreenShot Management) the program asked for since the last call.
    pub fn take_ssm_codes(&mut self) -> Vec<u16> {
        self.cpu.take_ssm_codes()
    }

    pub fn emulate(&mut self, video: &mut impl VideoSink, audio: &mut impl AudioSink) -> u8 {
        // A port access happens late in its instruction: the machine runs on until then.
        let late_out = self.bus.crtc_late_out();
        let io_delay = self.cpu.io_delay(&self.memory, late_out);
        // An early write is a port access too: none without an I/O delay.
        let io_early = io_delay > 0 && self.cpu.io_early(&self.memory, late_out);
        let samples_early = self.cpu.samples_interrupt_early();
        let mut interrupt_line = false;
        let mut line_before_last = false;
        for _ in 0..io_delay {
            self.master_clock.step(16);
            line_before_last = interrupt_line;
            interrupt_line = self.bus.step(&mut self.memory, video, audio, self.master_clock.current());
        }
        self.bus.set_io_early(io_early);
        let (cycles, interrupt_acknowledged, executed_instruction) = self.cpu.fetch_and_execute(
            &mut self.memory,
            &mut self.bus,
            self.master_clock.current(),
        );
        self.bus.set_io_early(false);
        if executed_instruction.is_some() {
            self.last_instruction = executed_instruction;
        }

        // Master clock runs at 16MHz
        // CPU runs at 4MHz (master clock / 4)
        // cycles represents NOP time units, where 1 NOP = 4 CPU cycles = 16 master clock ticks
        // The Gate Array sees the acknowledge (M1 + IORQ) and clears R52's bit 5 at the end of
        // the acknowledge's 2nd microsecond, after it took an end of HSYNC in it: an R52 at 31 then
        // reaches 32 first and is cleared to 0. After an instruction that samples INT early the
        // acknowledge starts a microsecond sooner, within that instruction (Compendium 27.7.1).
        let mut acknowledge_in = if !interrupt_acknowledged {
            0
        } else if samples_early {
            1
        } else {
            2
        };

        for _ in io_delay.min(cycles)..cycles {
            self.master_clock.step(16);
            line_before_last = interrupt_line;
            interrupt_line =
                self.bus
                    .step(&mut self.memory, video, audio, self.master_clock.current());
            if acknowledge_in > 0 {
                acknowledge_in -= 1;
                if acknowledge_in == 0 {
                    self.bus.acknowledge_interrupt();
                    interrupt_line = false;
                }
            }
        }
        // An instruction that samples INT early in its last µs misses an INT the Gate Array raised
        // in that µs on CRTC 0, 1 and 2; an ASIC CRTC ends HSYNC early enough (Compendium 27.7.2).
        if self.cpu.samples_interrupt_early() && !late_out {
            interrupt_line = line_before_last;
        }
        self.cpu.set_interrupt_line(interrupt_line);

        cycles
    }

    pub fn set_key(&mut self, line: usize, bit: u8) {
        self.bus.set_key(line, bit);
    }

    pub fn unset_key(&mut self, line: usize, bit: u8) {
        self.bus.unset_key(line, bit);
    }

    pub fn load_disk(&mut self, drive: usize, rom: Vec<u8>, path: PathBuf) {
        // TODO: allow loading tapes as well
        self.bus.load_disk(drive, rom, path);
    }

    pub fn take_written_disk(&mut self, drive: usize) -> Option<Vec<u8>> {
        self.bus.take_written_disk(drive)
    }

    pub fn insert_tape(&mut self, pulses: Vec<u32>) {
        self.bus.insert_tape(pulses);
    }

    pub fn rewind_tape(&mut self) {
        self.bus.rewind_tape();
    }

    pub fn tape_progress(&self) -> Option<f32> {
        self.bus.tape_progress()
    }

    pub fn tape_motor_on(&self) -> bool {
        self.bus.tape_motor_on()
    }

    pub fn disk_drives(&self) -> DiskDrives {
        self.disk_drives
    }

    pub fn take_disk_activity(&mut self) -> bool {
        self.bus.take_disk_activity()
    }

    pub fn disk_motor_on(&self) -> bool {
        self.bus.disk_motor_on()
    }

    pub fn take_head_steps(&mut self) -> u32 {
        self.bus.take_head_steps()
    }

    pub fn peek(&self, address: u16) -> u8 {
        self.memory.read_ram_byte(address as usize)
    }

    pub fn poke(&mut self, address: u16, value: u8) {
        self.memory.write_byte(address as usize, value);
    }

    pub fn set_register8(&mut self, register: cpu::Register8, value: u8) {
        self.cpu.set_register8(register, value);
    }

    pub fn set_register16(&mut self, register: cpu::Register16, value: u16) {
        self.cpu.set_register16(register, value);
    }

    pub fn set_shadow_register16(&mut self, register: cpu::Register16, value: u16) {
        self.cpu.set_shadow_register16(register, value);
    }
}

impl<C, M, B> AmstradCpc<C, M, B>
where
    C: Cpu,
    M: MemRead + MemWrite + MemManage,
    B: Bus,
{
    pub fn disassemble(&self, start_address: u16, count: usize) -> Vec<DecodedInstruction> {
        let recording = record_debug_events(false);
        let mut decoder = AlgorithmicDecoder::default();
        let mut disassembly = Vec::with_capacity(count + 1);
        let mut address = start_address;
        if let Some(last_instruction) = &self.last_instruction {
            disassembly.push(last_instruction.clone());
        }
        for _ in 0..count {
            let (instruction, next_address) = decoder.decode(&self.memory, address as usize);
            let length = next_address - address as usize;
            disassembly.push(DecodedInstruction {
                address,
                instruction,
                length,
            });
            address = next_address as u16;
        }
        record_debug_events(recording);
        disassembly
    }
}

impl<C, M, B> Snapshottable for AmstradCpc<C, M, B>
where
    C: Cpu + Snapshottable<View = CpuDebugView>,
    M: MemRead + MemWrite + MemManage + Snapshottable<View = MemoryDebugView> + Default,
    B: Bus + Snapshottable<View = BusDebugView>,
{
    type View = SystemDebugView;

    fn debug_view(&self) -> Self::View {
        let recording = record_debug_events(false);
        let bus_debug_view = self.bus.debug_view();
        let debug_view = Self::View {
            master_clock: self.master_clock.current(),
            cpu: self.cpu.debug_view(),
            memory: self.memory.debug_view(),
            gate_array: bus_debug_view.gate_array,
            crtc: bus_debug_view.crtc,
            fdc: bus_debug_view.fdc,
        };
        record_debug_events(recording);

        debug_view
    }
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct SystemConfig {
    pub model: CpcModel,
    pub crtc: CrtcType,
    pub disk_drives: DiskDrives,
    pub roms: HashMap<RomSlot, Vec<u8>>,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CpcModel {
    Cpc464,
    Cpc664,
    Cpc6128,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrtcType {
    Type0,
    Type1,
    Type2,
    Type4,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DiskDrives {
    None,
    #[default]
    One,
    Two,
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            model: CpcModel::Cpc6128,
            crtc: CrtcType::Type0,
            disk_drives: DiskDrives::Two,
            roms: HashMap::new(),
        }
    }
}

impl std::fmt::Display for CpcModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CpcModel::Cpc464 => write!(f, "Amstrad CPC 464"),
            CpcModel::Cpc664 => write!(f, "Amstrad CPC 664"),
            CpcModel::Cpc6128 => write!(f, "Amstrad CPC 6128"),
        }
    }
}

impl std::fmt::Display for CrtcType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CrtcType::Type0 => write!(f, "Type 0 (HD6845S/UM6845)"),
            CrtcType::Type1 => write!(f, "Type 1 (UM6845R)"),
            CrtcType::Type2 => write!(f, "Type 2 (MC6845)"),
            CrtcType::Type4 => write!(f, "Type 4 (AMS40226)"),
        }
    }
}

impl std::fmt::Display for DiskDrives {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiskDrives::None => write!(f, "None"),
            DiskDrives::One => write!(f, "Drive A only"),
            DiskDrives::Two => write!(f, "Drives A and B"),
        }
    }
}

impl<C> From<SystemConfig> for AmstradCpc<C, AnyMemory, StandardBus<AnyCrtController, AnyGateArray>>
where
    C: Cpu + Default,
{
    fn from(config: SystemConfig) -> Self {
        let memory = match config.model {
            CpcModel::Cpc464 => AnyMemory::CpcX64(MemoryCpcX64::new(config.roms)),
            CpcModel::Cpc664 => AnyMemory::CpcX64(MemoryCpcX64::new(config.roms)),
            CpcModel::Cpc6128 => AnyMemory::Cpc6128(MemoryCpc6128::new(config.roms)),
        };

        let cpu = C::default();
        let bus = StandardBus::new(config.crtc, config.disk_drives);

        AmstradCpc {
            cpu,
            memory,
            bus,
            master_clock: MasterClock::default(),
            disk_drives: config.disk_drives,
            last_instruction: None,
        }
    }
}
