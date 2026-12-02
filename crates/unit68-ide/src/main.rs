use eframe::egui;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

const DEFAULT_LOAD_ADDR: u32 = 0x012000;
const EMU_ADDR: &str = "127.0.0.1:6800";

struct Unit68Ide {
    workspace_root: PathBuf,
    files: Vec<PathBuf>,
    current_file: Option<PathBuf>,
    code: String,
    dirty: bool,
    new_file_name: String,
    load_addr_hex: String,

    // Compiler, Disassembly & Serial Console state
    console_log: String,
    serial_input: String,
    last_build_info: String,
    last_error: Option<String>,
    disasm_text: String,
    show_disasm: bool,

    // Emulator child process & live TCP stream (127.0.0.1:6800)
    emu_process: Option<Child>,
    tcp_writer: Arc<Mutex<Option<TcpStream>>>,
    rx_from_emu: mpsc::Receiver<String>,
    tx_to_log: mpsc::Sender<String>,
    connected: bool,
}

impl Drop for Unit68Ide {
    fn drop(&mut self) {
        if let Some(ref mut child) = self.emu_process {
            let _ = child.kill();
        }
    }
}

impl Unit68Ide {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let workspace_root = find_workspace_root();
        let (tx_to_log, rx_from_emu) = mpsc::channel();

        let mut ide = Self {
            workspace_root,
            files: Vec::new(),
            current_file: None,
            code: String::new(),
            dirty: false,
            new_file_name: String::new(),
            load_addr_hex: format!("{:06X}", DEFAULT_LOAD_ADDR),
            console_log: String::from("=== UNIT-68 / HUM Studio v0.2 Ready ===\n"),
            serial_input: String::new(),
            last_build_info: String::from("Not built yet"),
            last_error: None,
            disasm_text: String::from("; Press Build (F5) or Upload & Run (F6)\n; to inspect generated M68k machine code."),
            show_disasm: true,
            emu_process: None,
            tcp_writer: Arc::new(Mutex::new(None)),
            rx_from_emu,
            tx_to_log,
            connected: false,
        };

        ide.refresh_files();
        let default_app = ide.workspace_root.join("apps").join("hello.hum");
        if default_app.exists() {
            ide.open_file(&default_app);
        } else if let Some(first) = ide.files.first().cloned() {
            ide.open_file(&first);
        }

        ide.compile_current_silent();
        ide.connect_emu();
        ide
    }

    fn refresh_files(&mut self) {
        self.files.clear();
        for dir_name in ["apps", "os/slag"] {
            let dir = self.workspace_root.join(dir_name);
            if let Ok(entries) = fs::read_dir(&dir) {
                let mut found: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("hum"))
                    .collect();
                found.sort();
                self.files.extend(found);
            }
        }
    }

    fn open_file(&mut self, path: &Path) {
        match fs::read_to_string(path) {
            Ok(contents) => {
                self.code = contents;
                self.current_file = Some(path.to_path_buf());
                self.dirty = false;
                self.last_error = None;
                self.compile_current_silent();
            }
            Err(e) => {
                self.log(&format!("[ERROR] Failed to open {}: {}\n", path.display(), e));
            }
        }
    }

    fn save_current_file(&mut self) {
        if let Some(ref path) = self.current_file {
            match fs::write(path, &self.code) {
                Ok(()) => {
                    self.dirty = false;
                    self.log(&format!("[SAVED] {}\n", path.display()));
                }
                Err(e) => {
                    self.log(&format!("[ERROR] Save failed: {}\n", e));
                }
            }
        }
    }

    fn log(&mut self, msg: &str) {
        self.console_log.push_str(msg);
        if self.console_log.len() > 32_000 {
            let drain_to = self.console_log.len() - 24_000;
            self.console_log.drain(..drain_to);
        }
    }

    fn boot_emulator(&mut self) {
        if self.connected {
            self.log("[EMU] Emulator is already connected.\n");
            return;
        }

        let exe_name = if cfg!(windows) { "unit68-emu.exe" } else { "unit68-emu" };
        let built_bin = self.workspace_root.join("target").join("debug").join(exe_name);

        let spawn_res = if built_bin.exists() {
            Command::new(&built_bin)
                .current_dir(&self.workspace_root)
                .stdin(Stdio::null())
                .spawn()
        } else {
            Command::new("cargo")
                .args(["run", "-p", "unit68-emu"])
                .current_dir(&self.workspace_root)
                .stdin(Stdio::null())
                .spawn()
        };

        match spawn_res {
            Ok(child) => {
                self.emu_process = Some(child);
                self.log("[EMU] Booting unit68-emu...\n");
                // Give TCP listener a moment to bind, then connect
                for _ in 0..10 {
                    thread::sleep(Duration::from_millis(150));
                    if TcpStream::connect_timeout(&EMU_ADDR.parse().unwrap(), Duration::from_millis(100)).is_ok() {
                        break;
                    }
                }
                self.connect_emu();
            }
            Err(e) => {
                self.log(&format!("[EMU] Failed to launch unit68-emu: {}\n", e));
            }
        }
    }

    fn connect_emu(&mut self) {
        match TcpStream::connect_timeout(&EMU_ADDR.parse().unwrap(), Duration::from_millis(200)) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                let mut reader = match stream.try_clone() {
                    Ok(r) => r,
                    Err(e) => {
                        self.log(&format!("[SERIAL] Clone error: {}\n", e));
                        return;
                    }
                };
                if let Ok(mut w) = self.tcp_writer.lock() {
                    *w = Some(stream);
                }
                self.connected = true;
                self.log(&format!("[SERIAL] Connected to unit68-emu @ {}\n", EMU_ADDR));

                let tx = self.tx_to_log.clone();
                thread::spawn(move || {
                    let mut buf = [0u8; 256];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) | Err(_) => {
                                let _ = tx.send("\n[SERIAL] Disconnected from emulator.\n".to_string());
                                break;
                            }
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf[..n]).replace('\r', "");
                                if tx.send(text).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
            Err(_) => {
                self.connected = false;
            }
        }
    }

    fn parse_load_addr(&self) -> u32 {
        let clean = self
            .load_addr_hex
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        u32::from_str_radix(clean, 16).unwrap_or(DEFAULT_LOAD_ADDR)
    }

    fn is_boot_rom(&self) -> bool {
        self.current_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            == Some("boot.hum")
    }

    fn compile_current_silent(&mut self) -> Option<Vec<u8>> {
        if self.is_boot_rom() {
            match humc::compile_to_m68k_rom(&self.code) {
                Ok(rom) => {
                    self.last_error = None;
                    self.last_build_info = format!("ROM OK ({} bytes)", rom.len());
                    // Disassemble kernel code starting at reset PC (0x000400..0x001200 preview)
                    self.disasm_text = disassemble_m68k(&rom[0x400..0x1200.min(rom.len())], 0x000400);
                    Some(rom)
                }
                Err(err) => {
                    self.last_error = Some(err);
                    self.last_build_info = "ROM Compile Error".to_string();
                    None
                }
            }
        } else {
            let base = self.parse_load_addr();
            match humc::compile_to_sram_bin(&self.code, base) {
                Ok(bin) => {
                    self.last_error = None;
                    self.last_build_info =
                        format!("BIN OK: {} bytes (0x{:X}) @ 0x{:06X}", bin.len(), bin.len(), base);
                    self.disasm_text = disassemble_m68k(&bin, base);
                    Some(bin)
                }
                Err(err) => {
                    self.last_error = Some(err);
                    self.last_build_info = "Compile Error".to_string();
                    None
                }
            }
        }
    }

    fn compile_current(&mut self) -> Option<Vec<u8>> {
        self.save_current_file();
        let res = self.compile_current_silent();
        match &res {
            Some(bytes) => {
                if self.is_boot_rom() {
                    self.log("[BUILD] SLAG OS Boot ROM compiled cleanly (64 KB).\n");
                } else {
                    let base = self.parse_load_addr();
                    self.log(&format!(
                        "[BUILD] Compiled {} bytes (0x{:X}) linked @ 0x{:06X}\n",
                        bytes.len(),
                        bytes.len(),
                        base
                    ));
                    if let Some(ref path) = self.current_file {
                        let bin_path = path.with_extension("bin");
                        let _ = fs::write(&bin_path, bytes);
                    }
                }
            }
            None => {
                if let Some(ref err) = self.last_error {
                    self.log(&format!("[COMPILE ERROR] {}\n", err));
                }
            }
        }
        res
    }

    fn upload_and_run(&mut self) {
        if self.is_boot_rom() {
            self.compile_current();
            self.log("[INFO] boot.hum builds the OS ROM; restart unit68-emu to flash new ROM.\n");
            return;
        }

        let Some(bin) = self.compile_current() else {
            return;
        };

        if !self.connected {
            self.boot_emulator();
        }

        let base = self.parse_load_addr();
        let load_cmd = format!("load {:06X} {:X}\r", base, bin.len());
        let run_cmd = format!("run {:06X}\r", base);

        let writer = Arc::clone(&self.tcp_writer);
        let tx_log = self.tx_to_log.clone();

        thread::spawn(move || {
            if let Ok(mut guard) = writer.lock() {
                if let Some(ref mut stream) = *guard {
                    if stream.write_all(load_cmd.as_bytes()).is_err() {
                        let _ = tx_log.send("[SERIAL] Failed sending load command.\n".to_string());
                        return;
                    }
                    let _ = stream.flush();
                    thread::sleep(Duration::from_millis(80));

                    if stream.write_all(&bin).is_err() {
                        let _ = tx_log.send("[SERIAL] Failed streaming binary payload.\n".to_string());
                        return;
                    }
                    let _ = stream.flush();
                    thread::sleep(Duration::from_millis(80));

                    let _ = stream.write_all(run_cmd.as_bytes());
                    let _ = stream.flush();
                } else {
                    let _ = tx_log.send("[SERIAL] Not connected to unit68-emu.\n".to_string());
                }
            }
        });
    }

    fn send_serial_line(&mut self, line: &str) {
        if !self.connected {
            self.connect_emu();
        }
        let mut write_failed = false;
        if let Ok(mut guard) = self.tcp_writer.lock() {
            if let Some(ref mut stream) = *guard {
                let payload = format!("{}\r", line);
                if stream.write_all(payload.as_bytes()).is_err() {
                    write_failed = true;
                }
            }
        }
        if write_failed {
            self.connected = false;
            self.log("[SERIAL] Write failed (disconnected).\n");
        }
    }
}

impl eframe::App for Unit68Ide {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(chunk) = self.rx_from_emu.try_recv() {
            if chunk.contains("Disconnected from emulator") {
                self.connected = false;
            }
            self.log(&chunk);
        }

        // Shortcuts: Ctrl+S, F5, F6
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
            self.save_current_file();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.compile_current();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
            self.upload_and_run();
        }

        // Top Toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("UNIT-68 / HUM IDE");
                ui.separator();

                if ui.button("Save (Ctrl+S)").clicked() {
                    self.save_current_file();
                }
                if ui.button("Build (F5)").clicked() {
                    self.compile_current();
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Upload & Run (F6)")
                                .strong()
                                .color(egui::Color32::from_rgb(130, 220, 160)),
                        ),
                    )
                    .clicked()
                {
                    self.upload_and_run();
                }

                ui.separator();
                ui.label("SRAM Base: 0x");
                ui.add(egui::TextEdit::singleline(&mut self.load_addr_hex).desired_width(58.0));

                ui.separator();
                if !self.connected {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Boot Emulator")
                                    .color(egui::Color32::from_rgb(240, 200, 110)),
                            ),
                        )
                        .clicked()
                    {
                        self.boot_emulator();
                    }
                    if ui.button("Connect").clicked() {
                        self.connect_emu();
                    }
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(120, 210, 140),
                        "EMU: ONLINE (127.0.0.1:6800)",
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut self.show_disasm, "68k Disasm");
                });
            });
        });

        // Left Sidebar: Project Files & Syscall Reference
        egui::SidePanel::left("sidebar").default_width(220.0).show(ctx, |ui| {
            ui.heading("Project Files");
            ui.separator();

            let files_snapshot = self.files.clone();
            for path in files_snapshot {
                let rel = path
                    .strip_prefix(&self.workspace_root)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                let selected = self.current_file.as_ref() == Some(&path);
                if ui.selectable_label(selected, rel).clicked() {
                    self.open_file(&path);
                }
            }

            ui.separator();
            ui.label("New App in apps/:");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_file_name)
                        .hint_text("pong.hum")
                        .desired_width(125.0),
                );
                if ui.button("+ Create").clicked() && !self.new_file_name.trim().is_empty() {
                    let mut fname = self.new_file_name.trim().to_string();
                    if !fname.ends_with(".hum") {
                        fname.push_str(".hum");
                    }
                    let new_path = self.workspace_root.join("apps").join(&fname);
                    let template = format!(
                        "-- apps/{} --\n-- User program @ 0x012000\n\n/main\n    syscall 1 \"Hello from {}!\\r\\n\"\n\\\n",
                        fname, fname
                    );
                    if fs::write(&new_path, template).is_ok() {
                        self.new_file_name.clear();
                        self.refresh_files();
                        self.open_file(&new_path);
                    }
                }
            });

            ui.add_space(14.0);
            ui.heading("SLAG OS Syscalls");
            ui.separator();
            egui::Grid::new("syscall_ref").striped(true).show(ui, |ui| {
                ui.strong("ID");
                ui.strong("Signature");
                ui.end_row();

                ui.label("0");
                ui.label("putc(ch)");
                ui.end_row();

                ui.label("1");
                ui.label("puts(str_ptr)");
                ui.end_row();

                ui.label("2");
                ui.label("getc() -> ch");
                ui.end_row();

                ui.label("3");
                ui.label("vga_clear()");
                ui.end_row();

                ui.label("4");
                ui.label("vga_pixel(x, y, col)");
                ui.end_row();
            });

            ui.add_space(12.0);
            ui.heading("Memory Map");
            ui.separator();
            ui.monospace("0x000000  ROM / Vectors\n0x00F000  8x8 Font ROM\n0x012000  User SRAM\n0xF00000  VGA 320x200\n0xFF0000  MC6850 UART");
        });

        // Right Panel: Live Motorola 68000 Machine Code & Disassembly Inspector
        if self.show_disasm {
            egui::SidePanel::right("disasm_panel").default_width(340.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("M68k Output");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(&self.last_build_info)
                                .small()
                                .color(egui::Color32::from_rgb(140, 200, 160)),
                        );
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("disasm_scroll").show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.disasm_text)
                            .font(egui::FontId::monospace(12.0))
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });
            });
        }

        // Bottom Panel: Compiler Diagnostics & Serial Monitor
        egui::TopBottomPanel::bottom("console_panel").default_height(180.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Serial Console & Build Log");
                ui.separator();
                if let Some(ref err) = self.last_error {
                    ui.colored_label(egui::Color32::from_rgb(240, 100, 100), err);
                } else {
                    ui.colored_label(egui::Color32::from_rgb(140, 200, 160), &self.last_build_info);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Clear Log").clicked() {
                        self.console_log.clear();
                    }
                });
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("serial_scroll")
                .max_height(115.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.console_log)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });

            ui.horizontal(|ui| {
                ui.label("slag>");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.serial_input)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("help, cls, vga, peek 012000, run 012000...")
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let cmd = self.serial_input.trim().to_string();
                    if !cmd.is_empty() {
                        self.send_serial_line(&cmd);
                        self.serial_input.clear();
                    }
                    resp.request_focus();
                }
            });
        });

        // Center Panel: HUM Syntax-Highlighted Code Editor with Line Numbers & Tab Support
        egui::CentralPanel::default().show(ctx, |ui| {
            let title = match &self.current_file {
                Some(p) => {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("untitled.hum");
                    if self.dirty {
                        format!("{} *", name)
                    } else {
                        name.to_string()
                    }
                }
                None => "No file selected".to_string(),
            };
            ui.label(egui::RichText::new(title).strong());
            ui.separator();

            // Intercept Tab key before egui focus navigation steals it
            let tab_pressed = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));

            let line_count = self.code.lines().count().max(1);
            let mut line_nums = String::with_capacity(line_count * 5);
            for n in 1..=line_count {
                use std::fmt::Write;
                let _ = writeln!(line_nums, "{:>3}", n);
            }

            let mut layouter = |ui: &egui::Ui, string: &str, wrap_width: f32| {
                let mut layout_job = highlight_hum(string);
                layout_job.wrap.max_width = wrap_width;
                ui.fonts(|f| f.layout_job(layout_job))
            };

            egui::ScrollArea::vertical().id_salt("editor_scroll").show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut line_nums)
                            .font(egui::FontId::monospace(14.0))
                            .desired_width(34.0)
                            .interactive(false)
                            .frame(false)
                            .text_color(egui::Color32::from_rgb(100, 115, 108)),
                    );

                    let mut output = egui::TextEdit::multiline(&mut self.code)
                        .font(egui::FontId::monospace(14.0))
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(28)
                        .layouter(&mut layouter)
                        .show(ui);

                    if output.response.changed() {
                        self.dirty = true;
                    }

                    if tab_pressed && output.response.has_focus() {
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), output.response.id) {
                            if let Some(range) = state.cursor.char_range() {
                                let idx = range.primary.index;
                                let byte_idx = self
                                    .code
                                    .char_indices()
                                    .nth(idx)
                                    .map(|(b, _)| b)
                                    .unwrap_or(self.code.len());
                                self.code.insert_str(byte_idx, "    ");
                                self.dirty = true;
                                let new_ccursor = egui::text::CCursor::new(idx + 4);
                                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(new_ccursor)));
                                state.store(ui.ctx(), output.response.id);
                            }
                        }
                        output.response.request_focus();
                    }
                });
            });
        });

        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// Lightweight Motorola 68000 disassembler for the opcodes emitted by `humc`
fn disassemble_m68k(bytes: &[u8], base_addr: u32) -> String {
    let mut out = String::new();
    let mut i = 0usize;

    let read_u16 = |off: usize| -> Option<u16> {
        if off + 1 < bytes.len() {
            Some(u16::from_be_bytes([bytes[off], bytes[off + 1]]))
        } else {
            None
        }
    };
    let read_u32 = |off: usize| -> Option<u32> {
        if off + 3 < bytes.len() {
            Some(u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]))
        } else {
            None
        }
    };

    while i + 1 < bytes.len() {
        let pc = base_addr + i as u32;
        let op = read_u16(i).unwrap();

        let (len, hex_bytes, mnemonic) = match op {
            0x4E75 => (2, format!("{:04X}", op), "RTS".to_string()),
            0x4E73 => (2, format!("{:04X}", op), "RTE".to_string()),
            0x4E71 => (2, format!("{:04X}", op), "NOP".to_string()),
            0x4E72 => {
                let imm = read_u16(i + 2).unwrap_or(0);
                (4, format!("{:04X} {:04X}", op, imm), format!("STOP #${:04X}", imm))
            }
            0x4E40..=0x4E4F => (2, format!("{:04X}", op), format!("TRAP #{}", op & 0xF)),
            0x4E90 => (2, format!("{:04X}", op), "JSR (A0)".to_string()),
            0x4EB9 => {
                let target = read_u32(i + 2).unwrap_or(0);
                (
                    6,
                    format!("{:04X} {:08X}", op, target),
                    format!("JSR ${:06X}", target),
                )
            }
            0x4E56 => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("LINK A6, #{}", disp))
            }
            0x4E5E => (2, format!("{:04X}", op), "UNLK A6".to_string()),
            0x203C => {
                let imm = read_u32(i + 2).unwrap_or(0);
                (6, format!("{:04X} {:08X}", op, imm), format!("MOVE.L #${:08X}, D0", imm))
            }
            0x223C => {
                let imm = read_u32(i + 2).unwrap_or(0);
                (6, format!("{:04X} {:08X}", op, imm), format!("MOVE.L #${:08X}, D1", imm))
            }
            0x243C => {
                let imm = read_u32(i + 2).unwrap_or(0);
                (6, format!("{:04X} {:08X}", op, imm), format!("MOVE.L #${:08X}, D2", imm))
            }
            0x263C => {
                let imm = read_u32(i + 2).unwrap_or(0);
                (6, format!("{:04X} {:08X}", op, imm), format!("MOVE.L #${:08X}, D3", imm))
            }
            0x206E => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("MOVEA.L {}(A6), A0", disp))
            }
            0x202E => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("MOVE.L {}(A6), D0", disp))
            }
            0x2D40 => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("MOVE.L D0, {}(A6)", disp))
            }
            0x2F00 => (2, format!("{:04X}", op), "MOVE.L D0, -(A7)".to_string()),
            0x221F => (2, format!("{:04X}", op), "MOVE.L (A7)+, D1".to_string()),
            0x2040 => (2, format!("{:04X}", op), "MOVEA.L D0, A0".to_string()),
            0x1010 => (2, format!("{:04X}", op), "MOVE.B (A0), D0".to_string()),
            0x3010 => (2, format!("{:04X}", op), "MOVE.W (A0), D0".to_string()),
            0x2010 => (2, format!("{:04X}", op), "MOVE.L (A0), D0".to_string()),
            0x1080 => (2, format!("{:04X}", op), "MOVE.B D0, (A0)".to_string()),
            0x3080 => (2, format!("{:04X}", op), "MOVE.W D0, (A0)".to_string()),
            0x2080 => (2, format!("{:04X}", op), "MOVE.L D0, (A0)".to_string()),
            0x4880 => (2, format!("{:04X}", op), "EXT.W D0".to_string()),
            0x48C0 => (2, format!("{:04X}", op), "EXT.L D0".to_string()),
            0xD081 => (2, format!("{:04X}", op), "ADD.L D1, D0".to_string()),
            0x9081 => (2, format!("{:04X}", op), "SUB.L D1, D0".to_string()),
            0xC0C1 => (2, format!("{:04X}", op), "MULU.W D1, D0".to_string()),
            0xC081 => (2, format!("{:04X}", op), "AND.L D1, D0".to_string()),
            0x8081 => (2, format!("{:04X}", op), "OR.L D1, D0".to_string()),
            0xB380 => (2, format!("{:04X}", op), "EOR.L D1, D0".to_string()),
            0xE3A8 => (2, format!("{:04X}", op), "LSL.L D1, D0".to_string()),
            0xE2A8 => (2, format!("{:04X}", op), "LSR.L D1, D0".to_string()),
            0xB081 => (2, format!("{:04X}", op), "CMP.L D1, D0".to_string()),
            0x4A80 => (2, format!("{:04X}", op), "TST.L D0".to_string()),
            0x6000 => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                let dest = (pc + 2).wrapping_add(disp as i32 as u32);
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("BRA.W ${:06X}", dest))
            }
            0x6700 => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                let dest = (pc + 2).wrapping_add(disp as i32 as u32);
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("BEQ.W ${:06X}", dest))
            }
            0x6600 => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                let dest = (pc + 2).wrapping_add(disp as i32 as u32);
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("BNE.W ${:06X}", dest))
            }
            0x41FA => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                let dest = (pc + 2).wrapping_add(disp as i32 as u32);
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("LEA {}(PC), A0 ; ${:06X}", disp, dest))
            }
            0x4FEF => {
                let disp = read_u16(i + 2).unwrap_or(0) as i16;
                (4, format!("{:04X} {:04X}", op, disp as u16), format!("LEA {}(A7), A7", disp))
            }
            _ => (2, format!("{:04X}", op), format!("DC.W ${:04X}", op)),
        };

        use std::fmt::Write;
        let _ = writeln!(out, "{:06X}: {:<14} {}", pc, hex_bytes, mnemonic);
        i += len;
    }

    out
}

fn highlight_hum(code: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font_id = egui::FontId::monospace(14.0);

    let col_default = egui::Color32::from_rgb(215, 222, 218);
    let col_comment = egui::Color32::from_rgb(110, 130, 118);
    let col_routine = egui::Color32::from_rgb(120, 210, 175);
    let col_keyword = egui::Color32::from_rgb(235, 175, 105);
    let col_width   = egui::Color32::from_rgb(135, 185, 240);
    let col_string  = egui::Color32::from_rgb(175, 215, 135);
    let col_number  = egui::Color32::from_rgb(205, 155, 230);
    let col_const   = egui::Color32::from_rgb(150, 215, 220);

    for (line_idx, line) in code.split('\n').enumerate() {
        if line_idx > 0 {
            job.append("\n", 0.0, egui::TextFormat::simple(font_id.clone(), col_default));
        }

        let trimmed = line.trim_start();
        if trimmed.starts_with("--") {
            job.append(line, 0.0, egui::TextFormat::simple(font_id.clone(), col_comment));
            continue;
        }
        if trimmed.starts_with('/') {
            job.append(line, 0.0, egui::TextFormat::simple(font_id.clone(), col_routine));
            continue;
        }

        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'-') {
                job.append(&line[i..], 0.0, egui::TextFormat::simple(font_id.clone(), col_comment));
                break;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                    } else if bytes[i] == quote {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                job.append(&line[start..i], 0.0, egui::TextFormat::simple(font_id.clone(), col_string));
                continue;
            }
            if bytes[i] == b'.' && matches!(bytes.get(i + 1), Some(b'b' | b'w' | b'l')) {
                job.append(&line[i..i + 2], 0.0, egui::TextFormat::simple(font_id.clone(), col_width));
                i += 2;
                continue;
            }
            if bytes[i] == b'<' && bytes.get(i + 1) == Some(&b'-') {
                job.append("<-", 0.0, egui::TextFormat::simple(font_id.clone(), col_keyword));
                i += 2;
                continue;
            }
            if matches!(bytes[i], b'@' | b'?' | b';' | b'\\') {
                job.append(&line[i..i + 1], 0.0, egui::TextFormat::simple(font_id.clone(), col_keyword));
                i += 1;
                continue;
            }
            if bytes[i].is_ascii_digit() || bytes[i] == b'$' {
                let start = i;
                i += 1;
                while i < bytes.len()
                    && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'x' || bytes[i] == b'X' || bytes[i] == b'_')
                {
                    i += 1;
                }
                job.append(&line[start..i], 0.0, egui::TextFormat::simple(font_id.clone(), col_number));
                continue;
            }
            if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &line[start..i];
                let color = match word {
                    "syscall" | "trap" | "halt" | "brk" | "call" => col_keyword,
                    w if w.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit()) => col_const,
                    _ => col_default,
                };
                job.append(word, 0.0, egui::TextFormat::simple(font_id.clone(), color));
                continue;
            }

            let ch_len = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            job.append(&line[i..i + ch_len], 0.0, egui::TextFormat::simple(font_id.clone(), col_default));
            i += ch_len;
        }
    }

    job
}

fn find_workspace_root() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if dir.join("apps").is_dir() && dir.join("os").is_dir() {
            return dir;
        }
        if !dir.pop() {
            return std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("UNIT-68 / HUM Studio"),
        ..Default::default()
    };

    eframe::run_native(
        "UNIT-68 / HUM Studio",
        options,
        Box::new(|cc| Ok(Box::new(Unit68Ide::new(cc)))),
    )
}