use crate::bus::{Bus, BusError, Unit68Bus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CpuError {
    Bus(BusError),
    IllegalInstruction(u16),
    AddressError(u32),
    Halted,
}

impl From<BusError> for CpuError {
    fn from(e: BusError) -> Self {
        CpuError::Bus(e)
    }
}

pub struct M68k {
    pub d: [u32; 8],
    pub a: [u32; 8], // a[7] = active stack pointer (SSP in supervisor mode)
    pub pc: u32,
    pub sr: u16,
    pub stopped: bool,
}

impl M68k {
    pub fn new() -> Self {
        Self {
            d: [0; 8],
            a: [0; 8],
            pc: 0,
            sr: 0x2700,
            stopped: false,
        }
    }

    pub fn reset(&mut self, bus: &mut Unit68Bus) -> Result<(), CpuError> {
        self.d = [0; 8];
        self.a = [0; 8];
        self.sr = 0x2700;
        self.stopped = false;
        self.a[7] = bus.read_u32(0x000000)?;
        self.pc = bus.read_u32(0x000004)?;
        Ok(())
    }

    #[inline]
    fn fetch_u16(&mut self, bus: &mut Unit68Bus) -> Result<u16, CpuError> {
        let val = bus.read_u16(self.pc)?;
        self.pc = self.pc.wrapping_add(2);
        Ok(val)
    }

    #[inline]
    fn fetch_u32(&mut self, bus: &mut Unit68Bus) -> Result<u32, CpuError> {
        let val = bus.read_u32(self.pc)?;
        self.pc = self.pc.wrapping_add(4);
        Ok(val)
    }

    #[inline]
    fn set_nz_l(&mut self, val: u32) {
        self.sr &= !0x000F;
        if val == 0 {
            self.sr |= 0x0004; // Z
        }
        if (val & 0x8000_0000) != 0 {
            self.sr |= 0x0008; // N
        }
    }

    #[inline]
    fn set_nz_w(&mut self, val: u16) {
        self.sr &= !0x000F;
        if val == 0 {
            self.sr |= 0x0004;
        }
        if (val & 0x8000) != 0 {
            self.sr |= 0x0008;
        }
    }

    #[inline]
    fn set_nz_b(&mut self, val: u8) {
        self.sr &= !0x000F;
        if val == 0 {
            self.sr |= 0x0004;
        }
        if (val & 0x80) != 0 {
            self.sr |= 0x0008;
        }
    }

    #[inline]
    fn flag_z(&self) -> bool {
        (self.sr & 0x0004) != 0
    }

    #[inline]
    fn flag_n(&self) -> bool {
        (self.sr & 0x0008) != 0
    }

    #[inline]
    fn flag_v(&self) -> bool {
        (self.sr & 0x0002) != 0
    }

    #[inline]
    fn flag_c(&self) -> bool {
        (self.sr & 0x0001) != 0
    }

    fn eval_cond(&self, cc: u16) -> bool {
        match cc & 0xF {
            0x0 => true,                                               // T
            0x1 => false,                                              // F
            0x2 => !self.flag_c() && !self.flag_z(),                   // HI
            0x3 => self.flag_c() || self.flag_z(),                     // LS
            0x4 => !self.flag_c(),                                     // CC / HS
            0x5 => self.flag_c(),                                      // CS / LO
            0x6 => !self.flag_z(),                                     // NE
            0x7 => self.flag_z(),                                      // EQ
            0x8 => !self.flag_v(),                                     // VC
            0x9 => self.flag_v(),                                      // VS
            0xA => !self.flag_n(),                                     // PL
            0xB => self.flag_n(),                                      // MI
            0xC => self.flag_n() == self.flag_v(),                     // GE
            0xD => self.flag_n() != self.flag_v(),                     // LT
            0xE => !self.flag_z() && (self.flag_n() == self.flag_v()), // GT
            0xF => self.flag_z() || (self.flag_n() != self.flag_v()),  // LE
            _ => unreachable!(),
        }
    }

    pub fn trigger_autovector_irq(&mut self, level: u8, bus: &mut Unit68Bus) -> Result<bool, CpuError> {
        let level = level & 0x07;
        if level == 0 {
            return Ok(false);
        }
        let current_mask = ((self.sr >> 8) & 0x07) as u8;
        if level != 7 && level <= current_mask {
            return Ok(false);
        }

        self.stopped = false;
        let old_sr = self.sr;

        // Enter supervisor mode and raise interrupt priority mask
        self.sr |= 0x2000;
        self.sr = (self.sr & !0x0700) | ((level as u16) << 8);

        // Push 6-byte exception stack frame: PC (long), SR (word)
        self.a[7] = self.a[7].wrapping_sub(4);
        bus.write_u32(self.a[7], self.pc)?;
        self.a[7] = self.a[7].wrapping_sub(2);
        bus.write_u16(self.a[7], old_sr)?;

        // Autovectors 25..=31 sit at 0x000064..=0x00007C
        let vec_addr = 0x000060 + (level as u32) * 4;
        self.pc = bus.read_u32(vec_addr)?;
        Ok(true)
    }

    pub fn step(&mut self, bus: &mut Unit68Bus) -> Result<(), CpuError> {
        if self.stopped {
            return Ok(());
        }

        let op = self.fetch_u16(bus)?;

        match op {
            // NOP
            0x4E71 => Ok(()),

            // STOP #imm
            0x4E72 => {
                let imm = self.fetch_u16(bus)?;
                self.sr = imm;
                if (imm & 0x0700) == 0x0700 {
                    return Err(CpuError::Halted);
                }
                self.stopped = true;
                Ok(())
            }

            // MOVE #imm, SR
            0x46FC => {
                let imm = self.fetch_u16(bus)?;
                self.sr = imm;
                Ok(())
            }

            // RTS
            0x4E75 => {
                let ret = bus.read_u32(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(4);
                self.pc = ret;
                Ok(())
            }

            // RTE
            0x4E73 => {
                let saved_sr = bus.read_u16(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(2);
                let saved_pc = bus.read_u32(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(4);
                self.sr = saved_sr;
                self.pc = saved_pc;
                Ok(())
            }

            // TRAP #vector (0..15)
            0x4E40..=0x4E4F => {
                let vec_num = (op & 0x000F) as u32;
                let vec_addr = (32 + vec_num) * 4;
                let old_sr = self.sr;
                self.sr |= 0x2000;
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], self.pc)?;
                self.a[7] = self.a[7].wrapping_sub(2);
                bus.write_u16(self.a[7], old_sr)?;
                self.pc = bus.read_u32(vec_addr)?;
                Ok(())
            }

            // LINK An, #disp16
            0x4E50..=0x4E57 => {
                let reg = (op & 0x7) as usize;
                let disp = self.fetch_u16(bus)? as i16 as i32;
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], self.a[reg])?;
                self.a[reg] = self.a[7];
                self.a[7] = self.a[7].wrapping_add(disp as u32);
                Ok(())
            }

            // UNLK An
            0x4E58..=0x4E5F => {
                let reg = (op & 0x7) as usize;
                self.a[7] = self.a[reg];
                self.a[reg] = bus.read_u32(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(4);
                Ok(())
            }

            // MOVEM.L regs, -(A7)
            0x48E7 => {
                let mask = self.fetch_u16(bus)?;
                for bit in 0..16 {
                    if (mask & (1 << bit)) != 0 {
                        let reg_idx = 15 - bit;
                        let val = if reg_idx < 8 {
                            self.d[reg_idx]
                        } else {
                            self.a[reg_idx - 8]
                        };
                        self.a[7] = self.a[7].wrapping_sub(4);
                        bus.write_u32(self.a[7], val)?;
                    }
                }
                Ok(())
            }

            // MOVEM.L (A7)+, regs
            0x4CDF => {
                let mask = self.fetch_u16(bus)?;
                for bit in 0..16 {
                    if (mask & (1 << bit)) != 0 {
                        let val = bus.read_u32(self.a[7])?;
                        self.a[7] = self.a[7].wrapping_add(4);
                        if bit < 8 {
                            self.d[bit] = val;
                        } else {
                            self.a[bit - 8] = val;
                        }
                    }
                }
                Ok(())
            }

            // JSR (A0)
            0x4E90 => {
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], self.pc)?;
                self.pc = self.a[0];
                Ok(())
            }

            // JSR abs.l
            0x4EB9 => {
                let target = self.fetch_u32(bus)?;
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], self.pc)?;
                self.pc = target;
                Ok(())
            }

            // LEA d16(PC), A0
            0x41FA => {
                let base_pc = self.pc;
                let disp = self.fetch_u16(bus)? as i16 as i32;
                self.a[0] = base_pc.wrapping_add(disp as u32);
                Ok(())
            }

            // LEA d16(A7), A7
            0x4FEF => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                self.a[7] = self.a[7].wrapping_add(disp as u32);
                Ok(())
            }

            // EXT.W D0 / EXT.L D0
            0x4880 => {
                let v = (self.d[0] as u8 as i8 as i16) as u16;
                self.d[0] = (self.d[0] & 0xFFFF_0000) | (v as u32);
                self.set_nz_w(v);
                Ok(())
            }
            0x48C0 => {
                let v = (self.d[0] as u16 as i16 as i32) as u32;
                self.d[0] = v;
                self.set_nz_l(v);
                Ok(())
            }

            // MOVE.L #imm, Dn (D0..D7)
            0x203C | 0x223C | 0x243C | 0x263C | 0x283C | 0x2A3C | 0x2C3C | 0x2E3C => {
                let dn = ((op >> 9) & 0x7) as usize;
                let imm = self.fetch_u32(bus)?;
                self.d[dn] = imm;
                self.set_nz_l(imm);
                Ok(())
            }

            // MOVEA.L #imm, An
            0x207C | 0x227C | 0x247C | 0x267C | 0x287C | 0x2A7C | 0x2C7C | 0x2E7C => {
                let an = ((op >> 9) & 0x7) as usize;
                let imm = self.fetch_u32(bus)?;
                self.a[an] = imm;
                Ok(())
            }

            // MOVEA.L d16(A6), A0
            0x206E => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let addr = self.a[6].wrapping_add(disp as u32);
                self.a[0] = bus.read_u32(addr)?;
                Ok(())
            }

            // MOVE.L d16(A6), D0
            0x202E => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let addr = self.a[6].wrapping_add(disp as u32);
                let val = bus.read_u32(addr)?;
                self.d[0] = val;
                self.set_nz_l(val);
                Ok(())
            }

            // MOVE.L D0, d16(A6)
            0x2D40 => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let addr = self.a[6].wrapping_add(disp as u32);
                bus.write_u32(addr, self.d[0])?;
                self.set_nz_l(self.d[0]);
                Ok(())
            }

            // MOVE.L Dn, -(A7)
            0x2F00..=0x2F07 => {
                let dn = (op & 0x7) as usize;
                let val = self.d[dn];
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], val)?;
                self.set_nz_l(val);
                Ok(())
            }

            // MOVE.L (A7)+, Dn
            0x201F | 0x221F | 0x241F | 0x261F | 0x281F | 0x2A1F | 0x2C1F | 0x2E1F => {
                let dn = ((op >> 9) & 0x7) as usize;
                let val = bus.read_u32(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(4);
                self.d[dn] = val;
                self.set_nz_l(val);
                Ok(())
            }

            // MOVEA.L (A7)+, A0
            0x205F => {
                let val = bus.read_u32(self.a[7])?;
                self.a[7] = self.a[7].wrapping_add(4);
                self.a[0] = val;
                Ok(())
            }

            // MOVEA.L D0, A0
            0x2040 => {
                self.a[0] = self.d[0];
                Ok(())
            }

            // MOVE.L A0, D0
            0x2008 => {
                self.d[0] = self.a[0];
                self.set_nz_l(self.d[0]);
                Ok(())
            }

            // MOVE.L D0, D1
            0x2200 => {
                self.d[1] = self.d[0];
                self.set_nz_l(self.d[1]);
                Ok(())
            }

            // MOVE.B / MOVE.W / MOVE.L (A0), D0
            0x1010 => {
                let v = bus.read_u8(self.a[0])?;
                self.d[0] = (self.d[0] & 0xFFFF_FF00) | (v as u32);
                self.set_nz_b(v);
                Ok(())
            }
            0x3010 => {
                let v = bus.read_u16(self.a[0])?;
                self.d[0] = (self.d[0] & 0xFFFF_0000) | (v as u32);
                self.set_nz_w(v);
                Ok(())
            }
            0x2010 => {
                let v = bus.read_u32(self.a[0])?;
                self.d[0] = v;
                self.set_nz_l(v);
                Ok(())
            }

            // MOVE.B / MOVE.W / MOVE.L D0, (A0)
            0x1080 => {
                let v = self.d[0] as u8;
                bus.write_u8(self.a[0], v)?;
                self.set_nz_b(v);
                Ok(())
            }
            0x3080 => {
                let v = self.d[0] as u16;
                bus.write_u16(self.a[0], v)?;
                self.set_nz_w(v);
                Ok(())
            }
            0x2080 => {
                let v = self.d[0];
                bus.write_u32(self.a[0], v)?;
                self.set_nz_l(v);
                Ok(())
            }

            // ADD.L D1, D0
            0xD081 => {
                let (res, carry) = self.d[0].overflowing_add(self.d[1]);
                self.d[0] = res;
                self.set_nz_l(res);
                if carry {
                    self.sr |= 0x0011;
                }
                Ok(())
            }

            // SUB.L D1, D0
            0x9081 => {
                let (res, borrow) = self.d[0].overflowing_sub(self.d[1]);
                self.d[0] = res;
                self.set_nz_l(res);
                if borrow {
                    self.sr |= 0x0011;
                }
                Ok(())
            }

            // MULU.W D1, D0
            0xC0C1 => {
                let res = (self.d[0] & 0xFFFF).wrapping_mul(self.d[1] & 0xFFFF);
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // AND.L D1, D0
            0xC081 => {
                let res = self.d[0] & self.d[1];
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // ANDI.L #imm, D0
            0x0280 => {
                let imm = self.fetch_u32(bus)?;
                self.d[0] &= imm;
                self.set_nz_l(self.d[0]);
                Ok(())
            }

            // OR.L D1, D0
            0x8081 => {
                let res = self.d[0] | self.d[1];
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // EOR.L D1, D0
            0xB380 => {
                let res = self.d[0] ^ self.d[1];
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // LSL.L D1, D0
            0xE3A8 => {
                let shift = self.d[1] & 63;
                let res = if shift >= 32 { 0 } else { self.d[0] << shift };
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // LSR.L D1, D0
            0xE2A8 => {
                let shift = self.d[1] & 63;
                let res = if shift >= 32 { 0 } else { self.d[0] >> shift };
                self.d[0] = res;
                self.set_nz_l(res);
                Ok(())
            }

            // CMP.L D1, D0 (computes D0 - D1)
            0xB081 => {
                let a = self.d[0];
                let b = self.d[1];
                let (res, borrow) = a.overflowing_sub(b);
                let overflow = ((a ^ b) & (a ^ res) & 0x8000_0000) != 0;
                self.sr &= !0x000F;
                if res == 0 {
                    self.sr |= 0x0004;
                }
                if (res & 0x8000_0000) != 0 {
                    self.sr |= 0x0008;
                }
                if overflow {
                    self.sr |= 0x0002;
                }
                if borrow {
                    self.sr |= 0x0001;
                }
                Ok(())
            }

            // TST.L D0 / TST.L D1
            0x4A80 => {
                self.set_nz_l(self.d[0]);
                Ok(())
            }
            0x4A81 => {
                self.set_nz_l(self.d[1]);
                Ok(())
            }

            // Scc D0 (0x50C0..=0x5FC0)
            0x50C0..=0x5FC0 if (op & 0xF0FF) == 0x50C0 => {
                let cc = (op >> 8) & 0xF;
                let byte = if self.eval_cond(cc) { 0xFF } else { 0x00 };
                self.d[0] = (self.d[0] & 0xFFFF_FF00) | (byte as u32);
                Ok(())
            }

            // Bcc / BRA (0x6000..=0x6FFF)
            0x6000..=0x6FFF => {
                let cc = (op >> 8) & 0xF;
                let disp8 = (op & 0xFF) as i8;
                let base_pc = self.pc;
                let disp = if disp8 == 0 {
                    self.fetch_u16(bus)? as i16 as i32
                } else {
                    disp8 as i32
                };

                if cc == 0x1 {
                    // BSR
                    self.a[7] = self.a[7].wrapping_sub(4);
                    bus.write_u32(self.a[7], self.pc)?;
                    self.pc = base_pc.wrapping_add(disp as u32);
                } else if self.eval_cond(cc) {
                    self.pc = base_pc.wrapping_add(disp as u32);
                }
                Ok(())
            }

            other => Err(CpuError::IllegalInstruction(other)),
        }
    }
}