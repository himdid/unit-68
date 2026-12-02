mod bus;
mod cpu;

use bus::Unit68Bus;
use cpu::{CpuError, M68k};

fn main() {
    let mut bus = Unit68Bus::new();
    let mut cpu = M68k::new();

    // Build a 64 KB ROM image (simulates flashing the AT28C256 EEPROM pair)
    let mut rom = vec![0u8; 64 * 1024];

    // Reset Vectors at 0x000000 (SSP) and 0x000004 (PC) in Big-Endian
    rom[0..4].copy_from_slice(&0x0010_0000u32.to_be_bytes());
    rom[4..8].copy_from_slice(&0x0000_0400u32.to_be_bytes());

    // Boot code at 0x000400:
    //   LEA.L  $00000420, A0     ; 41F9 0000 0420
    //   LEA.L  $00FF0002, A1     ; 43F9 00FF 0002
    // loop:
    //   MOVE.B (A0)+, (A1)       ; 1298  (dst_mode=010 (A1), src_mode=011 (A0)+)
    //   BNE.S  loop (-4)         ; 66FC
    //   STOP   #$2700            ; 4E72 2700
    let boot_code: [u16; 10] = [
        0x41F9, 0x0000, 0x0420,
        0x43F9, 0x00FF, 0x0002,
        0x1298,
        0x66FC,
        0x4E72, 0x2700,
    ];

    for (i, &word) in boot_code.iter().enumerate() {
        let off = 0x0400 + i * 2;
        rom[off..off + 2].copy_from_slice(&word.to_be_bytes());
    }

    let banner = b"UNIT-68 / SLAG OS BOOT OK\r\n\0";
    rom[0x0420..0x0420 + banner.len()].copy_from_slice(banner);

    bus.load_rom(0, &rom);
    cpu.reset(&mut bus).expect("Reset failed");

    loop {
        match cpu.step(&mut bus) {
            Ok(()) => {}
            Err(CpuError::Halted) => {
                println!("[CPU HALTED cleanly at PC=0x{:06X}]", cpu.pc);
                break;
            }
            Err(err) => {
                eprintln!("[CPU FAULT: {:?} at PC=0x{:06X}]", err, cpu.pc);
                break;
            }
        }
    }
}