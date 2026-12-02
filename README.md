# UNIT-68

A custom 16-bit discrete computer built around the **Motorola 68000** processor, paired with a custom bare-metal systems programming language (**HUM**) and a custom bare-metal operating system (**SLAG OS**)—built from scratch without microcontrollers, pre-built OS kernels, or third-party compilers.

<img width="504" height="342" alt="image" src="https://github.com/user-attachments/assets/e0a7fbac-122a-4eeb-8cde-f03d5e625c47" />

## Architecture Overview

**UNIT-68** is developed end-to-end across hardware emulation, compiler construction, and OS design:

* **`unit68-emu` (`crates/unit68-emu`)**: A bus-accurate Motorola 68000 emulator written in Rust implementing the 24-bit address bus, big-endian memory cycles, exception vector table, ALU/EA decoding, MC6850 ACIA serial UART, and VGA framebuffer memory.
* **`humc` (`crates/humc`)**: A custom compiler lowering **HUM** source code directly into Motorola 68000 machine code ROM images.
* **`SLAG OS` (`os/slag`)**: A bare-metal operating system and interactive serial monitor written entirely in **HUM**, booting directly from ROM on `UNIT-68`.

## Hardware Memory Map

| Address Range | Size | Hardware / Bus Target |
| :--- | :--- | :--- |
| `0x000000 ..= 0x00FFFF` | 64 KB | Boot ROM (2x AT28C256 EEPROMs) |
| `0x010000 ..= 0x10FFFF` | 1 MB | Main SRAM (2x AS6C4008 512K×8 chips) |
| `0xF00000 ..= 0xF0FFFF` | 64 KB | VGA Framebuffer (320×200 8-bit) |
| `0xFF0000` | 1 B | MC6850 ACIA Status / Control Register |
| `0xFF0002` | 1 B | MC6850 ACIA Data Register (RX / TX) |

## The HUM Programming Language

**HUM** is a minimalist, memory-slot and register-centric systems language designed for direct hardware control with zero runtime overhead:

* **Routines & Parameters**: Framed with `/name params ... \` (`e.g., /putc ch.b ... \`).
* **Explicit Bus Widths**: `.b` (8-bit byte), `.w` (16-bit word), and `.l` (32-bit long) map directly to `MOVE.B`, `MOVE.W`, and `MOVE.L`.
* **Direct Memory & Register Writes**: `UART_DATA.b <- ch` or `(VRAM + x).b <- 0xFF`.
* **Control Flow & Hardware Primitives**: `@ cond ... ;` loops, `? cond ... ;` conditionals, `brk`, `trap <0..15>`, `call <addr>`, and `halt` (`STOP #$2700`).

```hum
UART_DATA = 0xFF0002
VRAM      = 0xF00000

/putc ch.b
    UART_DATA.b <- ch
\

/main
    putc 'H'
    (VRAM).b <- 0xFF
    halt
\
