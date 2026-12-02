mod bus;
mod cpu;

use bus::Unit68Bus;
use cpu::{CpuError, M68k};
use minifb::{InputCallback, Key, Scale, Window, WindowOptions};
use std::io::{self, Read};
use std::sync::{mpsc, Arc, Mutex};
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

/// Captures typed characters from the minifb VGA window and forwards them to UART RX
struct WindowKeySink {
    queue: Arc<Mutex<Vec<u8>>>,
}

impl InputCallback for WindowKeySink {
    fn add_char(&mut self, uni_char: u32) {
        if let Ok(mut q) = self.queue.lock() {
            match uni_char {
                // Enter / Return
                0x0D | 0x0A => q.push(b'\r'),
                // Backspace
                0x08 | 0x7F => q.push(0x08),
                // Printable ASCII
                0x20..=0x7E => q.push(uni_char as u8),
                _ => {}
            }
        }
    }
}

fn main() {
    let source = include_str!("../../../os/slag/boot.hum");
    let rom = humc::compile_to_m68k_rom(source).expect("HUM compilation failed");

    let mut bus = Unit68Bus::new();
    let mut cpu = M68k::new();

    bus.load_rom(0, &rom);
    cpu.reset(&mut bus).expect("Reset failed");

    // Non-blocking stdin thread (keeps PowerShell serial input working too)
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

    // Live 320x200 VGA window (2x scaled to 640x400 for normal desktop font proportions)
    let mut window = Window::new(
        "UNIT-68 VGA Display (320x200 @ 0xF00000)",
        VGA_WIDTH,
        VGA_HEIGHT,
        WindowOptions {
            scale: Scale::X2,
            ..WindowOptions::default()
        },
    )
    .expect("Failed to create VGA window");

    // Attach direct keyboard callback to the VGA window
    let win_keys = Arc::new(Mutex::new(Vec::<u8>::new()));
    window.set_input_callback(Box::new(WindowKeySink {
        queue: Arc::clone(&win_keys),
    }));

    window.set_target_fps(60);

    let mut framebuffer = vec![0u32; VGA_PIXELS];

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // 1. Drain keystrokes typed directly into the VGA window
        if let Ok(mut q) = win_keys.lock() {
            for byte in q.drain(..) {
                bus.uart_rx.push_back(byte);
            }
        }

        // 2. Drain any keystrokes from the host terminal stdin
        while let Ok(byte) = rx.try_recv() {
            bus.uart_rx.push_back(byte);
        }

        // 3. Execute a frame's worth of 68000 instructions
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

        // 4. Blit 64,000 bytes from VRAM (0xF00000..0xF0F9FF) to window framebuffer
        for (dst, &src) in framebuffer.iter_mut().zip(bus.vram[..VGA_PIXELS].iter()) {
            *dst = rgb332_to_argb(src);
        }

        window
            .update_with_buffer(&framebuffer, VGA_WIDTH, VGA_HEIGHT)
            .expect("Failed to update VGA framebuffer");
    }
}