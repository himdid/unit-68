use crate::cpu::ea::Size;
use crate::cpu::{M68k, SR_CARRY, SR_EXTEND, SR_NEGATIVE, SR_OVERFLOW, SR_ZERO};

impl M68k {
    /// Addition (`ADD`, `ADDI`, `ADDQ`): updates X, N, Z, V, C
    pub fn alu_add(&mut self, dst: u32, src: u32, size: Size) -> u32 {
        let mask = size.mask();
        let sign = 1u32 << (size.bits() - 1);
        let d = dst & mask;
        let s = src & mask;

        let sum64 = (d as u64) + (s as u64);
        let res = (sum64 as u32) & mask;

        let carry = (sum64 >> size.bits()) != 0;
        let overflow = ((d ^ res) & (s ^ res) & sign) != 0;

        self.sr &= !(SR_EXTEND | SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);
        if carry {
            self.sr |= SR_CARRY | SR_EXTEND;
        }
        if overflow {
            self.sr |= SR_OVERFLOW;
        }
        if res == 0 {
            self.sr |= SR_ZERO;
        }
        if (res & sign) != 0 {
            self.sr |= SR_NEGATIVE;
        }

        res
    }

    /// Subtraction (`SUB`, `SUBI`, `SUBQ`, `NEG`): computes `dst - src`, updates X, N, Z, V, C
    pub fn alu_sub(&mut self, dst: u32, src: u32, size: Size) -> u32 {
        let mask = size.mask();
        let sign = 1u32 << (size.bits() - 1);
        let d = dst & mask;
        let s = src & mask;

        let diff64 = (d as u64).wrapping_sub(s as u64);
        let res = (diff64 as u32) & mask;

        let borrow = d < s;
        let overflow = ((d ^ s) & (d ^ res) & sign) != 0;

        self.sr &= !(SR_EXTEND | SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);
        if borrow {
            self.sr |= SR_CARRY | SR_EXTEND;
        }
        if overflow {
            self.sr |= SR_OVERFLOW;
        }
        if res == 0 {
            self.sr |= SR_ZERO;
        }
        if (res & sign) != 0 {
            self.sr |= SR_NEGATIVE;
        }

        res
    }

    /// Comparison (`CMP`, `CMPA`, `CMPI`): computes `dst - src`, updates N, Z, V, C (preserves X)
    pub fn alu_cmp(&mut self, dst: u32, src: u32, size: Size) {
        let old_x = self.sr & SR_EXTEND;
        self.alu_sub(dst, src, size);
        self.sr = (self.sr & !SR_EXTEND) | old_x;
    }

    /// Bitwise AND (`AND`, `ANDI`): updates N, Z, clears V, C (preserves X)
    pub fn alu_and(&mut self, dst: u32, src: u32, size: Size) -> u32 {
        let res = (dst & src) & size.mask();
        self.update_nz(res, size.bits());
        res
    }

    /// Bitwise OR (`OR`, `ORI`): updates N, Z, clears V, C (preserves X)
    pub fn alu_or(&mut self, dst: u32, src: u32, size: Size) -> u32 {
        let res = (dst | src) & size.mask();
        self.update_nz(res, size.bits());
        res
    }

    /// Bitwise XOR (`EOR`, `EORI`): updates N, Z, clears V, C (preserves X)
    pub fn alu_eor(&mut self, dst: u32, src: u32, size: Size) -> u32 {
        let res = (dst ^ src) & size.mask();
        self.update_nz(res, size.bits());
        res
    }

    /// Bitwise NOT (`NOT`): updates N, Z, clears V, C (preserves X)
    pub fn alu_not(&mut self, dst: u32, size: Size) -> u32 {
        let res = (!dst) & size.mask();
        self.update_nz(res, size.bits());
        res
    }

    /// Logical Shift Left (`LSL`): updates X, N, Z, C; clears V
    pub fn alu_lsl(&mut self, val: u32, count: u32, size: Size) -> u32 {
        let mask = size.mask();
        let sign = 1u32 << (size.bits() - 1);
        let shift = count & 63;
        let mut res = val & mask;

        self.sr &= !(SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);

        if shift > 0 {
            self.sr &= !SR_EXTEND;
            let last_out = if shift <= size.bits() {
                (res >> (size.bits() - shift)) & 1 != 0
            } else {
                false
            };
            res = if shift >= 32 { 0 } else { (res << shift) & mask };
            if last_out {
                self.sr |= SR_CARRY | SR_EXTEND;
            }
        }

        if res == 0 {
            self.sr |= SR_ZERO;
        }
        if (res & sign) != 0 {
            self.sr |= SR_NEGATIVE;
        }
        res
    }

    /// Logical Shift Right (`LSR`): updates X, N, Z, C; clears V
    pub fn alu_lsr(&mut self, val: u32, count: u32, size: Size) -> u32 {
        let mask = size.mask();
        let sign = 1u32 << (size.bits() - 1);
        let shift = count & 63;
        let mut res = val & mask;

        self.sr &= !(SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);

        if shift > 0 {
            self.sr &= !SR_EXTEND;
            let last_out = if shift <= size.bits() {
                (res >> (shift - 1)) & 1 != 0
            } else {
                false
            };
            res = if shift >= 32 { 0 } else { (res >> shift) & mask };
            if last_out {
                self.sr |= SR_CARRY | SR_EXTEND;
            }
        }

        if res == 0 {
            self.sr |= SR_ZERO;
        }
        if (res & sign) != 0 {
            self.sr |= SR_NEGATIVE;
        }
        res
    }

    /// Arithmetic Shift Right (`ASR`): preserves sign bit, updates X, N, Z, C; clears V
    pub fn alu_asr(&mut self, val: u32, count: u32, size: Size) -> u32 {
        let mask = size.mask();
        let sign = 1u32 << (size.bits() - 1);
        let shift = count & 63;
        let mut res = val & mask;
        let is_neg = (res & sign) != 0;

        self.sr &= !(SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);

        if shift > 0 {
            self.sr &= !SR_EXTEND;
            let last_out = if shift <= size.bits() {
                (res >> (shift - 1)) & 1 != 0
            } else {
                is_neg
            };

            let signed_val = match size {
                Size::Byte => (res as u8 as i8) as i32,
                Size::Word => (res as u16 as i16) as i32,
                Size::Long => res as i32,
            };

            res = if shift >= 32 {
                if is_neg { mask } else { 0 }
            } else {
                ((signed_val >> shift) as u32) & mask
            };

            if last_out {
                self.sr |= SR_CARRY | SR_EXTEND;
            }
        }

        if res == 0 {
            self.sr |= SR_ZERO;
        }
        if (res & sign) != 0 {
            self.sr |= SR_NEGATIVE;
        }
        res
    }
}