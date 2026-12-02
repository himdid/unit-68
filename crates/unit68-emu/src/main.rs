mod bus;
mod cpu;

use bus::Unit68Bus;
use cpu::{CpuError, M68k};
use minifb::{Key, Scale, Window, WindowOptions};
use std::io::{self, Read};
use std::sync::mpsc;
use std::thread;

const VGA_WIDTH: usize = 320;
const VGA_HEIGHT: usize = 200;
const VGA_PIXELS: usize = VGA_WIDTH * VGA_HEIGHT;

/// Convert an 8-bit RRRGGGBB byte into a 32-bit 0x00RRGGBB pixel for minifb
#[inline]
fn rgb332_to_argb(byte: u8) -> u32 {
    let r3 = (byte >> 5) & 0x07;
    let g3 = (byte >> 2) & 0x07;
    let b2 = byte & 0x03;

    let r = (r3 as u32 * 255) / 7;
    let g = (g3 as u32 * 255) / 7;
    let b = (b2 as u32 * 255) / 3;

    (r << 16) | (g << 8) | b
}

fn main() {
    let source = include_str!("../../../os/slag/boot.hum");
    let rom = humc::compile_to_m68k_rom(source).expect("HUM compilation failed");

    let mut bus = Unit68Bus::new();
    let mut cpu = M68k::new();

    bus.load_rom(0, &rom);
    cpu.reset(&mut bus).expect("Reset failed");

    // Non-blocking stdin thread feeding the emulated MC6850 ACIA RX FIFO
    let (tx, rx) = mpsc::channel::<u8>();
    thread::spawn(move || {
        let mut stdin = io::stdin();
        let mut buf = [0u8; 1];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(buf[0]).is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Live 320x200 VGA window (3x scaled to 960x600)
    let mut window = Window::new(
        "UNIT-68 VGA Display (320x200 @ 0xF00000)",
        VGA_WIDTH,
        VGA_HEIGHT,
        WindowOptions {
            scale: Scale::X4,
            ..WindowOptions::default()
        },
    )
    .expect("Failed to create VGA window");

    // Cap host refresh at ~60 FPS (also paces the CPU loop cleanly)
    window.set_target_fps(60);

    let mut framebuffer = vec![0u32; VGA_PIXELS];

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // Drain any pending host keystrokes into UART RX (0xFF0002)
        while let Ok(byte) = rx.try_recv() {
            bus.uart_rx.push_back(byte);
        }

        // Execute a frame's worth of 68000 instructions (~16,384 ops per 16.6ms frame)
        for _ in 0..16_384 {
            match cpu.step(&mut bus) {
                Ok(()) => {}
                Err(CpuError::Halted) => {
                    println!("\r\n[CPU HALTED cleanly at PC=0x{:06X}]", cpu.pc);
                    return;
                }
                Err(err) => {
                    eprintln!("\r\n[CPU FAULT: {:?} at PC=0x{:06X}]", err, cpu.pc);
                    return;
                }
            }
        }

        // Blit 64,000 bytes from VRAM (0xF00000..0xF0F9FF) to window framebuffer
        for (dst, &src) in framebuffer.iter_mut().zip(bus.vram[..VGA_PIXELS].iter()) {
            *dst = rgb332_to_argb(src);
        }

        window
            .update_with_buffer(&framebuffer, VGA_WIDTH, VGA_HEIGHT)
            .expect("Failed to update VGA framebuffer");
    }
}