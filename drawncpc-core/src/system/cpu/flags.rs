//! What the Zilog Z80 (NMOS) does to its flags and internal registers beyond the documented
//! behaviour, applied after each instruction: bits 5 and 3 of F (copies of a result's bits), the
//! documented flags of BIT and LD A,I / LD A,R, the Q latch (the F an instruction left, which SCF
//! and CCF read) and MEMPTR (WZ, the internal address register BIT n,(HL) shows in its flags).

use super::*;

const C: u8 = 0x01;
const N: u8 = 0x02;
const PV: u8 = 0x04;
const X: u8 = 0x08;
const H: u8 = 0x10;
const Y: u8 = 0x20;
const Z: u8 = 0x40;
const S: u8 = 0x80;
const XY: u8 = X | Y;

/// The registers before the instruction, as the after-step needs them.
pub(super) struct Before {
    pub pc: u16,
    pub f: u8,
    pub q: u8,
    pub a: u8,
    pub bc: u16,
    pub hl: u16,
    pub registers16: [u16; 4], // BC, DE, HL, SP
    pub ix: u16,
    pub iy: u16,
}

fn parity(value: u8) -> bool {
    value.count_ones() & 1 == 0
}

fn sz(value: u8) -> u8 {
    (value & S) | if value == 0 { Z } else { 0 }
}

impl<D> ZilogZ80<D>
where
    D: Decoder,
{
    pub(super) fn before(&self) -> Before {
        Before {
            pc: self.registers.read_word(&Register16::PC),
            f: self.registers.read_byte(&Register8::F),
            q: self.q,
            a: self.registers.read_byte(&Register8::A),
            bc: self.registers.read_word(&Register16::BC),
            hl: self.registers.read_word(&Register16::HL),
            registers16: [
                self.registers.read_word(&Register16::BC),
                self.registers.read_word(&Register16::DE),
                self.registers.read_word(&Register16::HL),
                self.registers.read_word(&Register16::SP),
            ],
            ix: self.registers.read_word(&Register16::IX),
            iy: self.registers.read_word(&Register16::IY),
        }
    }

    fn word(&self, register: &Register16) -> u16 {
        self.registers.read_word(register)
    }

    fn indexed_address(&self, register: &Register16, displacement: i8) -> u16 {
        self.word(register).wrapping_add(displacement as i16 as u16)
    }

    /// The flags and internal registers the instruction just run leaves, beyond what its own code
    /// set.
    pub(super) fn complete(
        &mut self,
        instruction: &Instruction,
        before: &Before,
        memory: &impl MemRead,
    ) {
        let mut f = self.registers.read_byte(&Register8::F);
        let a = self.registers.read_byte(&Register8::A);
        let pc = self.word(&Register16::PC);
        let repeats = pc == before.pc;
        let mut flags_changed = true;
        let set_xy = |f: u8, value: u8| (f & !XY) | (value & XY);

        match instruction {
            // 8-bit arithmetic and logic on A, and A's own operations: bits 5 and 3 of the result.
            Instruction::Adc(Operand::Register8(Register8::A), source)
            | Instruction::Add(Operand::Register8(Register8::A), source)
            | Instruction::Sbc(Operand::Register8(Register8::A), source) => {
                f = set_xy(f, a);
                self.indexed_memptr(source);
            }
            Instruction::Sub(source)
            | Instruction::And(source)
            | Instruction::Or(source)
            | Instruction::Xor(source) => {
                f = set_xy(f, a);
                self.indexed_memptr(source);
            }
            Instruction::Neg
            | Instruction::Daa
            | Instruction::Cpl
            | Instruction::Rlca
            | Instruction::Rrca
            | Instruction::Rla
            | Instruction::Rra => {
                f = set_xy(f, a);
            }
            Instruction::Rld | Instruction::Rrd => {
                f = set_xy(f, a);
                self.memptr = before.hl.wrapping_add(1);
            }
            // CP: bits 5 and 3 of the operand.
            Instruction::Cp(operand) => {
                f = set_xy(f, self.load_byte(memory, operand));
                self.indexed_memptr(operand);
            }
            // 16-bit arithmetic: the result's high byte; MEMPTR = the destination before, plus 1.
            Instruction::Add(Operand::Register16(register), _)
            | Instruction::Adc(Operand::Register16(register), _)
            | Instruction::Sbc(Operand::Register16(register), _) => {
                f = set_xy(f, (self.word(register) >> 8) as u8);
            }
            Instruction::Inc(operand) | Instruction::Dec(operand) => match operand {
                Operand::Register16(_) => flags_changed = false,
                _ => {
                    f = set_xy(f, self.load_byte(memory, operand));
                    self.indexed_memptr(operand);
                }
            },
            Instruction::Rlc(_, operand)
            | Instruction::Rrc(_, operand)
            | Instruction::Rl(_, operand)
            | Instruction::Rr(_, operand)
            | Instruction::Sla(_, operand)
            | Instruction::Sra(_, operand)
            | Instruction::Sll(_, operand)
            | Instruction::Srl(_, operand) => {
                f = set_xy(f, self.load_byte(memory, operand));
                self.indexed_memptr(operand);
            }
            // BIT: Z and P/V from the bit, S for bit 7 set; bits 5 and 3 from the value tested, from
            // MEMPTR for (HL), from the address for (IX+d).
            Instruction::Bit(Operand::Bit(bit), operand) => {
                let value = self.load_byte(memory, operand);
                let set = value & (1 << bit) != 0;
                f = (f & C)
                    | H
                    | if set { 0 } else { Z | PV }
                    | if *bit == 7 && set { S } else { 0 };
                let xy = match operand {
                    Operand::RegisterIndirect(Register16::HL) => (self.memptr >> 8) as u8,
                    Operand::Indexed(register, displacement) => {
                        let address = self.indexed_address(register, *displacement);
                        self.memptr = address;
                        (address >> 8) as u8
                    }
                    _ => value,
                };
                f = set_xy(f, xy);
            }
            Instruction::Res(_, _, operand) | Instruction::Set(_, _, operand) => {
                flags_changed = false;
                self.indexed_memptr(operand);
            }
            // SCF / CCF: bits 5 and 3 from (Q xor F) or A.
            Instruction::Scf => {
                f = (f & (S | Z | PV)) | C | (((before.q ^ before.f) | a) & XY);
            }
            Instruction::Ccf => {
                let carry = before.f & C;
                f = (f & (S | Z | PV))
                    | if carry != 0 { H } else { C }
                    | (((before.q ^ before.f) | a) & XY);
            }
            // LD A,I / LD A,R: S, Z and bits 5, 3 from A, P/V = IFF2.
            Instruction::Ld(
                Operand::Register8(Register8::A),
                Operand::Register8(Register8::I | Register8::R),
            ) => {
                f = (f & C) | sz(a) | (a & XY) | if self.iff2 { PV } else { 0 };
            }
            // LDI / LDD (and repeats): n = the byte moved + A; bit 3 of n, bit 1 of n as bit 5.
            Instruction::Ldi | Instruction::Ldir | Instruction::Ldd | Instruction::Lddr => {
                let up = matches!(instruction, Instruction::Ldi | Instruction::Ldir);
                let de = self.word(&Register16::DE);
                let moved = memory.read_byte(if up {
                    de.wrapping_sub(1)
                } else {
                    de.wrapping_add(1)
                } as usize);
                let n = moved.wrapping_add(a);
                f = (f & !XY) | (n & X) | ((n << 4) & Y);
                if repeats {
                    f = (f & !XY) | ((pc >> 8) as u8 & XY);
                    self.memptr = pc.wrapping_add(1);
                }
            }
            // CPI / CPD (and repeats): n = A - (HL) - H; bit 3 of n, bit 1 of n as bit 5.
            Instruction::Cpi | Instruction::Cpir | Instruction::Cpd | Instruction::Cpdr => {
                let up = matches!(instruction, Instruction::Cpi | Instruction::Cpir);
                let value = memory.read_byte(before.hl as usize);
                let n = a
                    .wrapping_sub(value)
                    .wrapping_sub(if f & H != 0 { 1 } else { 0 });
                f = (f & !XY) | (n & X) | ((n << 4) & Y);
                self.memptr = if up {
                    self.memptr.wrapping_add(1)
                } else {
                    self.memptr.wrapping_sub(1)
                };
                if repeats {
                    f = (f & !XY) | ((pc >> 8) as u8 & XY);
                    self.memptr = pc.wrapping_add(1);
                }
            }
            // IN r,(C): bits 5 and 3 of the value; MEMPTR = BC + 1.
            Instruction::In(
                Operand::Register8(register),
                Operand::RegisterIndirect(Register16::BC),
            ) => {
                f = set_xy(f, self.registers.read_byte(register));
                self.memptr = before.bc.wrapping_add(1);
            }
            Instruction::In(_, Operand::RegisterIndirect(Register16::BC)) => {
                f = set_xy(f, self.last_in);
                self.memptr = before.bc.wrapping_add(1);
            }
            Instruction::In(Operand::Register8(Register8::A), Operand::Direct8(port)) => {
                flags_changed = false;
                self.memptr = (((before.a as u16) << 8) | *port as u16).wrapping_add(1);
            }
            Instruction::Out(Operand::Direct8(port), _) => {
                flags_changed = false;
                self.memptr = (((port.wrapping_add(1)) as u16) & 0xff) | ((before.a as u16) << 8);
            }
            Instruction::Out(Operand::RegisterIndirect(Register16::BC), _) => {
                flags_changed = false;
                self.memptr = before.bc.wrapping_add(1);
            }
            // INI / IND / OUTI / OUTD (and repeats): N from the byte's bit 7, H and C from k > 255,
            // P/V from parity((k & 7) xor B), S, Z, 5 and 3 from B.
            Instruction::Ini
            | Instruction::Inir
            | Instruction::Ind
            | Instruction::Indr
            | Instruction::Outi
            | Instruction::Otir
            | Instruction::Outd
            | Instruction::Otdr => {
                let input = matches!(
                    instruction,
                    Instruction::Ini | Instruction::Inir | Instruction::Ind | Instruction::Indr
                );
                let up = matches!(
                    instruction,
                    Instruction::Ini | Instruction::Inir | Instruction::Outi | Instruction::Otir
                );
                let b = self.registers.read_byte(&Register8::B);
                let (value, k) = if input {
                    let value = memory.read_byte(before.hl as usize);
                    let c = before.bc as u8;
                    (
                        value,
                        value as u16
                            + if up {
                                c.wrapping_add(1)
                            } else {
                                c.wrapping_sub(1)
                            } as u16,
                    )
                } else {
                    let value = memory.read_byte(before.hl as usize);
                    (
                        value,
                        value as u16 + self.registers.read_byte(&Register8::L) as u16,
                    )
                };
                f = sz(b)
                    | (b & XY)
                    | if value & 0x80 != 0 { N } else { 0 }
                    | if k > 255 { H | C } else { 0 }
                    | if parity((k as u8 & 7) ^ b) { PV } else { 0 };
                self.memptr = if input {
                    if up {
                        before.bc.wrapping_add(1)
                    } else {
                        before.bc.wrapping_sub(1)
                    }
                } else {
                    let bc = self.word(&Register16::BC);
                    if up {
                        bc.wrapping_add(1)
                    } else {
                        bc.wrapping_sub(1)
                    }
                };
                if repeats {
                    // A repeat points MEMPTR past the instruction's first byte, as LDIR's does.
                    self.memptr = pc.wrapping_add(1);
                    f = (f & !XY) | ((pc >> 8) as u8 & XY);
                    let parity_of = |v: u8| if parity(v & 7) { PV } else { 0 };
                    if f & C != 0 {
                        if value & 0x80 != 0 {
                            f ^= parity_of(b.wrapping_sub(1)) ^ PV;
                            f = (f & !H) | if b & 0x0f == 0x00 { H } else { 0 };
                        } else {
                            f ^= parity_of(b.wrapping_add(1)) ^ PV;
                            f = (f & !H) | if b & 0x0f == 0x0f { H } else { 0 };
                        }
                    } else {
                        f ^= parity_of(b) ^ PV;
                    }
                }
            }
            // MEMPTR from the instructions that set it without touching the flags.
            other => {
                flags_changed = false;
                self.memptr_of(other, before, pc);
            }
        }

        // ADD / ADC / SBC with HL, IX or IY: MEMPTR = the destination before, plus 1.
        if let Instruction::Add(Operand::Register16(register), _)
        | Instruction::Adc(Operand::Register16(register), _)
        | Instruction::Sbc(Operand::Register16(register), _) = instruction
        {
            self.memptr = self.destination_before(register, before).wrapping_add(1);
        }

        self.registers.write_byte(&Register8::F, f);
        self.q = if flags_changed { f } else { 0 };
    }

    /// The 16-bit destination's value before the instruction.
    fn destination_before(&self, register: &Register16, before: &Before) -> u16 {
        match register {
            Register16::IX => before.ix,
            Register16::IY => before.iy,
            _ => before.hl,
        }
    }

    fn indexed_memptr(&mut self, operand: &Operand) {
        if let Operand::Indexed(register, displacement) = operand {
            self.memptr = self.indexed_address(register, *displacement);
        }
    }

    fn memptr_of(&mut self, instruction: &Instruction, before: &Before, pc: u16) {
        match instruction {
            Instruction::Ld(
                Operand::Register8(Register8::A),
                Operand::RegisterIndirect(register @ (Register16::BC | Register16::DE)),
            ) => {
                self.memptr = before.registers16[if *register == Register16::BC { 0 } else { 1 }]
                    .wrapping_add(1);
            }
            Instruction::Ld(
                Operand::RegisterIndirect(register @ (Register16::BC | Register16::DE)),
                Operand::Register8(Register8::A),
            ) => {
                let rp = before.registers16[if *register == Register16::BC { 0 } else { 1 }];
                self.memptr = (rp.wrapping_add(1) & 0xff) | ((before.a as u16) << 8);
            }
            Instruction::Ld(Operand::Register8(Register8::A), Operand::Direct16(address)) => {
                self.memptr = address.wrapping_add(1)
            }
            Instruction::Ld(Operand::Direct16(address), Operand::Register8(Register8::A)) => {
                self.memptr = (address.wrapping_add(1) & 0xff) | ((before.a as u16) << 8);
            }
            Instruction::LdDirect16(Operand::Direct16(address), _)
            | Instruction::LdDirect16(_, Operand::Direct16(address)) => {
                self.memptr = address.wrapping_add(1);
            }
            Instruction::Ld(destination, source) => {
                self.indexed_memptr(destination);
                self.indexed_memptr(source);
            }
            Instruction::Jp(_, Operand::Immediate16(address))
            | Instruction::Call(_, Operand::Immediate16(address)) => self.memptr = *address,
            Instruction::Jr(jump_test, _) => {
                if self.check_jump(jump_test) {
                    self.memptr = pc;
                }
            }
            Instruction::Djnz(_) => {
                if self.registers.read_byte(&Register8::B) != 0 {
                    self.memptr = pc;
                }
            }
            Instruction::Ret(_) | Instruction::Reti | Instruction::Retn | Instruction::Rst(_) => {
                if pc != before.pc.wrapping_add(1) && pc != before.pc.wrapping_add(2) {
                    self.memptr = pc;
                }
            }
            Instruction::Ex(
                Operand::RegisterIndirect(Register16::SP),
                Operand::Register16(register),
            ) => {
                self.memptr = self.word(register);
            }
            _ => {}
        }
    }
}
