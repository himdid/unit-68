# UNIT-68

A custom 16-bit discrete computer built around the **Motorola 68000** processor, paired with a custom bare-metal systems programming language (**HUM**) and a custom bare-metal operating system (**SLAG OS**)—built from scratch without microcontrollers, pre-built OS kernels, or third-party compilers.

<img width="642" height="432" alt="image" src="https://github.com/user-attachments/assets/bd833e7c-b0d8-47c5-8e04-d45849050c4c" />


## Architecture Overview

**UNIT-68** is developed end-to-end across hardware emulation, compiler construction, and OS design:

* **`unit68-emu` (`crates/unit68-emu`)**: A bus-accurate Motorola 68000 emulator written in Rust implementing the 24-bit address bus, big-endian memory cycles, exception vector table (`TRAP #0`..`#15` / `RTE`), ALU/EA decoding, MC6850 ACIA serial UART, and a live `320×200` VGA framebuffer window (`minifb`) with direct keyboard capture.
* **`humc` (`crates/humc`)**: A custom compiler lowering **HUM** source code directly into 64 KB Motorola 68000 boot ROM images (with an embedded `8×8` ASCII bitmap font at `0x00F000`) or relocatable flat binaries linked for SRAM execution (`0x012000+`).
* **`SLAG OS` (`os/slag`)**: A bare-metal operating system kernel, `40×25` VGA text console, and interactive serial/VGA monitor written entirely in **HUM**, exposing hardware services to user programs over `TRAP #0`.
* **`User Apps` (`apps/`)**: Standalone **HUM** programs loaded into SRAM that invoke `SLAG OS` kernel routines via `syscall` (`TRAP #0`) without hardcoding hardware addresses.

## Hardware Memory Map

| Address Range | Size | Hardware / Bus Target |
| :--- | :--- | :--- |
| `0x000000 ..= 0x0003FF` | 1 KB | 68000 Exception Vector Table (`0x000080` = `TRAP #0`) |
| `0x000400 ..= 0x00EFFF` | 59 KB | SLAG OS Kernel & Monitor Code (AT28C256 EEPROMs) |
| `0x00F000 ..= 0x00F2F7` | 760 B | Embedded `8×8` ASCII Bitmap Font ROM (`0x20..=0x7E`) |
| `0x010000 ..= 0x011FFF` | 8 KB | Kernel Scratchpad, Line Buffer & Console State |
| `0x012000 ..= 0x10FFFF` | ~1 MB | User Program SRAM (2× AS6C4008 512K×8 chips) |
| `0xF00000 ..= 0xF0F9FF` | 64 KB | VGA Framebuffer (`320×200`, 8-bit `RRRGGGBB`) |
| `0xFF0000` | 1 B | MC6850 ACIA Status / Control Register |
| `0xFF0002` | 1 B | MC6850 ACIA Data Register (RX / TX) |

## SLAG OS `TRAP #0` Syscall ABI

User programs pass the syscall ID in `D0` and arguments in `D1..=D3` using HUM's `syscall <id> [a1] [a2] [a3]` form:

| ID (`D0`) | Routine | Arguments (`D1`, `D2`, `D3`) | Returns (`D0`) |
| :--- | :--- | :--- | :--- |
| `0` | `putc` | `D1` = ASCII byte | `0` |
| `1` | `puts` | `D1` = pointer to NUL-terminated string | `0` |
| `2` | `getc` | — | Next RX ASCII byte |
| `3` | `vga_clear` | — | `0` |
| `4` | `vga_pixel` | `D1` = `x`, `D2` = `y`, `D3` = `RRRGGGBB` color | `0` |

## The HUM Programming Language

**HUM** is a minimalist, memory-slot and register-centric systems language designed for direct hardware control with zero runtime overhead:

* **Routines & Parameters**: Framed with `/name params ... \` (`e.g., /putc ch.b ... \`).
* **Explicit Bus Widths**: `.b` (8-bit byte), `.w` (16-bit word), and `.l` (32-bit long) map directly to `MOVE.B`, `MOVE.W`, and `MOVE.L`.
* **Direct Memory & Register Writes**: `UART_DATA.b <- ch` or `(VRAM + x).b <- 0xFF`.
* **Control Flow & Kernel Primitives**: `@ cond ... ;` loops, `? cond ... ;` conditionals, `brk`, `syscall <id> ...`, `trap <0..15>`, `call <addr>`, and `halt` (`STOP #$2700`).

```hum
-- Standalone user program running in SRAM @ 0x012000
/main
    syscall 1 "\r\n[USER APP @ 0x012000] Hello via TRAP #0!\r\n"
    syscall 4 160 100 0x1F
\
