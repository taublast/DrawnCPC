use std::fmt;

use serde::{Deserialize, Serialize};

use crate::debug::event::CpuDebugEvent;
use crate::debug::view::CpuDebugView;
use crate::debug::{DebugSource, Debuggable, Snapshottable};
use crate::system::MasterClockTick;
use crate::system::bus::Bus;
use crate::system::instruction::{
    DecodedInstruction, Decoder, Instruction, InterruptMode, JumpTest, Operand,
};
use crate::system::memory::{MemManage, MemRead, MemWrite};

#[allow(clippy::upper_case_acronyms)] // Registers are names as in the CPU manual
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Register8 {
    A,
    F,
    B,
    C,
    D,
    E,
    H,
    L,
    I,
    R,
    IXH,
    IXL,
    IYH,
    IYL,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Register16 {
    AF,
    BC,
    DE,
    HL,
    IX,
    IY,
    SP,
    PC,
}

#[derive(Clone, Serialize, Deserialize)]
struct RegisterFile {
    #[serde(rename = "registers")]
    data: Vec<u16>,
    master_clock: MasterClockTick,
}

impl RegisterFile {
    fn new() -> RegisterFile {
        RegisterFile {
            data: vec![0; 14],
            master_clock: MasterClockTick::default(),
        }
    }

    fn step(&mut self, master_clock: MasterClockTick) {
        self.master_clock = master_clock;
    }

    /// The refresh register counts every opcode fetch in its low 7 bits; bit 7 stays as loaded.
    /// Not a debug event: it changes on every instruction.
    fn count_refresh(&mut self, fetches: u8) {
        let r = self.data[9] & 0xff;
        let r = (r & 0x80) | ((r + fetches as u16) & 0x7f);
        self.data[9] = (self.data[9] & 0xff00) | r;
    }

    fn read_byte(&self, register: &Register8) -> u8 {
        let value = match register {
            Register8::A => self.data[0] >> 8,
            Register8::F => self.data[0] & 0xff,
            Register8::B => self.data[1] >> 8,
            Register8::C => self.data[1] & 0xff,
            Register8::D => self.data[2] >> 8,
            Register8::E => self.data[2] & 0xff,
            Register8::H => self.data[3] >> 8,
            Register8::L => self.data[3] & 0xff,
            Register8::I => self.data[8] & 0xff,
            Register8::R => self.data[9] & 0xff,
            Register8::IXH => self.data[10] >> 8,
            Register8::IXL => self.data[10] & 0xff,
            Register8::IYH => self.data[11] >> 8,
            Register8::IYL => self.data[11] & 0xff,
        };

        value as u8
    }

    fn write_byte(&mut self, register: &Register8, value: u8) {
        // TODO: add tests
        let value = value as u16;

        match register {
            Register8::A => {
                let was = self.data[0];
                self.data[0] = (value << 8) + (self.data[0] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::A,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::AF,
                        is: self.data[0],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::F => {
                let was = self.data[0];
                self.data[0] = (self.data[0] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::F,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::AF,
                        is: self.data[0],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::B => {
                let was = self.data[1];
                self.data[1] = (value << 8) + (self.data[1] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::B,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::BC,
                        is: self.data[1],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::C => {
                let was = self.data[1];
                self.data[1] = (self.data[1] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::C,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::BC,
                        is: self.data[1],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::D => {
                let was = self.data[2];
                self.data[2] = (value << 8) + (self.data[2] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::D,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::DE,
                        is: self.data[2],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::E => {
                let was = self.data[2];
                self.data[2] = (self.data[2] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::E,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::DE,
                        is: self.data[2],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::H => {
                let was = self.data[3];
                self.data[3] = (value << 8) + (self.data[3] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::H,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::HL,
                        is: self.data[3],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::L => {
                let was = self.data[3];
                self.data[3] = (self.data[3] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::L,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::HL,
                        is: self.data[3],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::I => {
                let was = self.data[8];
                self.data[8] = (self.data[8] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::I,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
            }
            Register8::R => {
                let was = self.data[9];
                self.data[9] = (self.data[9] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::R,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
            }
            Register8::IXH => {
                let was = self.data[10];
                self.data[10] = (value << 8) + (self.data[10] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::IXH,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IX,
                        is: self.data[10],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::IXL => {
                let was = self.data[10];
                self.data[10] = (self.data[10] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::IXL,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IX,
                        is: self.data[10],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::IYH => {
                let was = self.data[11];
                self.data[11] = (value << 8) + (self.data[11] & 0xff);
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::IYH,
                        is: value as u8,
                        was: (was >> 8) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IY,
                        is: self.data[11],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register8::IYL => {
                let was = self.data[11];
                self.data[11] = (self.data[11] & 0xff00) + value;
                self.emit_debug_event(
                    CpuDebugEvent::Register8Written {
                        register: Register8::IYL,
                        is: value as u8,
                        was: (was & 0xff) as u8,
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IY,
                        is: self.data[11],
                        was,
                    },
                    self.master_clock,
                );
            }
        }
    }

    fn read_word(&self, register: &Register16) -> u16 {
        match register {
            Register16::AF => self.data[0],
            Register16::BC => self.data[1],
            Register16::DE => self.data[2],
            Register16::HL => self.data[3],
            Register16::IX => self.data[10],
            Register16::IY => self.data[11],
            Register16::SP => self.data[12],
            Register16::PC => self.data[13],
        }
    }

    fn write_word(&mut self, register: &Register16, value: u16) {
        match register {
            Register16::AF => {
                let was = self.data[0];
                self.data[0] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::AF,
                        is: self.data[0],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::BC => {
                let was = self.data[1];
                self.data[1] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::BC,
                        is: self.data[1],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::DE => {
                let was = self.data[2];
                self.data[2] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::DE,
                        is: self.data[2],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::HL => {
                let was = self.data[3];
                self.data[3] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::HL,
                        is: self.data[3],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::IX => {
                let was = self.data[10];
                self.data[10] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IX,
                        is: self.data[10],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::IY => {
                let was = self.data[11];
                self.data[11] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::IY,
                        is: self.data[11],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::SP => {
                let was = self.data[12];
                self.data[12] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::SP,
                        is: self.data[12],
                        was,
                    },
                    self.master_clock,
                );
            }
            Register16::PC => {
                let was = self.data[13];
                self.data[13] = value;
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::PC,
                        is: self.data[13],
                        was,
                    },
                    self.master_clock,
                );
            }
        }
    }

    fn swap_word(&mut self, register: &Register16) {
        match register {
            Register16::AF => {
                self.data.swap(0, 4);
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::AF,
                        is: self.data[0],
                        was: self.data[4],
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::ShadowRegister16Written {
                        register: Register16::AF,
                        is: self.data[4],
                        was: self.data[0],
                    },
                    self.master_clock,
                );
            }
            Register16::BC => {
                self.data.swap(1, 5);
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::BC,
                        is: self.data[1],
                        was: self.data[5],
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::ShadowRegister16Written {
                        register: Register16::BC,
                        is: self.data[5],
                        was: self.data[1],
                    },
                    self.master_clock,
                );
            }
            Register16::DE => {
                self.data.swap(2, 6);
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::DE,
                        is: self.data[2],
                        was: self.data[6],
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::ShadowRegister16Written {
                        register: Register16::DE,
                        is: self.data[6],
                        was: self.data[2],
                    },
                    self.master_clock,
                );
            }
            Register16::HL => {
                self.data.swap(3, 7);
                self.emit_debug_event(
                    CpuDebugEvent::Register16Written {
                        register: Register16::HL,
                        is: self.data[3],
                        was: self.data[7],
                    },
                    self.master_clock,
                );
                self.emit_debug_event(
                    CpuDebugEvent::ShadowRegister16Written {
                        register: Register16::HL,
                        is: self.data[7],
                        was: self.data[3],
                    },
                    self.master_clock,
                );
            }
            _ => unreachable!(),
        }
    }
}

impl fmt::Display for RegisterFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AF: {:#06X}    ", self.data[0])?;
        writeln!(f, "AF': {:#06X}", self.data[4])?;
        write!(f, "BC: {:#06X}    ", self.data[1])?;
        writeln!(f, "BC': {:#06X}", self.data[5])?;
        write!(f, "DE: {:#06X}    ", self.data[2])?;
        writeln!(f, "DE': {:#06X}", self.data[6])?;
        write!(f, "HL: {:#06X}    ", self.data[3])?;
        writeln!(f, "HL': {:#06X}", self.data[7])?;
        writeln!(f, " I: {:#04X}", self.data[8] & 0xff)?;
        writeln!(f, " R: {:#04X}", self.data[9] & 0xff)?;
        writeln!(f, "IX: {:#06X}", self.data[10])?;
        writeln!(f, "IY: {:#06X}", self.data[11])?;
        writeln!(f, "SP: {:#06X}", self.data[12])?;
        writeln!(f, "PC: {:#06X}", self.data[13])
    }
}

struct RegisterFileDebugView {
    pub register_a: u8,
    pub register_f: u8,
    pub register_b: u8,
    pub register_c: u8,
    pub register_d: u8,
    pub register_e: u8,
    pub register_h: u8,
    pub register_l: u8,
    pub shadow_register_a: u8,
    pub shadow_register_f: u8,
    pub shadow_register_b: u8,
    pub shadow_register_c: u8,
    pub shadow_register_d: u8,
    pub shadow_register_e: u8,
    pub shadow_register_h: u8,
    pub shadow_register_l: u8,
    pub register_i: u8,
    pub register_r: u8,
    pub register_ixh: u8,
    pub register_ixl: u8,
    pub register_iyh: u8,
    pub register_iyl: u8,
    pub register_sp: u16,
    pub register_pc: u16,
}

impl Snapshottable for RegisterFile {
    type View = RegisterFileDebugView;

    fn debug_view(&self) -> Self::View {
        let mut registers = self.clone();
        let register_a = registers.read_byte(&Register8::A);
        let register_f = registers.read_byte(&Register8::F);
        let register_b = registers.read_byte(&Register8::B);
        let register_c = registers.read_byte(&Register8::C);
        let register_d = registers.read_byte(&Register8::D);
        let register_e = registers.read_byte(&Register8::E);
        let register_h = registers.read_byte(&Register8::H);
        let register_l = registers.read_byte(&Register8::L);
        registers.swap_word(&Register16::AF);
        registers.swap_word(&Register16::BC);
        registers.swap_word(&Register16::DE);
        registers.swap_word(&Register16::HL);
        let shadow_register_a = registers.read_byte(&Register8::A);
        let shadow_register_f = registers.read_byte(&Register8::F);
        let shadow_register_b = registers.read_byte(&Register8::B);
        let shadow_register_c = registers.read_byte(&Register8::C);
        let shadow_register_d = registers.read_byte(&Register8::D);
        let shadow_register_e = registers.read_byte(&Register8::E);
        let shadow_register_h = registers.read_byte(&Register8::H);
        let shadow_register_l = registers.read_byte(&Register8::L);
        let register_i = registers.read_byte(&Register8::I);
        let register_r = registers.read_byte(&Register8::R);
        let register_ixh = registers.read_byte(&Register8::IXH);
        let register_ixl = registers.read_byte(&Register8::IXL);
        let register_iyh = registers.read_byte(&Register8::IYH);
        let register_iyl = registers.read_byte(&Register8::IYL);
        let register_sp = registers.read_word(&Register16::SP);
        let register_pc = registers.read_word(&Register16::PC);

        Self::View {
            register_a,
            register_f,
            register_b,
            register_c,
            register_d,
            register_e,
            register_h,
            register_l,
            shadow_register_a,
            shadow_register_f,
            shadow_register_b,
            shadow_register_c,
            shadow_register_d,
            shadow_register_e,
            shadow_register_h,
            shadow_register_l,
            register_i,
            register_r,
            register_ixh,
            register_ixl,
            register_iyh,
            register_iyl,
            register_sp,
            register_pc,
        }
    }
}

impl Debuggable for RegisterFile {
    const SOURCE: DebugSource = DebugSource::Cpu;
    type Event = CpuDebugEvent;
}

enum Flag {
    Carry,
    AddSubtract,
    ParityOverflow, // even parity makes this true
    HalfCarry,
    Zero,
    Sign, // negative values make this true
}

impl Flag {
    fn mask(&self) -> u8 {
        match self {
            Flag::Carry => 1 << 0,
            Flag::AddSubtract => 1 << 1,
            Flag::ParityOverflow => 1 << 2,
            Flag::HalfCarry => 1 << 4,
            Flag::Zero => 1 << 6,
            Flag::Sign => 1 << 7,
        }
    }
}

pub trait Cpu: Default {
    fn fetch_and_execute(
        &mut self,
        memory: &mut (impl MemRead + MemWrite + MemManage),
        bus: &mut impl Bus,
        master_clock: MasterClockTick,
    ) -> (u8, bool, Option<DecodedInstruction>);
    fn request_interrupt(&mut self);
    /// The level of the INT line: the Gate Array holds it high until the CPU acknowledges the
    /// interrupt, or until a program clears the request.
    fn set_interrupt_line(&mut self, high: bool);
    /// The instruction just run looked at the INT line early in its last microsecond (DEC rr,
    /// LDI, ...): on a CPC with a CRTC 0, 1 or 2 the Gate Array raises INT at the end of HSYNC
    /// too late in that microsecond for it to be seen (CRTC Compendium 27.7.2).
    fn samples_interrupt_early(&self) -> bool {
        false
    }
    /// The NOPs the next instruction runs before its port read or write happens: on the CPC an
    /// OUT (C),r writes in its fourth NOP, an IN r,(C) reads at its end. 0 when the next step is
    /// no port access (or an interrupt is taken first). `crtc_late_out`: the CRTC is an ASIC
    /// (types 3 and 4), which takes an OUT (C),r one microsecond later.
    fn io_delay(&self, _memory: &impl MemRead, _crtc_late_out: bool) -> u8 {
        0
    }

    /// The next instruction is an OUTI (OUTD, OTIR, OTDR) to the CRTC of a CPC with a CRTC 0, 1
    /// or 2: its write lands early in its 5th µs, before the CRTC's compares of that character
    /// (CRTC Compendium 14.5.4).
    fn io_early(&self, _memory: &impl MemRead, _crtc_late_out: bool) -> bool {
        false
    }

    /// Sets an 8-bit register (a debugger's register edit).
    fn set_register8(&mut self, register: Register8, value: u8);

    /// Sets a 16-bit register pair, PC and SP included (a debugger's register edit).
    fn set_register16(&mut self, register: Register16, value: u16);

    /// Sets a pair of the shadow set: AF', BC', DE' or HL' (a debugger's register edit).
    fn set_shadow_register16(&mut self, register: Register16, value: u16);
    /// The SSM codes (ScreenShot Management, see `ZilogZ80::ssm_codes`) met since the last call.
    fn take_ssm_codes(&mut self) -> Vec<u16> {
        Vec::new()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZilogZ80<D>
where
    D: Decoder,
{
    #[serde(flatten)]
    registers: RegisterFile,
    decoder: D, // TODO: make this private
    iff1: bool,
    iff2: bool,
    halted: bool,
    interrupt_mode: InterruptMode,
    enable_interrupt: bool,
    irq_received: bool,
    /// Set by EI and prefix-like bytes: no interrupt is taken right after them.
    #[serde(default)]
    interrupt_shadow: bool,
    /// The last instruction ends with an internal cycle the interrupt acknowledge overlaps: the
    /// interrupt then takes 4 NOPs instead of 5.
    #[serde(default)]
    quick_interrupt: bool,
    master_clock: MasterClockTick,
    /// SSM (ScreenShot Management, a test programs' standard from Shakerland): `ED ll ED hh`, two
    /// opcodes the Z80 does not use one after the other, asks an emulator for a screenshot coded
    /// `hhll`. The low byte waits here for the next instruction; any other instruction drops it.
    #[serde(skip)]
    ssm_low: Option<u8>,
    #[serde(skip)]
    ssm_codes: Vec<u16>,
    /// MEMPTR (WZ), the internal address register (see `flags.rs`).
    #[serde(default)]
    memptr: u16,
    /// Q: the F the last instruction left when it changed the flags, else 0 (SCF and CCF read it).
    #[serde(default)]
    q: u8,
    /// The byte the last IN r,(C) read (IN (C) keeps only its flags).
    #[serde(default)]
    last_in: u8,
}

impl<D> Default for ZilogZ80<D>
where
    D: Decoder,
{
    fn default() -> Self {
        Self::new(0)
    }
}

impl<D> ZilogZ80<D>
where
    D: Decoder,
{
    pub fn new(initial_pc: u16) -> Self {
        let mut registers = RegisterFile::new();
        registers.write_word(&Register16::PC, initial_pc);

        let mut cpu = Self {
            registers,
            iff1: false,
            iff2: false,
            halted: false,
            decoder: D::default(),
            interrupt_mode: InterruptMode::default(),
            interrupt_shadow: false,
            quick_interrupt: false,
            enable_interrupt: false,
            irq_received: false,
            master_clock: MasterClockTick::default(),
            ssm_low: None,
            ssm_codes: Vec::new(),
            memptr: 0,
            q: 0,
            last_in: 0,
        };

        cpu.reset();

        cpu
    }

    fn reset(&mut self) {
        // TODO: implement reset
    }

    fn check_flag(&self, flag: Flag) -> bool {
        // TODO: move this from CPU to register file
        let flags = self.registers.read_byte(&Register8::F);

        flags & flag.mask() != 0
    }

    fn set_flag(&mut self, flag: Flag, value: bool) {
        // TODO: move this from CPU to register file
        let old_flags = self.registers.read_byte(&Register8::F);

        let new_flags = if value {
            old_flags | flag.mask()
        } else {
            old_flags & (!flag.mask()) // TODO: add tests
        };

        self.registers.write_byte(&Register8::F, new_flags);
    }

    fn check_jump(&self, jump_test: &JumpTest) -> bool {
        match jump_test {
            JumpTest::Unconditional => true,
            JumpTest::NonZero => !self.check_flag(Flag::Zero),
            JumpTest::Zero => self.check_flag(Flag::Zero),
            JumpTest::NoCarry => !self.check_flag(Flag::Carry),
            JumpTest::Carry => self.check_flag(Flag::Carry),
            JumpTest::ParityOdd => !self.check_flag(Flag::ParityOverflow),
            JumpTest::ParityEven => self.check_flag(Flag::ParityOverflow),
            JumpTest::SignPositive => !self.check_flag(Flag::Sign),
            JumpTest::SignNegative => self.check_flag(Flag::Sign),
        }
    }

    fn load_byte(&self, memory: &impl MemRead, operand: &Operand) -> u8 {
        match operand {
            Operand::Immediate8(value) => *value,
            Operand::Register8(register) => self.registers.read_byte(register),
            Operand::Direct8(_) => unimplemented!(),
            Operand::Direct16(address) => memory.read_byte(*address as usize),
            Operand::RegisterIndirect(register) => {
                let address = self.registers.read_word(register);
                memory.read_byte(address as usize)
            }
            Operand::Indexed(register, displacement) => {
                let address = self.registers.read_word(register);
                memory.read_byte((address as i64 + *displacement as i64) as usize)
            }
            _ => unreachable!(),
        }
    }

    fn store_byte(&mut self, memory: &mut impl MemWrite, operand: &Operand, value: u8) {
        match operand {
            Operand::Register8(register) => self.registers.write_byte(register, value),
            Operand::Direct8(_) => unimplemented!(),
            Operand::Direct16(address) => memory.write_byte(*address as usize, value),
            Operand::RegisterIndirect(register) => {
                let address = self.registers.read_word(register);
                memory.write_byte(address as usize, value)
            }
            Operand::Indexed(register, displacement) => {
                let address = self.registers.read_word(register);
                memory.write_byte((address as i64 + *displacement as i64) as usize, value)
            }
            _ => unreachable!(),
        }
    }

    fn load_word(&self, memory: &impl MemRead, operand: &Operand) -> u16 {
        match operand {
            Operand::Immediate16(value) => *value,
            Operand::Register16(register) => self.registers.read_word(register),
            Operand::Direct16(address) => memory.read_word(*address as usize),
            Operand::RegisterIndirect(register) => {
                let address = self.registers.read_word(register);
                memory.read_word(address as usize)
            }
            Operand::Indexed(register, displacement) => {
                let address = self.registers.read_word(register);
                memory.read_word((address as i64 + *displacement as i64) as usize)
            }
            _ => unreachable!(),
        }
    }

    fn store_word(&mut self, memory: &mut impl MemWrite, operand: &Operand, value: u16) {
        match operand {
            Operand::Register16(register) => self.registers.write_word(register, value),
            Operand::Direct16(address) => memory.write_word(*address as usize, value),
            Operand::RegisterIndirect(register) => {
                let address = self.registers.read_word(register);
                memory.write_word(address as usize, value)
            }
            Operand::Indexed(register, displacement) => {
                let address = self.registers.read_word(register);
                memory.write_word((address as i64 + *displacement as i64) as usize, value)
            }
            _ => unreachable!(),
        }
    }

    fn handle_interrupt(&mut self, memory: &mut (impl MemRead + MemWrite + MemManage)) -> bool {
        if self.irq_received && self.iff1 {
            // TODO: allow non-maskable interrupts (they are not used in the CPC)?
            self.halted = false;
            self.irq_received = false;
            // Taking an interrupt disables interrupts: the handler enables them again with EI.
            self.iff1 = false;
            self.iff2 = false;

            log::trace!("Handling interrupt");
            // The acknowledge is an opcode fetch too.
            self.registers.count_refresh(1);
            self.emit_debug_event(
                CpuDebugEvent::CallFetched { interrupt: true },
                self.master_clock,
            );
            let old_pc = self.registers.read_word(&Register16::PC); // PC has already been set to next instruction
            let new_sp = self.registers.read_word(&Register16::SP).wrapping_sub(2);
            self.registers.write_word(&Register16::SP, new_sp);
            memory.write_word(new_sp as usize, old_pc);

            // Nothing drives the data bus during the CPC's interrupt acknowledge: it reads 0xFF.
            let target = match self.interrupt_mode {
                // Mode 0 executes the instruction on the bus: 0xFF is RST 38h, as in mode 1.
                InterruptMode::Mode0 | InterruptMode::Mode1 => 0x0038,
                // Mode 2 jumps through the vector table: I is the high byte, the bus the low one.
                InterruptMode::Mode2 => {
                    let vector = ((self.registers.read_byte(&Register8::I) as u16) << 8) | 0xff;
                    memory.read_word(vector as usize)
                }
            };
            self.registers.write_word(&Register16::PC, target);
            // As for RST and CALL, MEMPTR takes the address jumped to.
            self.memptr = target;

            // timing_in_nops += 4; // + Instruction::Rst(_).timing()

            true
        } else {
            false
        }
    }
}

impl<D> Cpu for ZilogZ80<D>
where
    D: Decoder,
{
    fn fetch_and_execute(
        &mut self,
        memory: &mut (impl MemRead + MemWrite + MemManage),
        bus: &mut impl Bus,
        master_clock: MasterClockTick,
    ) -> (u8, bool, Option<DecodedInstruction>) {
        self.master_clock = master_clock;
        self.registers.step(self.master_clock);

        // The Z80 looks at its INT line at the end of each instruction: an interrupt raised while
        // the previous instruction ran is taken now, before the next one (not after it).
        let quick = std::mem::replace(&mut self.quick_interrupt, false);
        if !std::mem::replace(&mut self.interrupt_shadow, false) && self.handle_interrupt(memory) {
            // The acknowledge and the RST: 5 NOPs on the CPC; the jump through IM 2's vector table, 7.
            let nops = if matches!(self.interrupt_mode, InterruptMode::Mode2) { 7 } else { 5 };
            return (if quick { nops - 1 } else { nops }, true, None);
        }

        if self.halted {
            // HALT runs NOPs: one fetch each.
            self.registers.count_refresh(1);
            return (1, false, None);
        }

        if self.enable_interrupt {
            self.iff1 = true;
            self.iff2 = true;
            self.enable_interrupt = false;
        }

        let mut prevent_interrupt = false;

        let pc = self.registers.read_word(&Register16::PC);

        crate::debug::memory_map::fetching(true);
        let (instruction, next_address) = self.decoder.decode(memory, pc as usize);
        crate::debug::memory_map::fetching(false);
        self.registers.count_refresh(self.decoder.opcode_fetches());

        log::trace!("{:#06X}: {}", pc, instruction);

        let mut timing_in_nops = instruction.timing();
        let before = self.before();

        // An unused ED opcode: half of an SSM request, or its second half.
        match &instruction {
            Instruction::Defw(Operand::Immediate16(word)) if word & 0xff == 0xed => {
                let opcode = (word >> 8) as u8;
                match self.ssm_low.take() {
                    Some(low) => self.ssm_codes.push(u16::from_le_bytes([low, opcode])),
                    None => self.ssm_low = Some(opcode),
                }
            }
            _ => self.ssm_low = None,
        }

        match &instruction {
            Instruction::Adc(destination, source) => {
                match destination {
                    Operand::Register8(Register8::A) => {
                        let left = self.load_byte(memory, destination);
                        let right = self.load_byte(memory, source);
                        let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                        let (value, carry1) = right.overflowing_add(carry_value);
                        let (value, carry2) = left.overflowing_add(value);
                        let overflow =
                            (left & 0x80) == (right & 0x80) && (right & 0x80) != (value & 0x80);
                        self.store_byte(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i8) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(
                            Flag::HalfCarry,
                            (((left & 0xf) + (right & 0xf) + carry_value) & 0x10) != 0,
                        );
                        self.set_flag(Flag::ParityOverflow, overflow);
                        self.set_flag(Flag::AddSubtract, false);
                        self.set_flag(Flag::Carry, carry1 || carry2);
                    }
                    Operand::Register16(Register16::HL) => {
                        let left = self.load_word(memory, destination);
                        let right = self.load_word(memory, source);
                        let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                        let (value, carry1) = right.overflowing_add(carry_value);
                        let (value, carry2) = left.overflowing_add(value);
                        let overflow = (left & 0x8000) == (right & 0x8000)
                            && (right & 0x8000) != (value & 0x8000);
                        self.store_word(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i16) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(
                            Flag::HalfCarry,
                            (((left & 0xfff) + (right & 0xfff) + carry_value) & 0x1000) != 0,
                        );
                        self.set_flag(Flag::ParityOverflow, overflow);
                        self.set_flag(Flag::AddSubtract, false);
                        self.set_flag(Flag::Carry, carry1 || carry2);
                    }
                    _ => unreachable!(),
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Add(destination, source) => {
                match destination {
                    Operand::Register8(Register8::A) => {
                        // ALUOP / checked
                        let left = self.load_byte(memory, destination);
                        let right = self.load_byte(memory, source);
                        let (value, carry) = left.overflowing_add(right);
                        let (_, overflow) = (left as i8).overflowing_add(right as i8);
                        self.store_byte(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i8) < 0); // TODO: make this reusable?
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(
                            Flag::HalfCarry,
                            (((left & 0xf) + (right & 0xf)) & 0x10) != 0,
                        );
                        self.set_flag(Flag::ParityOverflow, overflow);
                        self.set_flag(Flag::AddSubtract, false);
                        self.set_flag(Flag::Carry, carry);
                    }
                    _ => {
                        let left = self.load_word(memory, destination);
                        let right = self.load_word(memory, source);
                        let (value, carry) = left.overflowing_add(right);
                        self.store_word(memory, destination, value);

                        self.set_flag(
                            Flag::HalfCarry,
                            (((left & 0xfff) + (right & 0xfff)) & 0x1000) != 0,
                        );
                        self.set_flag(Flag::AddSubtract, false);
                        self.set_flag(Flag::Carry, carry);
                    }
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::And(operand) => {
                let value = self.load_byte(memory, operand);

                let result = self.registers.read_byte(&Register8::A) & value;
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::Sign, (result as i8) < 0);
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, true);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Bit(Operand::Bit(bit), operand) => {
                let value = self.load_byte(memory, operand);

                self.set_flag(Flag::Zero, (value & (1 << bit)) == 0);
                self.set_flag(Flag::HalfCarry, true);
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Bit(_, _) => {
                unreachable!();
            }
            Instruction::Call(jump_test, Operand::Immediate16(address)) => {
                self.emit_debug_event(
                    CpuDebugEvent::CallFetched { interrupt: false },
                    self.master_clock,
                );
                // A conditional CALL takes 5 NOPs when it calls, 3 when it does not, whatever
                // its condition.
                let conditional = !matches!(jump_test, JumpTest::Unconditional);
                if self.check_jump(jump_test) {
                    let new_sp = self.registers.read_word(&Register16::SP) - 2;
                    self.registers.write_word(&Register16::SP, new_sp);
                    memory.write_word(new_sp as usize, next_address as u16);
                    self.registers.write_word(&Register16::PC, *address);
                    if conditional {
                        timing_in_nops = 5;
                    }
                } else {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 3;
                }
            }
            Instruction::Call(_, _) => {
                unreachable!();
            }
            Instruction::Ccf => {
                let carry = self.check_flag(Flag::Carry);

                self.set_flag(Flag::HalfCarry, carry);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, !carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Cp(operand) => {
                // ALUOP / checked
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, operand);
                let (value, carry) = left.overflowing_sub(right);
                let (_, overflow) = (left as i8).overflowing_sub(right as i8);

                self.set_flag(Flag::Sign, (value as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, overflow);
                self.set_flag(Flag::AddSubtract, true);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Cpd => {
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let value = left.wrapping_sub(right);

                let source = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, source);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, true);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Cpdr => {
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let value = left.wrapping_sub(right);

                let source = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, source);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, true);

                if counter == 0 || value == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 4; // the last round takes as long as CPI / CPD
                }
            }
            Instruction::Cpi => {
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let value = left.wrapping_sub(right);

                let source = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, source);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, true);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Cpir => {
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let value = left.wrapping_sub(right);

                let source = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, source);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, true);

                if counter == 0 || value == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 4; // the last round takes as long as CPI / CPD
                }
            }
            Instruction::Cpl => {
                let value = self.registers.read_byte(&Register8::A);
                self.registers.write_byte(&Register8::A, !value);

                self.set_flag(Flag::HalfCarry, true);
                self.set_flag(Flag::AddSubtract, true);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Daa => {
                let mut value = self.registers.read_byte(&Register8::A);
                let mut half_carry = self.check_flag(Flag::HalfCarry);
                let mut carry = self.check_flag(Flag::Carry);
                let mut correction = 0;

                if (value & 0xf) > 0x9 || half_carry {
                    half_carry = half_carry && (value & 0xf) < 0x6;
                    correction += 0x6;
                }

                if value > 0x99 || carry {
                    correction += 0x60;
                    carry = true;
                }

                // TODO: verify overflow behavior and add tests
                if self.check_flag(Flag::AddSubtract) {
                    half_carry = half_carry && (value & 0xf) < 0x6;
                    value = value.wrapping_sub(correction);
                } else {
                    half_carry = (value & 0xf) > 0x9;
                    value = value.wrapping_add(correction);
                }

                self.registers.write_byte(&Register8::A, value);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, half_carry);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Dec(destination) => {
                match destination {
                    Operand::Register16(register) => {
                        let value = self.registers.read_word(register);
                        self.registers.write_word(register, value.wrapping_sub(1));
                    }
                    _ => {
                        let old_value = self.load_byte(memory, destination);
                        self.set_flag(Flag::ParityOverflow, old_value == 0x80);
                        let (value, _) = old_value.overflowing_sub(1);
                        self.store_byte(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i8) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(Flag::HalfCarry, (old_value & 0xf) < 1);
                        self.set_flag(Flag::AddSubtract, true);
                    }
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Defb(_operand) => {
                prevent_interrupt = true;
                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Defw(_operand) => {
                // TODO: disable interrupts??? or not???
                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Di => {
                self.iff1 = false;
                self.iff2 = false;

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Djnz(target) => {
                let value = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, value);

                if value != 0 {
                    let address = match target {
                        Operand::Immediate16(address) => address,
                        _ => {
                            unimplemented!();
                        }
                    };
                    self.registers.write_word(&Register16::PC, *address);
                    timing_in_nops = 4;
                } else {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                }
            }
            Instruction::Ei => {
                self.enable_interrupt = true;

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Ex(left, right) => {
                match (left, right) {
                    (Operand::Register16(Register16::AF), Operand::Register16(Register16::AF)) => {
                        // TODO: test if this match arm works with references
                        self.registers.swap_word(&Register16::AF);
                    }
                    (left, right) => {
                        let left_value = self.load_word(memory, left);
                        let right_value = self.load_word(memory, right);

                        self.store_word(memory, left, right_value);
                        self.store_word(memory, right, left_value);
                    }
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Exx => {
                self.registers.swap_word(&Register16::BC);
                self.registers.swap_word(&Register16::DE);
                self.registers.swap_word(&Register16::HL);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Halt => {
                self.halted = true;

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Im(mode) => {
                self.interrupt_mode = *mode;

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::In(Operand::Register8(Register8::A), Operand::Direct8(port_low)) => {
                let port_high = self.registers.read_byte(&Register8::A);
                let port = (port_high as u16) << 8 | (*port_low as u16);

                let value = bus.read_byte(port);
                self.registers.write_byte(&Register8::A, value);

                // TODO: do we need to set flags?

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::In(destination, Operand::RegisterIndirect(Register16::BC)) => {
                // TODO: make this a special case of the other IN instruction above?
                let port = self.registers.read_word(&Register16::BC);

                let value = bus.read_byte(port);
                self.last_in = value;
                // ED 70, IN (C) (decoded with (HL) in the register's place): only the flags
                // change, as on the Z80.
                if let Operand::Register8(destination) = destination {
                    self.registers.write_byte(destination, value);
                }

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::In(_, _) => {
                unreachable!();
            }
            Instruction::Inc(destination) => {
                match destination {
                    Operand::Register16(register) => {
                        let value = self.registers.read_word(register);
                        self.registers.write_word(register, value.wrapping_add(1));
                    }
                    _ => {
                        let old_value = self.load_byte(memory, destination);
                        self.set_flag(Flag::ParityOverflow, old_value == 0x7f);
                        let (value, _) = old_value.overflowing_add(1);
                        self.store_byte(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i8) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(Flag::HalfCarry, (((old_value & 0xf) + 1) & 0x10) != 0);
                        self.set_flag(Flag::AddSubtract, false);
                    }
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Ind => {
                let address = self.registers.read_word(&Register16::BC);

                let value = bus.read_byte(address);
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::HL), value);

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Indr => {
                let address = self.registers.read_word(&Register16::BC);

                let value = bus.read_byte(address);
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::HL), value);

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Ini => {
                let address = self.registers.read_word(&Register16::BC);

                let value = bus.read_byte(address);
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::HL), value);

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Inir => {
                let address = self.registers.read_word(&Register16::BC);

                let value = bus.read_byte(address);
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::HL), value);

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Jp(jump_test, target) => {
                if self.check_jump(jump_test) {
                    let address = match target {
                        Operand::RegisterIndirect(register) => {
                            self.registers.read_word(register) // special case for JP (HL) and friends
                        }
                        _ => self.load_word(memory, target),
                    };

                    self.registers.write_word(&Register16::PC, address);
                } else {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                }
            }
            Instruction::Jr(jump_test, target) => {
                if self.check_jump(jump_test) {
                    let address = match target {
                        Operand::Immediate16(address) => address,
                        _ => {
                            unimplemented!();
                        }
                    };
                    self.registers.write_word(&Register16::PC, *address);
                } else {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 2;
                }
            }
            Instruction::Ld(destination, source) => {
                match (&destination, &source) {
                    (Operand::Register16(_), _) => {
                        let value = self.load_word(memory, source);
                        self.store_word(memory, destination, value);
                    }
                    (_, Operand::Register16(_)) => {
                        let value = self.load_word(memory, source);
                        self.store_word(memory, destination, value);
                    }
                    _ => {
                        // TODO: store iff2 in parity flag if instruction is ld a,i or ld a,r
                        let value = self.load_byte(memory, source);
                        self.store_byte(memory, destination, value);
                    }
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::LdDirect16(destination, source) => {
                let value = self.load_word(memory, source);
                self.store_word(memory, destination, value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Ldd => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::DE), value);

                let address = self.registers.read_word(&Register16::DE).wrapping_sub(1);
                self.registers.write_word(&Register16::DE, address);

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Lddr => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::DE), value);

                let address = self.registers.read_word(&Register16::DE).wrapping_sub(1);
                self.registers.write_word(&Register16::DE, address);

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, false);

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Ldi => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::DE), value);

                let address = self.registers.read_word(&Register16::DE).wrapping_add(1);
                self.registers.write_word(&Register16::DE, address);

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Ldir => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                self.store_byte(memory, &Operand::RegisterIndirect(Register16::DE), value);

                let address = self.registers.read_word(&Register16::DE).wrapping_add(1);
                self.registers.write_word(&Register16::DE, address);

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_word(&Register16::BC).wrapping_sub(1);
                self.registers.write_word(&Register16::BC, counter);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, counter != 0);
                self.set_flag(Flag::AddSubtract, false);

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Neg => {
                let right = self.registers.read_byte(&Register8::A);
                let (value, carry) = (0_u8).overflowing_sub(right);
                let (_, overflow) = (0_i8).overflowing_sub(right as i8);
                self.registers.write_byte(&Register8::A, value);

                self.set_flag(Flag::Sign, (value as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, 0 < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, overflow);
                self.set_flag(Flag::AddSubtract, true);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Nop => {
                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Or(operand) => {
                let value = self.load_byte(memory, operand);

                let result = self.registers.read_byte(&Register8::A) | value;
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Out(Operand::Direct8(port_low), Operand::Register8(Register8::A)) => {
                let value = self.registers.read_byte(&Register8::A);
                let address = ((value as u16) << 8) + *port_low as u16;
                bus.write_byte(memory, address, value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Out(Operand::RegisterIndirect(port), Operand::Register8(source)) => {
                let address = self.registers.read_word(port);
                let value = self.registers.read_byte(source);
                bus.write_byte(memory, address, value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Out(Operand::RegisterIndirect(port), Operand::Immediate8(value)) => {
                // TODO: make this a special case of the other OUT instruction above
                let address = self.registers.read_word(port);
                bus.write_byte(memory, address, *value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Out(_, _) => {
                unreachable!();
            }
            Instruction::Outd => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                let address = self.registers.read_word(&Register16::BC);

                bus.write_byte(memory, address, value);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Outi => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                let address = self.registers.read_word(&Register16::BC);

                bus.write_byte(memory, address, value);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Otdr => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));

                let address = self.registers.read_word(&Register16::HL).wrapping_sub(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                let address = self.registers.read_word(&Register16::BC);

                bus.write_byte(memory, address, value);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Otir => {
                let value = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));

                let address = self.registers.read_word(&Register16::HL).wrapping_add(1);
                self.registers.write_word(&Register16::HL, address);

                let counter = self.registers.read_byte(&Register8::B).wrapping_sub(1);
                self.registers.write_byte(&Register8::B, counter);

                let address = self.registers.read_word(&Register16::BC);

                bus.write_byte(memory, address, value);

                self.set_flag(Flag::Zero, counter == 0);
                self.set_flag(Flag::AddSubtract, true);
                // TODO: parity, sign, half carry flags (according to http://www.z80.info/z80sflag.htm)

                if counter == 0 {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 5; // not having to adjust the PC saves time
                }
            }
            Instruction::Pop(Operand::Register16(destination)) => {
                let old_sp = self.registers.read_word(&Register16::SP);
                self.registers.write_word(&Register16::SP, old_sp + 2);
                self.registers
                    .write_word(destination, memory.read_word(old_sp as usize));
                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Pop(_) => {
                unreachable!();
            }
            Instruction::Push(Operand::Register16(source)) => {
                let new_sp = self.registers.read_word(&Register16::SP) - 2;
                self.registers.write_word(&Register16::SP, new_sp);
                memory.write_word(new_sp as usize, self.registers.read_word(source));
                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Push(_) => {
                unreachable!();
            }
            Instruction::Res(destination, Operand::Bit(bit), operand) => {
                let value = self.load_byte(memory, operand) & (!(1 << bit));
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Res(_, _, _) => {
                unreachable!();
            }
            Instruction::Ret(jump_test) => {
                self.emit_debug_event(
                    CpuDebugEvent::ReturnFetched { interrupt: false },
                    self.master_clock,
                );
                // A conditional RET takes 4 NOPs when it returns, 2 when it does not.
                let conditional = !matches!(jump_test, JumpTest::Unconditional);
                if self.check_jump(jump_test) {
                    let old_sp = self.registers.read_word(&Register16::SP);
                    self.registers.write_word(&Register16::SP, old_sp + 2);
                    self.registers
                        .write_word(&Register16::PC, memory.read_word(old_sp as usize));
                    if conditional {
                        timing_in_nops = 4;
                    }
                } else {
                    self.registers
                        .write_word(&Register16::PC, next_address as u16);
                    timing_in_nops = 2;
                }
            }
            Instruction::Reti => {
                self.emit_debug_event(
                    CpuDebugEvent::ReturnFetched { interrupt: true },
                    self.master_clock,
                );
                let old_sp = self.registers.read_word(&Register16::SP);
                self.registers.write_word(&Register16::SP, old_sp + 2);
                self.registers
                    .write_word(&Register16::PC, memory.read_word(old_sp as usize));
            }
            Instruction::Retn => {
                self.emit_debug_event(
                    CpuDebugEvent::ReturnFetched { interrupt: true },
                    self.master_clock,
                );
                self.iff1 = self.iff2;
                let old_sp = self.registers.read_word(&Register16::SP);
                self.registers.write_word(&Register16::SP, old_sp + 2);
                self.registers
                    .write_word(&Register16::PC, memory.read_word(old_sp as usize));
            }
            Instruction::Rl(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                let carry = (value >> 7) != 0;
                let value = (value.rotate_left(1) & 0xfe) | carry_value;
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rla => {
                let value = self.registers.read_byte(&Register8::A);
                let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                let carry = (value >> 7) != 0;
                let result = (value.rotate_left(1) & 0xfe) | carry_value;
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rlc(destination, operand) => {
                let value = self.load_byte(memory, operand).rotate_left(1);
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, (value & 1) != 0);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rlca => {
                let value = self.registers.read_byte(&Register8::A);
                let result = value.rotate_left(1);
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, (result & 1) != 0);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rr(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                let carry = (value & 1) != 0;
                let value = (value.rotate_right(1) & 0x7f) | (carry_value << 7);
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rra => {
                let value = self.registers.read_byte(&Register8::A);
                let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                let carry = (value & 1) != 0;
                let result = (value.rotate_right(1) & 0x7f) | (carry_value << 7);
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rrc(destination, operand) => {
                let value = self.load_byte(memory, operand).rotate_right(1);
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.set_flag(Flag::Sign, (value as i8) < 0);
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (value.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, (value & 0x80) != 0);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rrca => {
                let value = self.registers.read_byte(&Register8::A);
                let result = value.rotate_right(1);
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, (result & 0x80) != 0);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rld => {
                let accumulator = self.registers.read_byte(&Register8::A);
                let memory_hl = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let new_accumulator = (accumulator & 0xf0) | (memory_hl >> 4);
                self.registers.write_byte(&Register8::A, new_accumulator);
                let new_memory_hl = (memory_hl << 4) | (accumulator & 0xf);
                self.store_byte(
                    memory,
                    &Operand::RegisterIndirect(Register16::HL),
                    new_memory_hl,
                );

                self.set_flag(Flag::Sign, (new_accumulator as i8) < 0);
                self.set_flag(Flag::Zero, new_accumulator == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(
                    Flag::ParityOverflow,
                    (new_accumulator.count_ones() & 1) == 0,
                );
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rrd => {
                let accumulator = self.registers.read_byte(&Register8::A);
                let memory_hl = self.load_byte(memory, &Operand::RegisterIndirect(Register16::HL));
                let new_accumulator = (accumulator & 0xf0) | (memory_hl & 0xf);
                self.registers.write_byte(&Register8::A, new_accumulator);
                let new_memory_hl = ((accumulator & 0xf) << 4) | (memory_hl >> 4);
                self.store_byte(
                    memory,
                    &Operand::RegisterIndirect(Register16::HL),
                    new_memory_hl,
                );

                self.set_flag(Flag::Sign, (new_accumulator as i8) < 0);
                self.set_flag(Flag::Zero, new_accumulator == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(
                    Flag::ParityOverflow,
                    (new_accumulator.count_ones() & 1) == 0,
                );
                self.set_flag(Flag::AddSubtract, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Rst(target) => {
                let new_sp = self.registers.read_word(&Register16::SP) - 2;
                self.registers.write_word(&Register16::SP, new_sp);
                memory.write_word(new_sp as usize, next_address as u16);
                let address_lower = self.load_byte(memory, target);

                self.registers
                    .write_word(&Register16::PC, address_lower as u16);
            }
            Instruction::Sbc(destination, source) => {
                match destination {
                    Operand::Register8(Register8::A) => {
                        let left = self.load_byte(memory, destination);
                        let right = self.load_byte(memory, source);
                        let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                        let (value, carry1) = right.overflowing_add(carry_value);
                        let (value, carry2) = left.overflowing_sub(value);
                        let overflow =
                            (left & 0x80) != (right & 0x80) && (right & 0x80) == (value & 0x80);
                        self.store_byte(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i8) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf) + carry_value);
                        self.set_flag(Flag::ParityOverflow, overflow);
                        self.set_flag(Flag::AddSubtract, true);
                        self.set_flag(Flag::Carry, carry1 || carry2);
                    }
                    Operand::Register16(Register16::HL) => {
                        let left = self.load_word(memory, destination);
                        let right = self.load_word(memory, source);
                        let carry_value = if self.check_flag(Flag::Carry) { 1 } else { 0 };
                        let (value, carry1) = right.overflowing_add(carry_value);
                        let (value, carry2) = left.overflowing_sub(value);
                        let overflow = (left & 0x8000) != (right & 0x8000)
                            && (right & 0x8000) == (value & 0x8000);
                        self.store_word(memory, destination, value);

                        self.set_flag(Flag::Sign, (value as i16) < 0);
                        self.set_flag(Flag::Zero, value == 0);
                        self.set_flag(
                            Flag::HalfCarry,
                            (left & 0xfff) < (right & 0xfff) + carry_value,
                        );
                        self.set_flag(Flag::ParityOverflow, overflow);
                        self.set_flag(Flag::AddSubtract, true);
                        self.set_flag(Flag::Carry, carry1 || carry2);
                    }
                    _ => unreachable!(),
                }

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Scf => {
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, true);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Set(destination, Operand::Bit(bit), operand) => {
                let value = self.load_byte(memory, operand) | (1 << bit);
                self.store_byte(memory, destination, value); // copy for undocumented instructions
                self.store_byte(memory, operand, value);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Set(_, _, _) => {
                unreachable!();
            }
            Instruction::Sla(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let carry = (value >> 7) != 0;
                let result = value << 1;
                self.store_byte(memory, destination, result); // copy for undocumented instructions
                self.store_byte(memory, operand, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Sll(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let carry = (value >> 7) != 0;
                let result = (value << 1) | 1;
                self.store_byte(memory, destination, result); // copy for undocumented instructions
                self.store_byte(memory, operand, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Sra(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let sign = value & 0x80;
                let carry = (value & 1) != 0;
                let result = sign | (value >> 1);
                self.store_byte(memory, destination, result); // copy for undocumented instructions
                self.store_byte(memory, operand, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Srl(destination, operand) => {
                let value = self.load_byte(memory, operand);
                let carry = (value & 1) != 0;
                let result = value >> 1;
                self.store_byte(memory, destination, result); // copy for undocumented instructions
                self.store_byte(memory, operand, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Sub(operand) => {
                // ALUOP / checked
                let left = self.registers.read_byte(&Register8::A);
                let right = self.load_byte(memory, operand);
                let (value, carry) = left.overflowing_sub(right);
                let (_, overflow) = (left as i8).overflowing_sub(right as i8);
                self.registers.write_byte(&Register8::A, value);

                self.set_flag(Flag::Sign, (value as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, value == 0);
                self.set_flag(Flag::HalfCarry, (left & 0xf) < (right & 0xf));
                self.set_flag(Flag::ParityOverflow, overflow);
                self.set_flag(Flag::AddSubtract, true);
                self.set_flag(Flag::Carry, carry);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
            Instruction::Xor(operand) => {
                let value = self.load_byte(memory, operand);

                let result = self.registers.read_byte(&Register8::A) ^ value;
                self.registers.write_byte(&Register8::A, result);

                self.set_flag(Flag::Sign, (result as i8) < 0); // TODO: make this reusable?
                self.set_flag(Flag::Zero, result == 0);
                self.set_flag(Flag::HalfCarry, false);
                self.set_flag(Flag::ParityOverflow, (result.count_ones() & 1) == 0);
                self.set_flag(Flag::AddSubtract, false);
                self.set_flag(Flag::Carry, false);

                self.registers
                    .write_word(&Register16::PC, next_address as u16);
            }
        }

        self.complete(&instruction, &before, memory);

        let decoded_instruction = DecodedInstruction {
            address: pc,
            instruction,
            length: next_address - pc as usize,
        };

        // EI takes effect after the instruction that follows it.
        self.interrupt_shadow = prevent_interrupt || self.enable_interrupt;
        self.quick_interrupt = match &decoded_instruction.instruction {
            Instruction::Inc(Operand::Register16(_)) | Instruction::Dec(Operand::Register16(_)) => {
                true
            }
            Instruction::Ex(Operand::RegisterIndirect(Register16::SP), _) => true,
            Instruction::Ld(Operand::Register16(Register16::SP), Operand::Register16(_)) => true,
            Instruction::Ld(
                Operand::Register8(Register8::A),
                Operand::Register8(Register8::I | Register8::R),
            )
            | Instruction::Ld(
                Operand::Register8(Register8::I | Register8::R),
                Operand::Register8(Register8::A),
            ) => true,
            Instruction::Ldi | Instruction::Ldd | Instruction::Ldir | Instruction::Lddr => true,
            // Repeating (6 NOPs), not the last round.
            Instruction::Cpir | Instruction::Cpdr => timing_in_nops == 6,
            // A conditional RET that does not return.
            Instruction::Ret(jump_test) => {
                !matches!(jump_test, JumpTest::Unconditional) && timing_in_nops == 2
            }
            _ => false,
        };

        (timing_in_nops, false, Some(decoded_instruction))
    }

    fn request_interrupt(&mut self) {
        self.irq_received = true;
    }

    fn set_interrupt_line(&mut self, high: bool) {
        self.irq_received = high;
    }

    fn samples_interrupt_early(&self) -> bool {
        self.quick_interrupt
    }

    fn io_delay(&self, memory: &impl MemRead, crtc_late_out: bool) -> u8 {
        if self.halted || (!self.interrupt_shadow && self.irq_received && self.iff1) {
            return 0;
        }
        let pc = self.registers.read_word(&Register16::PC) as usize;
        match memory.read_byte(pc) {
            // OUT (n),A: its I/O cycle runs in the 3rd µs, as OUT (C),r's (CRTC Compendium 4.4.4).
            0xD3 => 3,
            0xDB => 3, // IN A,(n) reads at its end
            0xED => match memory.read_byte((pc + 1) & 0xFFFF) {
                op @ 0x40..=0x7F if op & 0x07 == 0x00 => 4, // IN r,(C): at its end
                // OUT (C),r: in its fourth NOP; an ASIC CRTC misses the 3rd µs and takes it on
                // the 4th (CRTC Compendium 4.4.3).
                op @ 0x40..=0x7F if op & 0x07 == 0x01 => {
                    let to_crtc = self.registers.read_byte(&Register8::B) & 0x40 == 0;
                    if crtc_late_out && to_crtc { 4 } else { 3 }
                }
                // INI, IND, INIR, INDR: the port is read in the 4th µs (CRTC Compendium 21.3.4).
                0xA2 | 0xAA | 0xB2 | 0xBA => 4,
                // OUTI, OUTD, OTIR, OTDR: in the fifth (CRTC Compendium 4.4.3). On CRTC 0, 1 and
                // 2 the write comes at the start of that µs: it is made before the 5th µs runs
                // and lands in the middle of the CRTC's step (`io_early`). An ASIC CRTC takes it
                // after its step.
                0xA3 | 0xAB | 0xB3 | 0xBB => {
                    if self.io_early(memory, crtc_late_out) { 4 } else { 5 }
                }
                _ => 0,
            },
            _ => 0,
        }
    }

    fn io_early(&self, memory: &impl MemRead, crtc_late_out: bool) -> bool {
        if crtc_late_out || self.halted || (!self.interrupt_shadow && self.irq_received && self.iff1) {
            return false;
        }
        let pc = self.registers.read_word(&Register16::PC) as usize;
        // B drops before the OUTI's port write.
        let port_high = self.registers.read_byte(&Register8::B).wrapping_sub(1);
        memory.read_byte(pc) == 0xED
            && matches!(memory.read_byte((pc + 1) & 0xFFFF), 0xA3 | 0xAB | 0xB3 | 0xBB)
            && port_high & 0x40 == 0
    }

    fn set_register8(&mut self, register: Register8, value: u8) {
        self.registers.write_byte(&register, value);
    }

    fn set_register16(&mut self, register: Register16, value: u16) {
        self.registers.write_word(&register, value);
    }

    fn set_shadow_register16(&mut self, register: Register16, value: u16) {
        self.registers.swap_word(&register);
        self.registers.write_word(&register, value);
        self.registers.swap_word(&register);
    }

    fn take_ssm_codes(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.ssm_codes)
    }
}

impl<D> Snapshottable for ZilogZ80<D>
where
    D: Decoder,
{
    type View = CpuDebugView;

    fn debug_view(&self) -> Self::View {
        let registers = self.registers.debug_view();
        let iff1 = self.iff1;
        let iff2 = self.iff2;
        let halted = self.halted;
        let interrupt_mode = self.interrupt_mode;
        let enable_interrupt = self.enable_interrupt;
        let irq_received = self.irq_received;

        Self::View {
            register_a: registers.register_a,
            register_f: registers.register_f,
            register_b: registers.register_b,
            register_c: registers.register_c,
            register_d: registers.register_d,
            register_e: registers.register_e,
            register_h: registers.register_h,
            register_l: registers.register_l,
            shadow_register_a: registers.shadow_register_a,
            shadow_register_f: registers.shadow_register_f,
            shadow_register_b: registers.shadow_register_b,
            shadow_register_c: registers.shadow_register_c,
            shadow_register_d: registers.shadow_register_d,
            shadow_register_e: registers.shadow_register_e,
            shadow_register_h: registers.shadow_register_h,
            shadow_register_l: registers.shadow_register_l,
            register_i: registers.register_i,
            register_r: registers.register_r,
            register_ixh: registers.register_ixh,
            register_ixl: registers.register_ixl,
            register_iyh: registers.register_iyh,
            register_iyl: registers.register_iyl,
            register_sp: registers.register_sp,
            register_pc: registers.register_pc,
            iff1,
            iff2,
            halted,
            interrupt_mode,
            enable_interrupt,
            irq_received,
        }
    }
}

impl<D> Debuggable for ZilogZ80<D>
where
    D: Decoder,
{
    const SOURCE: DebugSource = DebugSource::Cpu;
    type Event = CpuDebugEvent;
}

mod flags;

#[cfg(test)]
mod z80_suites;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{
        AudioSink, VideoSink,
        debug::{DebugSource, EventSubscription, event::DebugEvent, record_debug_events},
        system::{
            bus::Bus,
            clock::MasterClock,
            instruction::{AlgorithmicDecoder, Instruction, JumpTest, Operand, TestDecoder},
            memory::{MemManage, Ram, TestMemory},
        },
    };

    use super::*;

    // helper structs

    struct ZexHarness {
        cpu: ZilogZ80<AlgorithmicDecoder>,
        memory: Ram,
        bus: BlackHole,
        master_clock: MasterClock,
    }

    #[test]
    fn the_refresh_register_counts_opcode_fetches() {
        // NOP, NOP, RLC A (CB), LD IX,0 (DD), LD A,R (ED): 1 + 1 + 2 + 2 + 2 fetches, LD A,R
        // reading R after its own two.
        let program = [0x00, 0x00, 0xcb, 0x07, 0xdd, 0x21, 0x00, 0x00, 0xed, 0x5f];
        let mut memory = Ram::from_bytes(0x10000, &program, 0x100);
        let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(0x100);
        let mut bus = BlackHole::new();
        let master_clock = MasterClock::default();
        for _ in 0..5 {
            cpu.fetch_and_execute(&mut memory, &mut bus, master_clock.current());
        }
        assert_eq!(cpu.registers.read_byte(&Register8::A), 8);
        // Bit 7 stays: R loaded with &FF counts &80, &81 ...
        cpu.registers.write_byte(&Register8::R, 0xff);
        cpu.registers.count_refresh(2);
        assert_eq!(cpu.registers.read_byte(&Register8::R), 0x81);
    }

    /// CRTC Compendium 4.4.3: the CRTC takes an OUT (C),r on its 3rd µs (4th on the ASIC types
    /// 3 and 4) and an OUTI on its 5th on every type.
    #[test]
    fn port_writes_reach_the_crtc_on_the_compendium_microsecond() {
        // OUT (C),A; OUTI; OUT (n),A.
        let memory = Ram::from_bytes(0x10000, &[0xed, 0x79, 0xed, 0xa3, 0xd3, 0x00], 0x100);
        let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(0x100);
        cpu.registers.write_byte(&Register8::B, 0xbd);
        assert_eq!(cpu.io_delay(&memory, false), 3);
        assert_eq!(cpu.io_delay(&memory, true), 4);
        // The Gate Array (&7Fxx) is no CRTC.
        cpu.registers.write_byte(&Register8::B, 0x7f);
        assert_eq!(cpu.io_delay(&memory, true), 3);
        cpu.registers.write_word(&Register16::PC, 0x102);
        assert_eq!(cpu.io_delay(&memory, false), 5);
        assert_eq!(cpu.io_delay(&memory, true), 5);
        // An OUTI to the CRTC (B drops to &BD first): made before its 5th µs on CRTC 0, 1 and 2,
        // landing early in it (Compendium 14.5.4); after it on an ASIC CRTC.
        cpu.registers.write_byte(&Register8::B, 0xbe);
        assert_eq!((cpu.io_delay(&memory, false), cpu.io_early(&memory, false)), (4, true));
        assert_eq!((cpu.io_delay(&memory, true), cpu.io_early(&memory, true)), (5, false));
        // OUT (n),A writes in the same µs as OUT (C),r (Shaker A9: the Gate Array's ink changes
        // from both line up).
        cpu.registers.write_word(&Register16::PC, 0x104);
        assert_eq!(cpu.io_delay(&memory, false), 3);
    }

    #[test]
    fn a_debugger_sets_registers_and_the_shadow_set() {
        let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(0);
        cpu.set_register8(Register8::A, 0x12);
        cpu.set_register16(Register16::HL, 0x4000);
        cpu.set_register16(Register16::PC, 0x8000);
        cpu.set_shadow_register16(Register16::BC, 0x7f89);
        assert_eq!(cpu.registers.read_byte(&Register8::A), 0x12);
        assert_eq!(cpu.registers.read_word(&Register16::HL), 0x4000);
        assert_eq!(cpu.registers.read_word(&Register16::PC), 0x8000);
        // The main BC untouched, the shadow one set.
        assert_eq!(cpu.registers.read_word(&Register16::BC), 0);
        cpu.registers.swap_word(&Register16::BC);
        assert_eq!(cpu.registers.read_word(&Register16::BC), 0x7f89);
    }

    impl ZexHarness {
        pub fn new(rom: &[u8]) -> ZexHarness {
            let mut memory = Ram::from_bytes(0x10000, rom, 0x100);
            memory.write_byte(0x0005, 0xc9); // patch with RET instruction
            memory.write_word(0x0006, 0xe400); // patch with initial SP

            ZexHarness {
                cpu: ZilogZ80::new(0x100),
                memory,
                bus: BlackHole::new(),
                master_clock: MasterClock::default(),
            }
        }

        pub fn emulate(&mut self) -> usize {
            record_debug_events(false);
            let mut output = String::new();

            let start = std::time::Instant::now();
            let mut total_cycles = 0;

            loop {
                match self.cpu.registers.read_word(&Register16::PC) {
                    0x0000 => break,
                    0x0005 => {
                        match self.cpu.registers.read_byte(&Register8::C) {
                            2 => {
                                print!("{}", self.cpu.registers.read_byte(&Register8::E) as char);
                                output.push(self.cpu.registers.read_byte(&Register8::E) as char);
                            }
                            9 => {
                                let mut address =
                                    self.cpu.registers.read_word(&Register16::DE) as usize;
                                loop {
                                    let character = self.memory.read_byte(address) as char;
                                    if character == '$' {
                                        break;
                                    } else {
                                        print!("{character}");
                                        output.push(character);
                                    }
                                    address += 1;
                                }
                            }
                            _ => unreachable!(),
                        }
                        let (cycles, _, _) = self.cpu.fetch_and_execute(
                            &mut self.memory,
                            &mut self.bus,
                            self.master_clock.current(),
                        );
                        total_cycles += cycles as usize;
                        self.master_clock.step(cycles as u64);
                    }
                    _ => {
                        let (cycles, _, _) = self.cpu.fetch_and_execute(
                            &mut self.memory,
                            &mut self.bus,
                            self.master_clock.current(),
                        );
                        total_cycles += cycles as usize;
                        self.master_clock.step(cycles as u64);
                    }
                }
            }
            println!();

            let elapsed_seconds = start.elapsed().as_secs_f64();
            println!(
                "Executed {total_cycles} cycles in {elapsed_seconds} seconds ({} MHz).",
                total_cycles as f64 / 1_000_000.0 / elapsed_seconds
            );
            record_debug_events(true);

            output.matches("OK").count()
        }
    }

    #[derive(Default)]
    struct BlackHole {}

    impl BlackHole {
        pub fn new() -> BlackHole {
            BlackHole {}
        }
    }

    impl Bus for BlackHole {
        fn read_byte(&mut self, _port: u16) -> u8 {
            unimplemented!()
        }

        fn write_byte(&mut self, _memory: &mut impl MemManage, _port: u16, _value: u8) {
            unimplemented!();
        }

        fn step(
            &mut self,
            _memory: &mut impl MemManage,
            _video: &mut impl VideoSink,
            _audio: &mut impl AudioSink,
            _master_clock: MasterClockTick,
        ) -> bool {
            unimplemented!();
        }

        fn acknowledge_interrupt(&mut self) {
            unimplemented!();
        }

        fn set_key(&mut self, _line: usize, _bit: u8) {
            unimplemented!();
        }

        fn unset_key(&mut self, _line: usize, _bit: u8) {
            unimplemented!();
        }

        fn load_disk(&mut self, _drive: usize, _rom: Vec<u8>, _path: PathBuf) {
            unimplemented!();
        }
    }

    /// A bus with nothing on it: port reads give 0xFF, writes go nowhere.
    #[derive(Default)]
    struct IdleBus {}

    impl Bus for IdleBus {
        fn read_byte(&mut self, _port: u16) -> u8 {
            0xff
        }

        fn write_byte(&mut self, _memory: &mut impl MemManage, _port: u16, _value: u8) {}

        fn step(
            &mut self,
            _memory: &mut impl MemManage,
            _video: &mut impl VideoSink,
            _audio: &mut impl AudioSink,
            _master_clock: MasterClockTick,
        ) -> bool {
            false
        }

        fn acknowledge_interrupt(&mut self) {}

        fn set_key(&mut self, _line: usize, _bit: u8) {}

        fn unset_key(&mut self, _line: usize, _bit: u8) {}

        fn load_disk(&mut self, _drive: usize, _rom: Vec<u8>, _path: PathBuf) {}
    }

    /// Every opcode a program can hold (plain, CB, ED, DD, FD, DD CB, FD CB, documented or not)
    /// runs once without stopping the emulator.
    #[test]
    fn every_opcode_runs_without_a_panic() {
        let mut programs: Vec<Vec<u8>> = Vec::new();
        for op in 0..=255u8 {
            programs.push(vec![op, 0x12, 0x34, 0x56]);
            for prefix in [0xcb, 0xed, 0xdd, 0xfd] {
                programs.push(vec![prefix, op, 0x12, 0x34, 0x56]);
            }
            programs.push(vec![0xdd, 0xcb, 0x05, op]);
            programs.push(vec![0xfd, 0xcb, 0x05, op]);
        }
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let mut failed = Vec::new();
        // Twice: with the registers at 0, and at &FFFF (indexed and stack addresses wrap at 64K).
        for (program, high) in programs.iter().flat_map(|p| [(p, false), (p, true)]) {
            let ran = std::panic::catch_unwind(|| {
                let mut memory = Ram::from_bytes(0x10000, program, 0x100);
                let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(0x100);
                if high {
                    for register in [
                        Register16::BC,
                        Register16::DE,
                        Register16::HL,
                        Register16::IX,
                        Register16::IY,
                        Register16::SP,
                    ] {
                        cpu.registers.write_word(&register, 0xffff);
                    }
                }
                let mut bus = IdleBus::default();
                let master_clock = MasterClock::default();
                cpu.fetch_and_execute(&mut memory, &mut bus, master_clock.current());
            });
            if ran.is_err() {
                failed.push(format!(
                    "{}{}",
                    program
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    if high { " (registers &FFFF)" } else { "" }
                ));
            }
        }
        std::panic::set_hook(quiet);
        assert!(
            failed.is_empty(),
            "{} programs stopped the emulator: {}",
            failed.len(),
            failed.join(", ")
        );
    }

    // tests start here

    #[test]
    #[ignore = "this is an extremely slow test"]
    fn test_zexdoc_slow() {
        let rom = include_bytes!("../../tests/roms/zexdoc.rom");
        let mut harness = ZexHarness::new(rom);
        assert_eq!(harness.emulate(), 67);
    }

    #[test]
    fn an_ssm_request_is_two_unused_ed_opcodes_in_a_row() {
        // ED 3F, NOP (drops it), ED 3E, ED 3D: code &3D3E. Then ED 00 ED 00: code 0.
        let program = [
            0xed, 0x3f, 0x00, 0xed, 0x3e, 0xed, 0x3d, 0xed, 0x00, 0xed, 0x00,
        ];
        let mut memory = Ram::from_bytes(0x10000, &program, 0x100);
        let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(0x100);
        let mut bus = BlackHole::new();
        let master_clock = MasterClock::default();
        for _ in 0..6 {
            cpu.fetch_and_execute(&mut memory, &mut bus, master_clock.current());
        }
        assert_eq!(cpu.take_ssm_codes(), [0x3d3e, 0x0000]);
        assert!(cpu.take_ssm_codes().is_empty());
    }

    #[test]
    fn test_register_file_write_byte_all_registers() {
        let test_cases = [
            // (register, test_value, expected_16bit_reg, expected_16bit_value)
            (Register8::A, 0x42, Register16::AF, 0x4200),
            (Register8::F, 0x80, Register16::AF, 0x0080),
            (Register8::B, 0x12, Register16::BC, 0x1200),
            (Register8::C, 0x34, Register16::BC, 0x0034),
            (Register8::D, 0x56, Register16::DE, 0x5600),
            (Register8::E, 0x78, Register16::DE, 0x0078),
            (Register8::H, 0x9A, Register16::HL, 0x9A00),
            (Register8::L, 0xBC, Register16::HL, 0x00BC),
            (Register8::I, 0xDE, Register16::AF, 0x0000), // I doesn't affect 16-bit pairs
            (Register8::R, 0xF0, Register16::AF, 0x0000), // R doesn't affect 16-bit pairs
            (Register8::IXH, 0x11, Register16::IX, 0x1100),
            (Register8::IXL, 0x22, Register16::IX, 0x0022),
            (Register8::IYH, 0x33, Register16::IY, 0x3300),
            (Register8::IYL, 0x44, Register16::IY, 0x0044),
        ];

        for (register, test_value, expected_16bit_reg, expected_16bit_value) in test_cases {
            let mut subscription = EventSubscription::new(DebugSource::Cpu);

            let mut register_file = RegisterFile::new();
            register_file.write_byte(&register, test_value);

            let event_count = subscription.pending_count();
            let mut has_8bit_event = false;
            let mut has_16bit_event = false;
            subscription.with_events(|record| {
                if matches!((record.source, &record.event), (DebugSource::Cpu, DebugEvent::Cpu(CpuDebugEvent::Register8Written {
                    register: r,
                    is: v,
                    was: 0x00,
                })) if *r == register && *v == test_value) {
                    has_8bit_event = true;
                }

                if matches!((record.source, &record.event), (DebugSource::Cpu, DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: r,
                    is: v,
                    was: 0x0000,
                })) if *r == expected_16bit_reg && *v == expected_16bit_value) {
                    has_16bit_event = true;
                }
            });

            // Check for 8-bit register change event
            assert!(
                has_8bit_event,
                "Should emit 8-bit register change event for {:?}",
                register
            );

            // For I and R registers, no 16-bit event should be emitted
            if matches!(register, Register8::I | Register8::R) {
                assert_eq!(
                    event_count, 1,
                    "I and R registers should only emit 8-bit events"
                );
            } else {
                // Should emit both 8-bit and 16-bit events
                assert_eq!(
                    event_count, 2,
                    "Should emit both 8-bit and 16-bit events for {:?}",
                    register
                );

                // Check for 16-bit register change event
                assert!(
                    has_16bit_event,
                    "Should emit 16-bit register change event for {:?} -> {:?}",
                    register, expected_16bit_reg
                );
            }
        }
    }

    #[test]
    fn test_register_file_write_word_all_registers() {
        let test_cases = [
            (Register16::AF, 0x1234),
            (Register16::BC, 0x5678),
            (Register16::DE, 0x9ABC),
            (Register16::HL, 0xDEF0),
            (Register16::IX, 0x1122),
            (Register16::IY, 0x3344),
            (Register16::SP, 0x5566),
            (Register16::PC, 0x7788),
        ];

        for (register, test_value) in test_cases {
            let mut subscription = EventSubscription::new(DebugSource::Cpu);

            let mut register_file = RegisterFile::new();
            register_file.write_word(&register, test_value);

            assert_eq!(
                subscription.pending_count(),
                1,
                "Should emit only 16-bit register event for {:?}",
                register
            );

            // Check for 16-bit register change event
            let mut has_16bit_event = false;
            subscription.with_events(|record| {
                    if matches!((record.source, &record.event), (DebugSource::Cpu, DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                        register: r,
                        is: v,
                        was: 0x0000,
                    })) if *r == register && *v == test_value) {
                        has_16bit_event = true;
                    }
                });
            assert!(
                has_16bit_event,
                "Should emit correct 16-bit register change event for {:?}",
                register
            );
        }
    }

    #[test]
    fn test_register_file_swap_word_all_registers() {
        let test_cases = [
            (Register16::AF, 0x1234, 0x5678),
            (Register16::BC, 0x9ABC, 0xDEF0),
            (Register16::DE, 0x1122, 0x3344),
            (Register16::HL, 0x5566, 0x7788),
        ];

        for (register, main_value, shadow_value) in test_cases {
            let mut subscription = EventSubscription::new(DebugSource::Cpu);

            let mut register_file = RegisterFile::new();

            // Set up initial values - write to main register and shadow register
            register_file.write_word(&register, main_value);

            // Set shadow register value by direct data manipulation for testing
            let shadow_index = match register {
                Register16::AF => 4,
                Register16::BC => 5,
                Register16::DE => 6,
                Register16::HL => 7,
                _ => unreachable!(),
            };
            register_file.data[shadow_index] = shadow_value;

            // Clear events from setup
            subscription.with_events(|_| {});
            assert!(!subscription.has_pending());

            // Perform the swap
            register_file.swap_word(&register);

            assert_eq!(
                subscription.pending_count(),
                2,
                "Should emit both Register16Written and ShadowRegister16Written events for {:?}",
                register
            );

            // Check for Register16Written event (main register gets shadow value)
            // Check for ShadowRegister16Written event (shadow register gets main value)
            let mut has_main_event = false;
            let mut has_shadow_event = false;
            subscription.with_events(|record| {
                if matches!((record.source, &record.event), (DebugSource::Cpu, DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: r,
                    is: v,
                    was: old_v,
                })) if *r == register && *v == shadow_value && *old_v == main_value) {
                    has_main_event = true;
                }

                if matches!((record.source, &record.event), (DebugSource::Cpu, DebugEvent::Cpu(CpuDebugEvent::ShadowRegister16Written {
                    register: r,
                    is: v,
                    was: old_v,
                })) if *r == register && *v == main_value && *old_v == shadow_value) {
                    has_shadow_event = true;
                }
            });
            assert!(
                has_main_event,
                "Should emit Register16Written event for {:?}",
                register
            );
            assert!(
                has_shadow_event,
                "Should emit ShadowRegister16Written event for {:?}",
                register
            );
        }
    }

    #[test]
    fn test_call_instruction_debug_event_ordering() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        // Create CPU with TestDecoder that returns CALL instruction
        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Call(
            JumpTest::Unconditional,
            Operand::Immediate16(0x2000),
        )]);

        // Set up stack pointer to avoid underflow
        cpu.registers.write_word(&Register16::SP, 0x8000);

        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();

        // Execute the CALL instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that CallFetched event comes before PC change event
        let call_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::CallFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x2000,
                    ..
                })
            )
        });

        assert!(
            call_event_pos.is_some(),
            "CallFetched event should be emitted"
        );
        assert!(pc_change_pos.is_some(), "PC change event should be emitted");
        assert!(
            call_event_pos.unwrap() < pc_change_pos.unwrap(),
            "CallFetched event should come before PC change event"
        );
    }

    #[test]
    fn test_conditional_call_instruction_debug_event_ordering_taken() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Call(
            JumpTest::Zero,
            Operand::Immediate16(0x2000),
        )]);

        // Set up stack pointer to avoid underflow
        cpu.registers.write_word(&Register16::SP, 0x8000);

        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();

        // Set zero flag to make conditional call taken
        cpu.set_flag(Flag::Zero, true);

        // Execute the CALL instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that CallFetched event comes before PC change event
        let call_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::CallFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x2000,
                    ..
                })
            )
        });

        assert!(
            call_event_pos.is_some(),
            "CallFetched event should be emitted for taken conditional call"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for taken conditional call"
        );
        assert!(
            call_event_pos.unwrap() < pc_change_pos.unwrap(),
            "CallFetched event should come before PC change event for taken conditional call"
        );
    }

    #[test]
    fn test_conditional_call_instruction_debug_event_ordering_not_taken() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Call(
            JumpTest::Zero,
            Operand::Immediate16(0x2000),
        )]);

        // Set up stack pointer to avoid underflow
        cpu.registers.write_word(&Register16::SP, 0x8000);

        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();

        // Clear zero flag to make conditional call not taken
        cpu.set_flag(Flag::Zero, false);

        // Execute the CALL instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that CallFetched event comes before PC change event
        let call_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::CallFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x1001, // Should advance to next instruction
                    ..
                })
            )
        });

        assert!(
            call_event_pos.is_some(),
            "CallFetched event should be emitted even for not taken conditional call"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for not taken conditional call"
        );
        assert!(
            call_event_pos.unwrap() < pc_change_pos.unwrap(),
            "CallFetched event should come before PC change event for not taken conditional call"
        );
    }

    #[test]
    fn test_return_instruction_debug_event_ordering() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x2000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Ret(JumpTest::Unconditional)]);

        // Set up memory to return 0x1500 when stack is read
        let mut memory = TestMemory::new(vec![0x00, 0x15]); // Little endian 0x1500
        let mut bus = BlackHole::new();

        // Set up stack with return address
        cpu.registers.write_word(&Register16::SP, 0x8000);

        // Execute the RET instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that ReturnFetched event comes before PC change event
        let return_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::ReturnFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x1500, // Return address from stack
                    ..
                })
            )
        });

        assert!(
            return_event_pos.is_some(),
            "ReturnFetched event should be emitted"
        );
        assert!(pc_change_pos.is_some(), "PC change event should be emitted");
        assert!(
            return_event_pos.unwrap() < pc_change_pos.unwrap(),
            "ReturnFetched event should come before PC change event"
        );
    }

    #[test]
    fn test_conditional_return_instruction_debug_event_ordering_taken() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x2000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Ret(JumpTest::Zero)]);

        let mut memory = TestMemory::new(vec![0x00, 0x15]); // Little endian 0x1500
        let mut bus = BlackHole::new();

        // Set zero flag to make conditional return taken
        cpu.set_flag(Flag::Zero, true);

        // Set up stack with return address
        cpu.registers.write_word(&Register16::SP, 0x8000);

        // Execute the RET instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that ReturnFetched event comes before PC change event
        let return_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::ReturnFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x1500, // Return address from stack
                    ..
                })
            )
        });

        assert!(
            return_event_pos.is_some(),
            "ReturnFetched event should be emitted for taken conditional return"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for taken conditional return"
        );
        assert!(
            return_event_pos.unwrap() < pc_change_pos.unwrap(),
            "ReturnFetched event should come before PC change event for taken conditional return"
        );
    }

    #[test]
    fn test_conditional_return_instruction_debug_event_ordering_not_taken() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x2000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Ret(JumpTest::Zero)]);

        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();

        // Clear zero flag to make conditional return not taken
        cpu.set_flag(Flag::Zero, false);

        // Set up stack with return address
        cpu.registers.write_word(&Register16::SP, 0x8000);

        // Execute the RET instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that ReturnFetched event comes before PC change event
        let return_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::ReturnFetched { interrupt: false })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x2001, // Should advance to next instruction
                    ..
                })
            )
        });

        assert!(
            return_event_pos.is_some(),
            "ReturnFetched event should be emitted even for not taken conditional return"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for not taken conditional return"
        );
        assert!(
            return_event_pos.unwrap() < pc_change_pos.unwrap(),
            "ReturnFetched event should come before PC change event for not taken conditional return"
        );
    }

    #[test]
    fn test_reti_instruction_debug_event_ordering() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x2000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Reti]);

        let mut memory = TestMemory::new(vec![0x00, 0x15]); // Little endian 0x1500
        let mut bus = BlackHole::new();

        // Set up stack with return address
        cpu.registers.write_word(&Register16::SP, 0x8000);

        // Execute the RETI instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that ReturnFetched event comes before PC change event
        let return_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::ReturnFetched { interrupt: true })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x1500, // Return address from stack
                    ..
                })
            )
        });

        assert!(
            return_event_pos.is_some(),
            "ReturnFetched event should be emitted for RETI"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for RETI"
        );
        assert!(
            return_event_pos.unwrap() < pc_change_pos.unwrap(),
            "ReturnFetched event should come before PC change event for RETI"
        );
    }

    #[test]
    fn test_retn_instruction_debug_event_ordering() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x2000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Retn]);

        let mut memory = TestMemory::new(vec![0x00, 0x15]); // Little endian 0x1500
        let mut bus = BlackHole::new();

        // Set up stack with return address
        cpu.registers.write_word(&Register16::SP, 0x8000);

        // Execute the RETN instruction
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that ReturnFetched event comes before PC change event
        let return_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::ReturnFetched { interrupt: true })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x1500, // Return address from stack
                    ..
                })
            )
        });

        assert!(
            return_event_pos.is_some(),
            "ReturnFetched event should be emitted for RETN"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for RETN"
        );
        assert!(
            return_event_pos.unwrap() < pc_change_pos.unwrap(),
            "ReturnFetched event should come before PC change event for RETN"
        );
    }

    fn timing_of(instruction: Instruction, zero: bool) -> u8 {
        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![instruction]);
        cpu.registers.write_word(&Register16::SP, 0x8000);
        cpu.set_flag(Flag::Zero, zero);
        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default())
            .0
    }

    #[test]
    fn test_conditional_call_and_ret_take_longer_when_they_jump() {
        let call = |jump| Instruction::Call(jump, Operand::Immediate16(0x2000));
        assert_eq!(timing_of(call(JumpTest::NonZero), false), 5);
        assert_eq!(timing_of(call(JumpTest::NonZero), true), 3);
        assert_eq!(timing_of(call(JumpTest::Zero), true), 5);
        assert_eq!(timing_of(call(JumpTest::Zero), false), 3);
        assert_eq!(timing_of(Instruction::Ret(JumpTest::NonZero), false), 4);
        assert_eq!(timing_of(Instruction::Ret(JumpTest::NonZero), true), 2);
        assert_eq!(timing_of(Instruction::Ret(JumpTest::Zero), true), 4);
        assert_eq!(timing_of(Instruction::Ret(JumpTest::Zero), false), 2);
    }

    #[test]
    fn test_an_interrupt_is_taken_between_instructions_and_disables_interrupts() {
        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Ei, Instruction::Nop, Instruction::Nop]);
        cpu.registers.write_word(&Register16::SP, 0x8000);
        cpu.interrupt_mode = InterruptMode::Mode1;
        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();
        let mut step = |cpu: &mut ZilogZ80<TestDecoder>| {
            cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default())
        };
        step(&mut cpu); // EI
        cpu.set_interrupt_line(true);
        // EI takes effect after the next instruction: that one still runs.
        assert_eq!(step(&mut cpu).1, false);
        // Then the interrupt, before the next instruction: 5 NOPs, interrupts off.
        let (nops, taken, _) = step(&mut cpu);
        assert_eq!((nops, taken), (5, true));
        assert_eq!(cpu.registers.read_word(&Register16::PC), 0x0038);
        assert!(!cpu.iff1 && !cpu.iff2);
    }

    /// PC, SP and MEMPTR after an interrupt in `mode`.
    fn interrupt_target(mode: InterruptMode, memory: Vec<u8>) -> (u16, u16, u16) {
        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![Instruction::Nop]);
        cpu.registers.write_word(&Register16::SP, 0x8000);
        cpu.registers.write_byte(&Register8::I, 0x12);
        let mut memory = TestMemory::new(memory);
        let mut bus = BlackHole::new();
        cpu.iff1 = true;
        cpu.interrupt_mode = mode;
        cpu.request_interrupt();
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());
        (
            cpu.registers.read_word(&Register16::PC),
            cpu.registers.read_word(&Register16::SP),
            cpu.memptr,
        )
    }

    #[test]
    fn test_interrupt_mode_0_runs_rst_38_from_the_idle_bus() {
        assert_eq!(
            interrupt_target(InterruptMode::Mode0, vec![]),
            (0x0038, 0x7ffe, 0x0038)
        );
    }

    #[test]
    fn test_interrupt_mode_2_jumps_through_the_vector_table() {
        assert_eq!(
            interrupt_target(InterruptMode::Mode2, vec![0xcd, 0xab]),
            (0xabcd, 0x7ffe, 0xabcd)
        );
    }

    #[test]
    fn test_interrupt_handling_debug_event_ordering() {
        let mut subscription = EventSubscription::new(DebugSource::Cpu);

        let mut cpu: ZilogZ80<TestDecoder> = ZilogZ80::new(0x1000);
        cpu.decoder = TestDecoder::new(vec![
            Instruction::Nop, // Simple instruction at current PC
        ]);

        // Set up stack pointer to avoid underflow
        cpu.registers.write_word(&Register16::SP, 0x8000);

        let mut memory = TestMemory::new(vec![]);
        let mut bus = BlackHole::new();

        // Enable interrupts and set interrupt mode 1
        cpu.iff1 = true;
        cpu.interrupt_mode = InterruptMode::Mode1;

        // Request an interrupt
        cpu.request_interrupt();

        // Execute instruction - this should handle the interrupt
        cpu.fetch_and_execute(&mut memory, &mut bus, MasterClockTick::default());

        let mut events = Vec::new();
        subscription.with_events(|record| {
            events.push(record.event.clone());
        });

        // Verify that CallFetched interrupt event comes before PC change event
        let call_event_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::CallFetched { interrupt: true })
            )
        });

        let pc_change_pos = events.iter().position(|event| {
            matches!(
                event,
                DebugEvent::Cpu(CpuDebugEvent::Register16Written {
                    register: Register16::PC,
                    is: 0x0038, // Interrupt vector for mode 1
                    ..
                })
            )
        });

        assert!(
            call_event_pos.is_some(),
            "CallFetched interrupt event should be emitted"
        );
        assert!(
            pc_change_pos.is_some(),
            "PC change event should be emitted for interrupt"
        );
        assert!(
            call_event_pos.unwrap() < pc_change_pos.unwrap(),
            "CallFetched interrupt event should come before PC change event"
        );
    }
}
