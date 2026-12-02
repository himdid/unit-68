#![allow(dead_code)]

use std::collections::VecDeque;
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusError {
    Unmapped(u32),
    ReadOnly(u32),
    AddressError(u32),
}

pub trait Bus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError>;
    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError>;

    /// Big-Endian 16-bit read (Motorola 68000 requires word-aligned addresses)
    fn read_u16(&mut self, addr: u32) -> Result<u16, BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        let hi = self.read_u8(addr)? as u16;
        let lo = self.read_u8(addr + 1)? as u16;
        Ok((hi << 8) | lo)
    }

    /// Big-Endian 16-bit write
    fn write_u16(&mut self, addr: u32, val: u16) -> Result<(), BusError> {
        let addr = addr & 0x00FF_FFFF;
        if addr & 1 != 0 {
            return Err(BusError::AddressError(addr));
        }
        self.write_u8(addr, (val >> 8) as u8)?;
        self.write_u8(addr + 1, (val & 0xFF) as u8)?;
        Ok(())
    }

    /// Big-Endian 32-bit read (two sequential 16-bit bus cycles)
    fn read_u32(&mut self, addr: u32) -> Result<u32, BusError> {
        let hi = self.read_u16(addr)? as u32;
        let lo = self.read_u16(addr.wrapping_add(2))? as u32;
        Ok((hi << 16) | lo)
    }

    /// Big-Endian 32-bit write
    fn write_u32(&mut self, addr: u32, val: u32) -> Result<(), BusError> {
        self.write_u16(addr, (val >> 16) as u16)?;
        self.write_u16(addr.wrapping_add(2), (val & 0xFFFF) as u16)?;
        Ok(())
    }
}

/// UNIT-68 Memory Map (24-bit address bus, 16 MB address space):
/// - `0x000000 ..= 0x00FFFF` : 64 KB Boot ROM (2x AT28C256 EEPROMs)
/// - `0x010000 ..= 0x10FFFF` : 1 MB SRAM (2x AS6C4008 512Kx8 chips)
/// - `0xF00000 ..= 0xF0FFFF` : 64 KB VGA Framebuffer (320x200 8-bit)
/// - `0xFF0000`              : MC6850 ACIA Status / Control Register
/// - `0xFF0002`              : MC6850 ACIA Data Register (RX / TX)
pub struct Unit68Bus {
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub vram: Vec<u8>,
    pub uart_tx: Vec<u8>,
    pub uart_rx: VecDeque<u8>,
}

impl Unit68Bus {
    pub fn new() -> Self {
        Self {
            rom: vec![0; 64 * 1024],
            sram: vec![0; 1024 * 1024],
            vram: vec![0; 64 * 1024],
            uart_tx: Vec::new(),
            uart_rx: VecDeque::new(),
        }
    }

    pub fn load_rom(&mut self, offset: usize, data: &[u8]) {
        let end = (offset + data.len()).min(self.rom.len());
        self.rom[offset..end].copy_from_slice(&data[..end - offset]);
    }
}

impl Bus for Unit68Bus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError> {
        let addr = addr & 0x00FF_FFFF;
        match addr {
            0x00_0000..=0x00_FFFF => Ok(self.rom[addr as usize]),
            0x01_0000..=0x10_FFFF => Ok(self.sram[(addr - 0x01_0000) as usize]),
            0xF0_0000..=0xF0_FFFF => Ok(self.vram[(addr - 0xF0_0000) as usize]),

            // MC6850 ACIA Status Register:
            // Bit 0 (0x01) = RDRF (Receive Data Register Full)
            // Bit 1 (0x02) = TDRE (Transmit Data Register Empty, always ready = 1)
            0xFF_0000 => {
                let rx_ready = if self.uart_rx.is_empty() { 0x00 } else { 0x01 };
                Ok(0x02 | rx_ready)
            }

            // MC6850 ACIA Receive Data Register
            0xFF_0002 => Ok(self.uart_rx.pop_front().unwrap_or(0x00)),

            _ => Err(BusError::Unmapped(addr)),
        }
    }

    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError> {
        let addr = addr & 0x00FF_FFFF;
        match addr {
            0x00_0000..=0x00_FFFF => Err(BusError::ReadOnly(addr)),
            0x01_0000..=0x10_FFFF => {
                self.sram[(addr - 0x01_0000) as usize] = val;
                Ok(())
            }
            0xF0_0000..=0xF0_FFFF => {
                self.vram[(addr - 0xF0_0000) as usize] = val;
                Ok(())
            }

            // MC6850 ACIA Control Register (reset / baud config)
            0xFF_0000 => {
                if val == 0x03 {
                    self.uart_rx.clear();
                }
                Ok(())
            }

            // MC6850 ACIA Transmit Data Register
            0xFF_0002 => {
                self.uart_tx.push(val);
                print!("{}", val as char);
                let _ = io::stdout().flush();
                Ok(())
            }

            _ => Err(BusError::Unmapped(addr)),
        }
    }
}