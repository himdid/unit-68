mod bus;
mod cpu;

use bus::Unit68Bus;
use cpu::{CpuError, M68k};
use minifb::{InputCallback, Key, Scale, Window, WindowOptions};
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

const VGA_WIDTH: usize = 320;
const VGA_HEIGHT: usize = 200;
const VGA_PIXELS: usize = VGA_WIDTH * VGA_HEIGHT;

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

struct WindowKeySink {
    queue: Arc<Mutex<Vec<u8>>>,
}

impl InputCallback for WindowKeySink {
    fn add_char(&mut self, uni_char: u32) {
        if let Ok(mut q) = self.queue.lock() {
            match uni_char {
                0x0D | 0x0A => q.push(b'\r'),
                0x08 | 0x7F => q.push(0x08),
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

    // Preload default hello app at 0x012000
    let app_src = include_str!("../../../apps/hello.hum");
    let app_bin = humc::compile_to_sram_bin(app_src, 0x012000).expect("App compilation failed");
    bus.sram[0x2000..0x2000 + app_bin.len()].copy_from_slice(&app_bin);

    cpu.reset(&mut bus).expect("Reset failed");

    // 1. Host terminal stdin thread
    let (rx_tx, rx_rx) = mpsc::channel::<u8>();
    let stdin_sender = rx_tx.clone();
    thread::spawn(move || {
        let mut stdin = io::stdin();
        let mut buf = [0u8; 1];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if stdin_sender.send(buf[0]).is_err() {
                        break;
                    }
                }
            }
        }
    });

    // 2. TCP Serial Bridge on 127.0.0.1:6800
    let tcp_clients: Arc<Mutex<Vec<std::net::TcpStream>>> = Arc::new(Mutex::new(Vec::new()));
    let tcp_clients_accept = Arc::clone(&tcp_clients);
    thread::spawn(move || {
        if let Ok(listener) = TcpListener::bind("127.0.0.1:6800") {
            println!("[UART TCP Bridge listening on 127.0.0.1:6800]");
            for stream in listener.incoming().flatten() {
                let _ = stream.set_nodelay(true);
                let mut reader = match stream.try_clone() {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                if let Ok(mut list) = tcp_clients_accept.lock() {
                    list.push(stream);
                }
                let net_sender = rx_tx.clone();
                thread::spawn(move || {
                    let mut buf = [0u8; 256];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                for &b in &buf[..n] {
                                    if net_sender.send(b).is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                });
            }
        }
    });

    // 3. Live 320x200 VGA window (60 FPS)
    let mut window = Window::new(
        "UNIT-68 VGA Display (320x200 @ 0xF00000 | 60Hz VBlank IRQ4)",
        VGA_WIDTH,
        VGA_HEIGHT,
        WindowOptions {
            scale: Scale::X2,
            ..WindowOptions::default()
        },
    )
    .expect("Failed to create VGA window");

    let win_keys = Arc::new(Mutex::new(Vec::<u8>::new()));
    window.set_input_callback(Box::new(WindowKeySink {
        queue: Arc::clone(&win_keys),
    }));
    window.set_target_fps(60);

    let mut framebuffer = vec![0u32; VGA_PIXELS];

    while window.is_open() && !window.is_key_down(Key::Escape) {
        if let Ok(mut q) = win_keys.lock() {
            for byte in q.drain(..) {
                bus.uart_rx.push_back(byte);
            }
        }

        while let Ok(byte) = rx_rx.try_recv() {
            bus.uart_rx.push_back(byte);
        }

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

        // Trigger 60 Hz VBlank Autovector IRQ (Level 4 -> vector 28 @ 0x000070)
        if let Err(err) = cpu.trigger_autovector_irq(4, &mut bus) {
            eprintln!("\r\n[IRQ FAULT: {:?} at PC=0x{:06X}]", err, cpu.pc);
            return;
        }

        if !bus.uart_tx.is_empty() {
            let tx_bytes: Vec<u8> = bus.uart_tx.drain(..).collect();
            if let Ok(mut clients) = tcp_clients.lock() {
                clients.retain_mut(|client| client.write_all(&tx_bytes).is_ok());
            }
        }

        for (dst, &src) in framebuffer.iter_mut().zip(bus.vram[..VGA_PIXELS].iter()) {
            *dst = rgb332_to_argb(src);
        }

        window
            .update_with_buffer(&framebuffer, VGA_WIDTH, VGA_HEIGHT)
            .expect("Failed to update VGA framebuffer");
    }
}