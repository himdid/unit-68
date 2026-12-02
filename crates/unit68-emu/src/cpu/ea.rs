use crate::bus::Bus;
use crate::cpu::{CpuError, M68k};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    #[inline]
    pub fn bytes(self) -> u32 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long => 4,
        }
    }

    #[inline]
    pub fn bits(self) -> u32 {
        self.bytes() * 8
    }

    #[inline]
    pub fn mask(self) -> u32 {
        match self {
            Size::Byte => 0x0000_00FF,
            Size::Word => 0x0000_FFFF,
            Size::Long => 0xFFFF_FFFF,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ea {
    DataReg(usize),        // Dn
    AddrReg(usize),        // An
    AddrInd(u32),          // (An)
    AddrPostInc(usize, u32), // (An)+ (stores reg and resolved address)
    AddrPreDec(usize, u32),  // -(An) (stores reg and resolved address)
    Memory(u32),           // d16(An), d8(An,Xn), xxx.W, xxx.L, d16(PC), d8(PC,Xn)
    Immediate(u32),        // #<data>
}

impl M68k {
    /// Decodes a 6-bit Effective Address (mode: bits 5..3, reg: bits 2..0)
    pub fn resolve_ea<B: Bus>(
        &mut self,
        bus: &mut B,
        mode: u8,
        reg: u8,
        size: Size,
    ) -> Result<Ea, CpuError> {
        let r = (reg & 7) as usize;
        match mode & 7 {
            // 000: Dn
            0 => Ok(Ea::DataReg(r)),

            // 001: An
            1 => Ok(Ea::AddrReg(r)),

            // 010: (An)
            2 => Ok(Ea::AddrInd(self.get_a(r))),

            // 011: (An)+
            3 => {
                let addr = self.get_a(r);
                let step = if r == 7 && size == Size::Byte {
                    2 // 68000 keeps A7 word-aligned even on byte ops
                } else {
                    size.bytes()
                };
                self.set_a(r, addr.wrapping_add(step));
                Ok(Ea::AddrPostInc(r, addr))
            }

            // 100: -(An)
            4 => {
                let step = if r == 7 && size == Size::Byte {
                    2
                } else {
                    size.bytes()
                };
                let addr = self.get_a(r).wrapping_sub(step);
                self.set_a(r, addr);
                Ok(Ea::AddrPreDec(r, addr))
            }

            // 101: d16(An)
            5 => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let base = self.get_a(r) as i32;
                Ok(Ea::Memory(base.wrapping_add(disp) as u32 & 0x00FF_FFFF))
            }

            // 110: d8(An, Xn) Brief Extension Word
            6 => {
                let ext = self.fetch_u16(bus)?;
                let idx = self.eval_brief_ext(ext);
                let disp = (ext & 0x00FF) as i8 as i32;
                let base = self.get_a(r) as i32;
                let addr = base.wrapping_add(disp).wrapping_add(idx) as u32 & 0x00FF_FFFF;
                Ok(Ea::Memory(addr))
            }

            // 111: Special modes selected by `reg`
            7 => match r {
                // 000: xxx.W (Absolute Short, sign-extended to 32-bit)
                0 => {
                    let addr = self.fetch_u16(bus)? as i16 as i32 as u32 & 0x00FF_FFFF;
                    Ok(Ea::Memory(addr))
                }
                // 001: xxx.L (Absolute Long)
                1 => {
                    let addr = self.fetch_u32(bus)? & 0x00FF_FFFF;
                    Ok(Ea::Memory(addr))
                }
                // 010: d16(PC) (PC-Relative with Displacement)
                2 => {
                    let base_pc = self.pc as i32;
                    let disp = self.fetch_u16(bus)? as i16 as i32;
                    Ok(Ea::Memory(base_pc.wrapping_add(disp) as u32 & 0x00FF_FFFF))
                }
                // 011: d8(PC, Xn) (PC-Relative with Index)
                3 => {
                    let base_pc = self.pc as i32;
                    let ext = self.fetch_u16(bus)?;
                    let idx = self.eval_brief_ext(ext);
                    let disp = (ext & 0x00FF) as i8 as i32;
                    let addr = base_pc.wrapping_add(disp).wrapping_add(idx) as u32 & 0x00FF_FFFF;
                    Ok(Ea::Memory(addr))
                }
                // 100: #<data> (Immediate)
                4 => {
                    let val = match size {
                        Size::Byte => (self.fetch_u16(bus)? & 0x00FF) as u32,
                        Size::Word => self.fetch_u16(bus)? as u32,
                        Size::Long => self.fetch_u32(bus)?,
                    };
                    Ok(Ea::Immediate(val))
                }
                _ => Err(CpuError::IllegalInstruction(0xFFFF, self.pc)),
            },

            _ => unreachable!(),
        }
    }

    fn eval_brief_ext(&self, ext: u16) -> i32 {
        let is_addr = (ext & 0x8000) != 0;
        let idx_reg = ((ext >> 12) & 0x7) as usize;
        let is_long = (ext & 0x0800) != 0;

        let raw = if is_addr {
            self.get_a(idx_reg)
        } else {
            self.d[idx_reg]
        };

        if is_long {
            raw as i32
        } else {
            (raw as u16 as i16) as i32
        }
    }

    pub fn read_ea<B: Bus>(&mut self, bus: &mut B, ea: Ea, size: Size) -> Result<u32, CpuError> {
        match ea {
            Ea::DataReg(r) => Ok(self.d[r] & size.mask()),
            Ea::AddrReg(r) => Ok(self.get_a(r) & size.mask()),
            Ea::Immediate(val) => Ok(val & size.mask()),
            Ea::AddrInd(addr)
            | Ea::AddrPostInc(_, addr)
            | Ea::AddrPreDec(_, addr)
            | Ea::Memory(addr) => match size {
                Size::Byte => Ok(bus.read_u8(addr)? as u32),
                Size::Word => Ok(bus.read_u16(addr)? as u32),
                Size::Long => bus.read_u32(addr).map_err(CpuError::from),
            },
        }
    }

    pub fn write_ea<B: Bus>(
        &mut self,
        bus: &mut B,
        ea: Ea,
        size: Size,
        val: u32,
    ) -> Result<(), CpuError> {
        let masked = val & size.mask();
        match ea {
            Ea::DataReg(r) => {
                // 68000 rule: Byte/Word writes to Dn preserve upper bits!
                self.d[r] = (self.d[r] & !size.mask()) | masked;
                Ok(())
            }
            Ea::AddrReg(r) => {
                // 68000 rule: Word writes to An sign-extend to full 32 bits
                let full = if size == Size::Word {
                    (masked as u16 as i16 as i32) as u32
                } else {
                    masked
                };
                self.set_a(r, full);
                Ok(())
            }
            Ea::AddrInd(addr)
            | Ea::AddrPostInc(_, addr)
            | Ea::AddrPreDec(_, addr)
            | Ea::Memory(addr) => match size {
                Size::Byte => bus.write_u8(addr, masked as u8).map_err(CpuError::from),
                Size::Word => bus.write_u16(addr, masked as u16).map_err(CpuError::from),
                Size::Long => bus.write_u32(addr, masked).map_err(CpuError::from),
            },
            Ea::Immediate(_) => Err(CpuError::IllegalInstruction(0xFFFF, self.pc)),
        }
    }

    /// Extracts pure memory address for LEA / PEA / JSR / JMP
    pub fn calc_ea_addr(&self, ea: Ea) -> Result<u32, CpuError> {
        match ea {
            Ea::AddrInd(addr) | Ea::Memory(addr) => Ok(addr),
            _ => Err(CpuError::IllegalInstruction(0xFFFF, self.pc)),
        }
    }
}