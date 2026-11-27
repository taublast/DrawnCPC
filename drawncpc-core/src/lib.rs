use std::{collections::HashMap, path::PathBuf};

use constants::KeyDefinition;
use debug::{Snapshottable, breakpoint::BreakpointManager, view::SystemDebugView};
use system::bus::{StandardBus, crtc::AnyCrtController, gate_array::AnyGateArray};
use system::cpu::{Register8, Register16, ZilogZ80};
use system::instruction::AlgorithmicDecoder;
use system::memory::AnyMemory;
use system::{AmstradCpc, SystemConfig};

use crate::system::DiskDrives;
use crate::system::instruction::DecodedInstruction;

pub mod constants;
pub mod debug;
pub mod system;

pub trait VideoSink {
    fn draw_frame(&mut self, buffer: &[u8]);
}

pub trait AudioSink {
    fn get_sample_rate(&self) -> Option<f32>;
    fn play_audio(&self);
    fn pause_audio(&self);
    fn add_sample(&self, sample: f32);
}

pub struct Driver {
    system: AmstradCpc<
        ZilogZ80<AlgorithmicDecoder>,
        AnyMemory,
        StandardBus<AnyCrtController, AnyGateArray>,
    >,
    keys: HashMap<&'static str, KeyDefinition>,
    breakpoint_manager: BreakpointManager,
    cached_debug_view: Option<SystemDebugView>,
}

impl Driver {
    pub fn new() -> Self {
        let keys = HashMap::from(constants::KEYS);
        Self {
            system: AmstradCpc::default(),
            keys,
            breakpoint_manager: BreakpointManager::default(),
            cached_debug_view: None,
        }
    }

    pub fn with_config(config: SystemConfig) -> Self {
        let keys = HashMap::from(constants::KEYS);
        Self {
            system: config.into(),
            keys,
            breakpoint_manager: BreakpointManager::default(),
            cached_debug_view: None,
        }
    }

    pub fn step(
        &mut self,
        usecs: usize,
        video: &mut impl VideoSink,
        audio: &mut impl AudioSink,
    ) -> bool {
        self.cached_debug_view = None;

        let mut elapsed_microseconds = 0;
        while elapsed_microseconds < usecs {
            // TODO: tie this to vsync instead of fixed value
            elapsed_microseconds += self.system.emulate(video, audio) as usize;

            self.breakpoint_manager.evaluate_breakpoints();
            if self.breakpoint_manager.any_triggered() {
                return true;
            }
        }
        false // No breakpoint hit
    }

    pub fn press_key(&mut self, key: &str) {
        if let Some(key_definition) = self.keys.get(key) {
            self.system.set_key(key_definition.line, key_definition.bit);
        }
    }

    pub fn release_key(&mut self, key: &str) {
        if let Some(key_definition) = self.keys.get(key) {
            self.system
                .unset_key(key_definition.line, key_definition.bit);
        }
    }

    pub fn disk_drives(&self) -> DiskDrives {
        self.system.disk_drives()
    }

    /// Whether the floppy disk controller processed a command since the last call, e.g. for a
    /// drive activity indicator polled once per frame.
    pub fn take_disk_activity(&mut self) -> bool {
        self.system.take_disk_activity()
    }

    /// Whether the disk drive motors are switched on, e.g. for a drive sound.
    pub fn disk_motor_on(&self) -> bool {
        self.system.disk_motor_on()
    }

    /// The disk drive head steps since the last call (a seek over 10 tracks is 10 steps), e.g.
    /// for a drive sound polled once per frame.
    pub fn take_head_steps(&mut self) -> u32 {
        self.system.take_head_steps()
    }

    /// The RAM byte at `address` as the CPU's bank configuration maps it, with no ROM over it:
    /// what a program in memory holds (a debugger's PEEK).
    pub fn peek(&self, address: u16) -> u8 {
        self.system.peek(address)
    }

    /// Writes `value` to RAM at `address` (a debugger's POKE).
    pub fn poke(&mut self, address: u16, value: u8) {
        self.system.poke(address, value);
        // The next debug view shows the new byte.
        self.cached_debug_view = None;
    }

    /// Sets an 8-bit register of the Z80 (a debugger's register edit; F holds the flags).
    pub fn set_register8(&mut self, register: Register8, value: u8) {
        self.system.set_register8(register, value);
        self.cached_debug_view = None;
    }

    /// Sets a 16-bit register pair of the Z80, PC and SP included.
    pub fn set_register16(&mut self, register: Register16, value: u16) {
        self.system.set_register16(register, value);
        self.cached_debug_view = None;
    }

    /// Sets AF', BC', DE' or HL', the Z80's shadow set.
    pub fn set_shadow_register16(&mut self, register: Register16, value: u16) {
        self.system.set_shadow_register16(register, value);
        self.cached_debug_view = None;
    }

    pub fn load_disk(&mut self, drive: usize, rom: Vec<u8>, path: PathBuf) {
        // TODO: Return result -> Err if slot unsuitable
        self.system.load_disk(drive, rom, path)
    }

    /// The disk in `drive` as a DSK image, when the CPC wrote to it (SAVE, a high score, a
    /// format) since the last call: for the frontend to keep.
    pub fn take_written_disk(&mut self, drive: usize) -> Option<Vec<u8>> {
        self.system.take_written_disk(drive)
    }

    /// Puts a tape image (.cdt / .tzx) in the deck, at its start. It plays whenever the CPC runs
    /// the tape motor, as if PLAY were pressed.
    pub fn insert_tape(&mut self, cdt: &[u8]) -> Result<(), String> {
        self.system.insert_tape(system::bus::tape::read_cdt(cdt)?);
        Ok(())
    }

    pub fn eject_tape(&mut self) {
        self.system.insert_tape(Vec::new());
    }

    pub fn rewind_tape(&mut self) {
        self.system.rewind_tape();
    }

    /// How far the tape has played (0 to 1); None with no tape in the deck.
    pub fn tape_progress(&self) -> Option<f32> {
        self.system.tape_progress()
    }

    /// Whether the CPC runs the tape motor: the tape is playing.
    pub fn tape_motor_on(&self) -> bool {
        self.system.tape_motor_on()
    }

    pub fn get_json_snapshot(&self) -> serde_json::Result<String> {
        serde_json::to_string(&self.system)
    }

    pub fn save_rom(&self) -> Vec<u8> {
        todo!()
    }

    pub fn load_snapshot(&self, _rom: Vec<u8>) {
        todo!()
    }

    pub fn save_snapshot(&self) -> Vec<u8> {
        todo!()
    }

    /// The SSM codes the program asked for since the last call: `ED ll ED hh` in its code, the
    /// ScreenShot Management standard of Shakerland's test programs (code `hhll`), for a test
    /// harness to take the screen at that moment.
    pub fn take_ssm_codes(&mut self) -> Vec<u16> {
        self.system.take_ssm_codes()
    }

    pub fn debug_view(&mut self) -> &SystemDebugView {
        if self.cached_debug_view.is_none() {
            self.cached_debug_view = Some(self.system.debug_view());
        }

        self.cached_debug_view.as_ref().unwrap()
    }

    pub fn disassemble(&self, start_address: u16, count: usize) -> Vec<DecodedInstruction> {
        self.system.disassemble(start_address, count)
    }

    pub fn breakpoint_manager(&mut self) -> &mut BreakpointManager {
        &mut self.breakpoint_manager
    }
}

impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}
