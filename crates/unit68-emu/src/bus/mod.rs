use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusError {
    AddressError(u32), // Odd address on 16-bit or 32-bit access
    Unmapped(u32),     // No 74LS138 chip select asserted
}

pub trait Bus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError>;
    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError>;

    fn read_u16(&mut self, addr: u32) -> Result<u16, BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        let hi = self.read_u8(addr)? as u16;
        let lo = self.read_u8(addr + 1)? as u16;
        Ok((hi << 8) | lo)
    }

    fn write_u16(&mut self, addr: u32, val: u16) -> Result<(), BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        self.write_u8(addr, (val >> 8) as u8)?;
        self.write_u8(addr + 1, (val & 0xFF) as u8)
    }

    fn read_u32(&mut self, addr: u32) -> Result<u32, BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        let hi = self.read_u16(addr)? as u32;
        let lo = self.read_u16(addr + 2)? as u32;
        Ok((hi << 16) | lo)
    }

    fn write_u32(&mut self, addr: u32, val: u32) -> Result<(), BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        self.write_u16(addr, (val >> 16) as u16)?;
        self.write_u16(addr + 2, (val & 0xFFFF) as u16)
    }
}

/// Hardware bus modeling the UNIT-68 discrete breadboard memory map
pub struct Unit68Bus {
    pub rom: Vec<u8>,          // 0x000000 - 0x00FFFF (64 KB Boot ROM)
    pub ram: Vec<u8>,          // 0x010000 - 0x10FFFF (1 MB SRAM)
    pub vram: Vec<u8>,         // 0xF00000 - 0xF0FA00 (64 KB VGA 320x200x8)
    pub uart_rx: VecDeque<u8>, // MC6850 ACIA RX FIFO
    pub uart_tx: Vec<u8>,      // Captured serial output
}

impl Unit68Bus {
    pub fn new() -> Self {
        Self {
            rom: vec![0; 64 * 1024],
            ram: vec![0; 1024 * 1024],
            vram: vec![0; 64 * 1024],
            uart_rx: VecDeque::new(),
            uart_tx: Vec::new(),
        }
    }

    /// Programs a slice into the Boot ROM image at `offset` (simulates flashing EEPROM)
    pub fn load_rom(&mut self, offset: usize, data: &[u8]) {
        let end = (offset + data.len()).min(self.rom.len());
        if offset < end {
            self.rom[offset..end].copy_from_slice(&data[..end - offset]);
        }
    }
}

impl Bus for Unit68Bus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError> {
        let addr = addr & 0x00FF_FFFF;
        match addr {
            // 64 KB Boot ROM / EEPROM
            0x00_0000..=0x00_FFFF => Ok(self.rom[addr as usize]),

            // 1 MB System SRAM
            0x01_0000..=0x10_FFFF => Ok(self.ram[(addr - 0x01_0000) as usize]),

            // 64 KB VGA Linear Framebuffer
            0xF0_0000..=0xF0_FFFF => Ok(self.vram[(addr - 0xF0_0000) as usize]),

            // MC6850 ACIA Serial UART Status (Bit 0: RDRF, Bit 1: TDRE)
            0xFF_0000 => {
                let rx_ready = if self.uart_rx.is_empty() { 0x00 } else { 0x01 };
                Ok(0x02 | rx_ready)
            }
            // MC6850 ACIA Receive Data Register
            0xFF_0002 => Ok(self.uart_rx.pop_front().unwrap_or(0)),

            _ => Err(BusError::Unmapped(addr)),
        }
    }

    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError> {
        let addr = addr & 0x00FF_FFFF;
        match addr {
            // Boot ROM ignores runtime CPU writes on real hardware
            0x00_0000..=0x00_FFFF => Ok(()),

            // 1 MB System SRAM
            0x01_0000..=0x10_FFFF => {
                self.ram[(addr - 0x01_0000) as usize] = val;
                Ok(())
            }

            // 64 KB VGA Linear Framebuffer
            0xF0_0000..=0xF0_FFFF => {
                self.vram[(addr - 0xF0_0000) as usize] = val;
                Ok(())
            }

            // MC6850 ACIA Control Register
            0xFF_0000 => Ok(()),

            // MC6850 ACIA Transmit Data Register
            0xFF_0002 => {
                self.uart_tx.push(val);
                print!("{}", val as char);
                Ok(())
            }

            _ => Err(BusError::Unmapped(addr)),
        }
    }
}