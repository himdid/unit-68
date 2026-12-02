#![allow(dead_code)]

pub mod alu;
pub mod ea;

use crate::bus::{Bus, BusError};
use ea::{Ea, Size};

pub const SR_CARRY: u16      = 1 << 0;
pub const SR_OVERFLOW: u16   = 1 << 1;
pub const SR_ZERO: u16       = 1 << 2;
pub const SR_NEGATIVE: u16   = 1 << 3;
pub const SR_EXTEND: u16     = 1 << 4;
pub const SR_SUPERVISOR: u16 = 1 << 13;
pub const SR_TRACE: u16      = 1 << 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuError {
    Bus(BusError),
    IllegalInstruction(u16, u32),
    DivisionByZero(u32),
    Halted,
}

impl From<BusError> for CpuError {
    fn from(err: BusError) -> Self {
        CpuError::Bus(err)
    }
}

pub struct M68k {
    pub d: [u32; 8],   // Data registers D0-D7
    pub a: [u32; 7],   // Address registers A0-A6
    pub usp: u32,      // User Stack Pointer (A7 when S=0)
    pub ssp: u32,      // Supervisor Stack Pointer (A7 when S=1)
    pub pc: u32,       // Program Counter (24-bit external bus)
    pub sr: u16,       // Status Register
    pub halted: bool,
}

impl M68k {
    pub fn new() -> Self {
        Self {
            d: [0; 8],
            a: [0; 7],
            usp: 0,
            ssp: 0,
            pc: 0,
            sr: SR_SUPERVISOR | 0x0700,
            halted: false,
        }
    }

    pub fn reset<B: Bus>(&mut self, bus: &mut B) -> Result<(), CpuError> {
        self.sr = SR_SUPERVISOR | 0x0700;
        self.ssp = bus.read_u32(0x00_0000)?;
        self.pc = bus.read_u32(0x00_0004)?;
        self.halted = false;
        Ok(())
    }

    #[inline]
    pub fn is_supervisor(&self) -> bool {
        (self.sr & SR_SUPERVISOR) != 0
    }

    #[inline]
    pub fn get_a(&self, reg: usize) -> u32 {
        match reg & 7 {
            0..=6 => self.a[reg & 7],
            7 => if self.is_supervisor() { self.ssp } else { self.usp },
            _ => unreachable!(),
        }
    }

    #[inline]
    pub fn set_a(&mut self, reg: usize, val: u32) {
        match reg & 7 {
            0..=6 => self.a[reg & 7] = val,
            7 => {
                if self.is_supervisor() {
                    self.ssp = val;
                } else {
                    self.usp = val;
                }
            }
            _ => unreachable!(),
        }
    }

    pub fn set_sr(&mut self, new_sr: u16) {
        self.sr = new_sr & 0xA71F;
    }

    pub fn update_nz(&mut self, val: u32, bits: u32) {
        let sign_bit = 1u32 << (bits - 1);
        let mask = if bits == 32 { u32::MAX } else { (1u32 << bits) - 1 };
        let masked = val & mask;

        self.sr &= !(SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);
        if masked == 0 {
            self.sr |= SR_ZERO;
        }
        if (masked & sign_bit) != 0 {
            self.sr |= SR_NEGATIVE;
        }
    }

    pub(crate) fn fetch_u16<B: Bus>(&mut self, bus: &mut B) -> Result<u16, CpuError> {
        let word = bus.read_u16(self.pc)?;
        self.pc = self.pc.wrapping_add(2) & 0x00FF_FFFF;
        Ok(word)
    }

    pub(crate) fn fetch_u32<B: Bus>(&mut self, bus: &mut B) -> Result<u32, CpuError> {
        let long = bus.read_u32(self.pc)?;
        self.pc = self.pc.wrapping_add(4) & 0x00FF_FFFF;
        Ok(long)
    }

    pub fn push_u16<B: Bus>(&mut self, bus: &mut B, val: u16) -> Result<(), CpuError> {
        let sp = self.get_a(7).wrapping_sub(2);
        self.set_a(7, sp);
        bus.write_u16(sp, val)?;
        Ok(())
    }

    pub fn push_u32<B: Bus>(&mut self, bus: &mut B, val: u32) -> Result<(), CpuError> {
        let sp = self.get_a(7).wrapping_sub(4);
        self.set_a(7, sp);
        bus.write_u32(sp, val)?;
        Ok(())
    }

    pub fn pop_u16<B: Bus>(&mut self, bus: &mut B) -> Result<u16, CpuError> {
        let sp = self.get_a(7);
        let val = bus.read_u16(sp)?;
        self.set_a(7, sp.wrapping_add(2));
        Ok(val)
    }

    pub fn pop_u32<B: Bus>(&mut self, bus: &mut B) -> Result<u32, CpuError> {
        let sp = self.get_a(7);
        let val = bus.read_u32(sp)?;
        self.set_a(7, sp.wrapping_add(4));
        Ok(val)
    }

    pub fn exception<B: Bus>(&mut self, bus: &mut B, vector: u8) -> Result<(), CpuError> {
        let old_sr = self.sr;
        self.sr |= SR_SUPERVISOR;
        self.sr &= !SR_TRACE;

        self.push_u32(bus, self.pc)?;
        self.push_u16(bus, old_sr)?;

        let vec_addr = (vector as u32) * 4;
        self.pc = bus.read_u32(vec_addr)?;
        Ok(())
    }

    fn decode_size(bits: u16) -> Option<Size> {
        match bits & 0x3 {
            0 => Some(Size::Byte),
            1 => Some(Size::Word),
            2 => Some(Size::Long),
            _ => None,
        }
    }

    fn eval_condition(&self, cond: u8) -> bool {
        let c = (self.sr & SR_CARRY) != 0;
        let v = (self.sr & SR_OVERFLOW) != 0;
        let z = (self.sr & SR_ZERO) != 0;
        let n = (self.sr & SR_NEGATIVE) != 0;

        match cond & 0x0F {
            0x0 => true,
            0x1 => false,
            0x2 => !c && !z,
            0x3 => c || z,
            0x4 => !c,
            0x5 => c,
            0x6 => !z,
            0x7 => z,
            0x8 => !v,
            0x9 => v,
            0xA => !n,
            0xB => n,
            0xC => n == v,
            0xD => n != v,
            0xE => !z && (n == v),
            0xF => z || (n != v),
            _ => unreachable!(),
        }
    }

    pub fn step<B: Bus>(&mut self, bus: &mut B) -> Result<(), CpuError> {
        if self.halted {
            return Err(CpuError::Halted);
        }

        let inst_pc = self.pc;
        let op = self.fetch_u16(bus)?;

        match op {
            // NOP (0x4E71)
            0x4E71 => Ok(()),

            // RTS (0x4E75)
            0x4E75 => {
                self.pc = self.pop_u32(bus)?;
                Ok(())
            }

            // RTE (0x4E73)
            0x4E73 => {
                let new_sr = self.pop_u16(bus)?;
                let new_pc = self.pop_u32(bus)?;
                self.set_sr(new_sr);
                self.pc = new_pc;
                Ok(())
            }

            // STOP #imm16 (0x4E72)
            0x4E72 => {
                let new_sr = self.fetch_u16(bus)?;
                self.set_sr(new_sr);
                self.halted = true;
                Ok(())
            }

            // TRAP #vector (0x4E40..=0x4E4F)
            0x4E40..=0x4E4F => {
                let trap_num = (op & 0x000F) as u8;
                self.exception(bus, 32 + trap_num)
            }

            // LINK An, #disp16 (0100 1110 0101 0rrr) - HUM stack frame setup
            _ if (op & 0xFFF8) == 0x4E50 => {
                let reg = (op & 0x7) as usize;
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let an_val = self.get_a(reg);
                self.push_u32(bus, an_val)?;
                let sp = self.get_a(7);
                self.set_a(reg, sp);
                self.set_a(7, (sp as i32).wrapping_add(disp) as u32);
                Ok(())
            }

            // UNLK An (0100 1110 0101 1rrr) - HUM stack frame teardown
            _ if (op & 0xFFF8) == 0x4E58 => {
                let reg = (op & 0x7) as usize;
                let frame_ptr = self.get_a(reg);
                self.set_a(7, frame_ptr);
                let restored = self.pop_u32(bus)?;
                self.set_a(reg, restored);
                Ok(())
            }

            // SWAP Dn (0100 1000 0100 0rrr)
            _ if (op & 0xFFF8) == 0x4840 => {
                let reg = (op & 0x7) as usize;
                let v = self.d[reg];
                let swapped = (v >> 16) | (v << 16);
                self.d[reg] = swapped;
                self.update_nz(swapped, 32);
                Ok(())
            }

            // EXT.W / EXT.L Dn (0100 1000 1000 0rrr / 0100 1000 1100 0rrr)
            _ if (op & 0xFEB8) == 0x4880 => {
                let reg = (op & 0x7) as usize;
                let to_long = (op & 0x0040) != 0;
                if to_long {
                    let v = (self.d[reg] as u16 as i16 as i32) as u32;
                    self.d[reg] = v;
                    self.update_nz(v, 32);
                } else {
                    let v = (self.d[reg] as u8 as i8 as i16) as u16 as u32;
                    self.d[reg] = (self.d[reg] & 0xFFFF_0000) | v;
                    self.update_nz(v, 16);
                }
                Ok(())
            }

            // JSR <ea>
            _ if (op & 0xFFC0) == 0x4E80 => {
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, Size::Long)?;
                let target = self.calc_ea_addr(ea)?;
                self.push_u32(bus, self.pc)?;
                self.pc = target & 0x00FF_FFFF;
                Ok(())
            }

            // JMP <ea>
            _ if (op & 0xFFC0) == 0x4EC0 => {
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, Size::Long)?;
                let target = self.calc_ea_addr(ea)?;
                self.pc = target & 0x00FF_FFFF;
                Ok(())
            }

            // LEA <ea>, An
            _ if (op & 0xF1C0) == 0x41C0 => {
                let dst_reg = ((op >> 9) & 0x7) as usize;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, Size::Long)?;
                let addr = self.calc_ea_addr(ea)?;
                self.set_a(dst_reg, addr);
                Ok(())
            }

            // PEA <ea>
            _ if (op & 0xFFC0) == 0x4840 => {
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, Size::Long)?;
                let addr = self.calc_ea_addr(ea)?;
                self.push_u32(bus, addr)?;
                Ok(())
            }

            // CLR.<size> <ea>
            _ if (op & 0xFF00) == 0x4200 && ((op >> 6) & 0x3) != 3 => {
                let size = Self::decode_size(op >> 6).unwrap();
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, size)?;
                self.write_ea(bus, ea, size, 0)?;
                self.update_nz(0, size.bits());
                Ok(())
            }

            // NEG.<size> <ea>
            _ if (op & 0xFF00) == 0x4400 && ((op >> 6) & 0x3) != 3 => {
                let size = Self::decode_size(op >> 6).unwrap();
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, size)?;
                let val = self.read_ea(bus, ea, size)?;
                let res = self.alu_sub(0, val, size);
                self.write_ea(bus, ea, size, res)?;
                Ok(())
            }

            // NOT.<size> <ea>
            _ if (op & 0xFF00) == 0x4600 && ((op >> 6) & 0x3) != 3 => {
                let size = Self::decode_size(op >> 6).unwrap();
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, size)?;
                let val = self.read_ea(bus, ea, size)?;
                let res = self.alu_not(val, size);
                self.write_ea(bus, ea, size, res)?;
                Ok(())
            }

            // TST.<size> <ea>
            _ if (op & 0xFF00) == 0x4A00 && ((op >> 6) & 0x3) != 3 => {
                let size = Self::decode_size(op >> 6).unwrap();
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let ea = self.resolve_ea(bus, mode, reg, size)?;
                let val = self.read_ea(bus, ea, size)?;
                self.update_nz(val, size.bits());
                Ok(())
            }

            // MOVEM.<size> <regs>, <ea> / <ea>, <regs> (0100 1d00 1s mmm rrr)
            _ if (op & 0xFB80) == 0x4880 => {
                let mem_to_reg = (op & 0x0400) != 0;
                let size = if (op & 0x0040) != 0 { Size::Long } else { Size::Word };
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;
                let mask = self.fetch_u16(bus)?;

                if !mem_to_reg && mode == 4 {
                    // Register-to-memory with -(An): mask bit 0 = A7 .. bit 15 = D0
                    let mut addr = self.get_a(reg as usize);
                    for i in 0..16 {
                        if (mask & (1 << i)) != 0 {
                            addr = addr.wrapping_sub(size.bytes());
                            let val = if i < 8 {
                                self.get_a(7 - i)
                            } else {
                                self.d[15 - i]
                            };
                            match size {
                                Size::Word => bus.write_u16(addr, val as u16)?,
                                Size::Long => bus.write_u32(addr, val)?,
                                _ => unreachable!(),
                            }
                        }
                    }
                    self.set_a(reg as usize, addr);
                } else if mem_to_reg && mode == 3 {
                    // Memory-to-register with (An)+: mask bit 0 = D0 .. bit 15 = A7
                    let mut addr = self.get_a(reg as usize);
                    for i in 0..16 {
                        if (mask & (1 << i)) != 0 {
                            let val = match size {
                                Size::Word => (bus.read_u16(addr)? as i16 as i32) as u32,
                                Size::Long => bus.read_u32(addr)?,
                                _ => unreachable!(),
                            };
                            addr = addr.wrapping_add(size.bytes());
                            if i < 8 {
                                self.d[i] = val;
                            } else {
                                self.set_a(i - 8, val);
                            }
                        }
                    }
                    self.set_a(reg as usize, addr);
                } else {
                    let ea = self.resolve_ea(bus, mode, reg, size)?;
                    let mut addr = self.calc_ea_addr(ea)?;
                    for i in 0..16 {
                        if (mask & (1 << i)) != 0 {
                            if mem_to_reg {
                                let val = match size {
                                    Size::Word => (bus.read_u16(addr)? as i16 as i32) as u32,
                                    Size::Long => bus.read_u32(addr)?,
                                    _ => unreachable!(),
                                };
                                if i < 8 { self.d[i] = val; } else { self.set_a(i - 8, val); }
                            } else {
                                let val = if i < 8 { self.d[i] } else { self.get_a(i - 8) };
                                match size {
                                    Size::Word => bus.write_u16(addr, val as u16)?,
                                    Size::Long => bus.write_u32(addr, val)?,
                                    _ => unreachable!(),
                                }
                            }
                            addr = addr.wrapping_add(size.bytes());
                        }
                    }
                }
                Ok(())
            }

            // Immediate ALU group (0000 op 0 ss mmm rrr): ORI, ANDI, SUBI, ADDI, EORI, CMPI
            _ if (op & 0xF100) == 0x0000
                && matches!((op >> 9) & 0x7, 0 | 1 | 2 | 3 | 5 | 6)
                && ((op >> 6) & 0x3) != 3 =>
            {
                let sub_op = (op >> 9) & 0x7;
                let size = Self::decode_size(op >> 6).unwrap();
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                let imm = match size {
                    Size::Byte => (self.fetch_u16(bus)? & 0x00FF) as u32,
                    Size::Word => self.fetch_u16(bus)? as u32,
                    Size::Long => self.fetch_u32(bus)?,
                };
                let ea = self.resolve_ea(bus, mode, reg, size)?;
                let dst = self.read_ea(bus, ea, size)?;

                match sub_op {
                    0 => { let r = self.alu_or(dst, imm, size); self.write_ea(bus, ea, size, r)?; }
                    1 => { let r = self.alu_and(dst, imm, size); self.write_ea(bus, ea, size, r)?; }
                    2 => { let r = self.alu_sub(dst, imm, size); self.write_ea(bus, ea, size, r)?; }
                    3 => { let r = self.alu_add(dst, imm, size); self.write_ea(bus, ea, size, r)?; }
                    5 => { let r = self.alu_eor(dst, imm, size); self.write_ea(bus, ea, size, r)?; }
                    6 => { self.alu_cmp(dst, imm, size); }
                    _ => unreachable!(),
                }
                Ok(())
            }

            // MOVE.B / MOVE.W / MOVE.L / MOVEA.W / MOVEA.L
            _ if (op & 0xC000) == 0x0000 && ((op >> 12) & 0x3) != 0 => {
                let size = match (op >> 12) & 0x3 {
                    1 => Size::Byte,
                    3 => Size::Word,
                    2 => Size::Long,
                    _ => unreachable!(),
                };
                let dst_reg = ((op >> 9) & 0x7) as u8;
                let dst_mode = ((op >> 6) & 0x7) as u8;
                let src_mode = ((op >> 3) & 0x7) as u8;
                let src_reg = (op & 0x7) as u8;

                let src_ea = self.resolve_ea(bus, src_mode, src_reg, size)?;
                let val = self.read_ea(bus, src_ea, size)?;
                let dst_ea = self.resolve_ea(bus, dst_mode, dst_reg, size)?;
                self.write_ea(bus, dst_ea, size, val)?;

                if dst_mode != 1 {
                    self.update_nz(val, size.bits());
                }
                Ok(())
            }

            // ADDQ / SUBQ / DBcc (0101 ...)
            _ if (op & 0xF000) == 0x5000 => {
                if ((op >> 6) & 0x3) == 3 {
                    // DBcc Dn, disp16 (0101 cond 1100 1rrr)
                    if ((op >> 3) & 0x7) == 1 {
                        let cond = ((op >> 8) & 0x0F) as u8;
                        let reg = (op & 0x7) as usize;
                        let base_pc = self.pc;
                        let disp = self.fetch_u16(bus)? as i16 as i32;
                        if !self.eval_condition(cond) {
                            let count = (self.d[reg] as u16).wrapping_sub(1);
                            self.d[reg] = (self.d[reg] & 0xFFFF_0000) | (count as u32);
                            if count != 0xFFFF {
                                self.pc = (base_pc as i32).wrapping_add(disp) as u32 & 0x00FF_FFFF;
                            }
                        }
                        return Ok(());
                    }
                    return Err(CpuError::IllegalInstruction(op, inst_pc));
                }

                let size = Self::decode_size(op >> 6).unwrap();
                let mut imm = ((op >> 9) & 0x7) as u32;
                if imm == 0 {
                    imm = 8;
                }
                let is_sub = (op & 0x0100) != 0;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                let ea = self.resolve_ea(bus, mode, reg, size)?;
                if let Ea::AddrReg(r) = ea {
                    // ADDQ/SUBQ on An operates on full 32-bit address and never modifies flags
                    let cur = self.get_a(r);
                    let next = if is_sub { cur.wrapping_sub(imm) } else { cur.wrapping_add(imm) };
                    self.set_a(r, next);
                } else {
                    let dst = self.read_ea(bus, ea, size)?;
                    let res = if is_sub {
                        self.alu_sub(dst, imm, size)
                    } else {
                        self.alu_add(dst, imm, size)
                    };
                    self.write_ea(bus, ea, size, res)?;
                }
                Ok(())
            }

            // BRA / BSR / All 14 Bcc Conditional Branches
            _ if (op & 0xF000) == 0x6000 => {
                let cond = ((op >> 8) & 0x0F) as u8;
                let disp8 = (op & 0x00FF) as i8;
                let base_pc = self.pc;
                let offset = if disp8 == 0 {
                    self.fetch_u16(bus)? as i16 as i32
                } else {
                    disp8 as i32
                };

                if cond == 0x1 {
                    self.push_u32(bus, self.pc)?;
                    self.pc = (base_pc as i32).wrapping_add(offset) as u32 & 0x00FF_FFFF;
                } else if self.eval_condition(cond) {
                    self.pc = (base_pc as i32).wrapping_add(offset) as u32 & 0x00FF_FFFF;
                }
                Ok(())
            }

            // MOVEQ #data8, Dn
            _ if (op & 0xF100) == 0x7000 => {
                let reg = ((op >> 9) & 0x7) as usize;
                let imm = (op & 0x00FF) as i8 as i32 as u32;
                self.d[reg] = imm;
                self.update_nz(imm, 32);
                Ok(())
            }

            // OR / DIVU / DIVS (1000 ...)
            _ if (op & 0xF000) == 0x8000 => {
                let dn = ((op >> 9) & 0x7) as usize;
                let opmode = (op >> 6) & 0x7;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                match opmode {
                    3 => {
                        // DIVU <ea>, Dn (32-bit / 16-bit unsigned -> rem:quot)
                        let ea = self.resolve_ea(bus, mode, reg, Size::Word)?;
                        let divisor = self.read_ea(bus, ea, Size::Word)?;
                        if divisor == 0 {
                            return Err(CpuError::DivisionByZero(inst_pc));
                        }
                        let dividend = self.d[dn];
                        let quot = dividend / divisor;
                        let rem = dividend % divisor;
                        self.sr &= !(SR_OVERFLOW | SR_CARRY | SR_ZERO | SR_NEGATIVE);
                        if quot > 0xFFFF {
                            self.sr |= SR_OVERFLOW;
                        } else {
                            self.d[dn] = (rem << 16) | (quot & 0xFFFF);
                            self.update_nz(quot, 16);
                        }
                        Ok(())
                    }
                    7 => {
                        // DIVS <ea>, Dn (32-bit / 16-bit signed -> rem:quot)
                        let ea = self.resolve_ea(bus, mode, reg, Size::Word)?;
                        let divisor = self.read_ea(bus, ea, Size::Word)? as u16 as i16 as i32;
                        if divisor == 0 {
                            return Err(CpuError::DivisionByZero(inst_pc));
                        }
                        let dividend = self.d[dn] as i32;
                        let quot = dividend / divisor;
                        let rem = dividend % divisor;
                        self.sr &= !(SR_OVERFLOW | SR_CARRY | SR_ZERO | SR_NEGATIVE);
                        if !(-32768..=32767).contains(&quot) {
                            self.sr |= SR_OVERFLOW;
                        } else {
                            self.d[dn] = (((rem as u16) as u32) << 16) | ((quot as u16) as u32);
                            self.update_nz(quot as u32, 16);
                        }
                        Ok(())
                    }
                    0 | 1 | 2 => {
                        let size = Self::decode_size(opmode).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let src = self.read_ea(bus, ea, size)?;
                        let res = self.alu_or(self.d[dn], src, size);
                        self.d[dn] = (self.d[dn] & !size.mask()) | res;
                        Ok(())
                    }
                    4 | 5 | 6 => {
                        let size = Self::decode_size(opmode - 4).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let dst = self.read_ea(bus, ea, size)?;
                        let res = self.alu_or(dst, self.d[dn], size);
                        self.write_ea(bus, ea, size, res)?;
                        Ok(())
                    }
                    _ => Err(CpuError::IllegalInstruction(op, inst_pc)),
                }
            }

            // SUB / SUBA (1001 ...)
            _ if (op & 0xF000) == 0x9000 => {
                let reg_x = ((op >> 9) & 0x7) as usize;
                let opmode = (op >> 6) & 0x7;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                match opmode {
                    3 | 7 => {
                        // SUBA.W / SUBA.L <ea>, An
                        let size = if opmode == 3 { Size::Word } else { Size::Long };
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let raw = self.read_ea(bus, ea, size)?;
                        let src = if size == Size::Word { (raw as u16 as i16 as i32) as u32 } else { raw };
                        self.set_a(reg_x, self.get_a(reg_x).wrapping_sub(src));
                        Ok(())
                    }
                    0 | 1 | 2 => {
                        let size = Self::decode_size(opmode).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let src = self.read_ea(bus, ea, size)?;
                        let res = self.alu_sub(self.d[reg_x], src, size);
                        self.d[reg_x] = (self.d[reg_x] & !size.mask()) | res;
                        Ok(())
                    }
                    4 | 5 | 6 => {
                        let size = Self::decode_size(opmode - 4).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let dst = self.read_ea(bus, ea, size)?;
                        let res = self.alu_sub(dst, self.d[reg_x], size);
                        self.write_ea(bus, ea, size, res)?;
                        Ok(())
                    }
                    _ => unreachable!(),
                }
            }

            // CMP / CMPA / EOR (1011 ...)
            _ if (op & 0xF000) == 0xB000 => {
                let reg_x = ((op >> 9) & 0x7) as usize;
                let opmode = (op >> 6) & 0x7;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                match opmode {
                    3 | 7 => {
                        // CMPA.W / CMPA.L <ea>, An
                        let size = if opmode == 3 { Size::Word } else { Size::Long };
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let raw = self.read_ea(bus, ea, size)?;
                        let src = if size == Size::Word { (raw as u16 as i16 as i32) as u32 } else { raw };
                        self.alu_cmp(self.get_a(reg_x), src, Size::Long);
                        Ok(())
                    }
                    0 | 1 | 2 => {
                        // CMP <ea>, Dn
                        let size = Self::decode_size(opmode).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let src = self.read_ea(bus, ea, size)?;
                        self.alu_cmp(self.d[reg_x], src, size);
                        Ok(())
                    }
                    4 | 5 | 6 => {
                        // EOR Dn, <ea>
                        let size = Self::decode_size(opmode - 4).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let dst = self.read_ea(bus, ea, size)?;
                        let res = self.alu_eor(dst, self.d[reg_x], size);
                        self.write_ea(bus, ea, size, res)?;
                        Ok(())
                    }
                    _ => unreachable!(),
                }
            }

            // AND / MULU / MULS (1100 ...)
            _ if (op & 0xF000) == 0xC000 => {
                let dn = ((op >> 9) & 0x7) as usize;
                let opmode = (op >> 6) & 0x7;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                match opmode {
                    3 => {
                        // MULU <ea>, Dn (16x16 -> 32 unsigned)
                        let ea = self.resolve_ea(bus, mode, reg, Size::Word)?;
                        let src = self.read_ea(bus, ea, Size::Word)?;
                        let res = (self.d[dn] & 0xFFFF) * (src & 0xFFFF);
                        self.d[dn] = res;
                        self.update_nz(res, 32);
                        Ok(())
                    }
                    7 => {
                        // MULS <ea>, Dn (16x16 -> 32 signed)
                        let ea = self.resolve_ea(bus, mode, reg, Size::Word)?;
                        let src = self.read_ea(bus, ea, Size::Word)? as u16 as i16 as i32;
                        let dst = self.d[dn] as u16 as i16 as i32;
                        let res = (dst * src) as u32;
                        self.d[dn] = res;
                        self.update_nz(res, 32);
                        Ok(())
                    }
                    0 | 1 | 2 => {
                        let size = Self::decode_size(opmode).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let src = self.read_ea(bus, ea, size)?;
                        let res = self.alu_and(self.d[dn], src, size);
                        self.d[dn] = (self.d[dn] & !size.mask()) | res;
                        Ok(())
                    }
                    4 | 5 | 6 => {
                        let size = Self::decode_size(opmode - 4).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let dst = self.read_ea(bus, ea, size)?;
                        let res = self.alu_and(dst, self.d[dn], size);
                        self.write_ea(bus, ea, size, res)?;
                        Ok(())
                    }
                    _ => unreachable!(),
                }
            }

            // ADD / ADDA (1101 ...)
            _ if (op & 0xF000) == 0xD000 => {
                let reg_x = ((op >> 9) & 0x7) as usize;
                let opmode = (op >> 6) & 0x7;
                let mode = ((op >> 3) & 0x7) as u8;
                let reg = (op & 0x7) as u8;

                match opmode {
                    3 | 7 => {
                        // ADDA.W / ADDA.L <ea>, An
                        let size = if opmode == 3 { Size::Word } else { Size::Long };
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let raw = self.read_ea(bus, ea, size)?;
                        let src = if size == Size::Word { (raw as u16 as i16 as i32) as u32 } else { raw };
                        self.set_a(reg_x, self.get_a(reg_x).wrapping_add(src));
                        Ok(())
                    }
                    0 | 1 | 2 => {
                        let size = Self::decode_size(opmode).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let src = self.read_ea(bus, ea, size)?;
                        let res = self.alu_add(self.d[reg_x], src, size);
                        self.d[reg_x] = (self.d[reg_x] & !size.mask()) | res;
                        Ok(())
                    }
                    4 | 5 | 6 => {
                        let size = Self::decode_size(opmode - 4).unwrap();
                        let ea = self.resolve_ea(bus, mode, reg, size)?;
                        let dst = self.read_ea(bus, ea, size)?;
                        let res = self.alu_add(dst, self.d[reg_x], size);
                        self.write_ea(bus, ea, size, res)?;
                        Ok(())
                    }
                    _ => unreachable!(),
                }
            }

            // Shift / Rotate Register Group: ASL, ASR, LSL, LSR (1110 cnt dr ss i_r type reg)
            _ if (op & 0xF000) == 0xE000 && ((op >> 6) & 0x3) != 3 => {
                let size = Self::decode_size(op >> 6).unwrap();
                let is_left = (op & 0x0100) != 0;
                let reg_count = (op & 0x0020) != 0;
                let shift_type = (op >> 3) & 0x3;
                let dn = (op & 0x7) as usize;
                let count_field = ((op >> 9) & 0x7) as u32;

                let count = if reg_count {
                    self.d[count_field as usize] & 63
                } else if count_field == 0 {
                    8
                } else {
                    count_field
                };

                let val = self.d[dn];
                let res = match (shift_type, is_left) {
                    (0, true) | (1, true) => self.alu_lsl(val, count, size),  // ASL / LSL
                    (0, false) => self.alu_asr(val, count, size),             // ASR
                    (1, false) => self.alu_lsr(val, count, size),             // LSR
                    _ => return Err(CpuError::IllegalInstruction(op, inst_pc)),
                };
                self.d[dn] = (self.d[dn] & !size.mask()) | res;
                Ok(())
            }

            _ => Err(CpuError::IllegalInstruction(op, inst_pc)),
        }
    }
}