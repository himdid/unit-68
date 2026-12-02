use std::collections::HashMap;
use crate::ast::{BinOp, Expr, Program, Routine, Stmt, Width};

const INITIAL_SSP: u32 = 0x020000;
const ROM_ENTRY_PC: u32 = 0x000400;
const FONT_ROM_ADDR: usize = 0x00F000;
const ROM_SIZE: usize = 65536;

/// Standard 8x8 monochrome bitmap font for ASCII 0x20 (' ') through 0x7E ('~')
const FONT_8X8: [[u8; 8]; 95] = [
    [0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00], // 0x20 ' '
    [0x18,0x3C,0x3C,0x18,0x18,0x00,0x18,0x00], // 0x21 '!'
    [0x36,0x36,0x00,0x00,0x00,0x00,0x00,0x00], // 0x22 '"'
    [0x36,0x36,0x7F,0x36,0x7F,0x36,0x36,0x00], // 0x23 '#'
    [0x0C,0x3E,0x03,0x1E,0x30,0x1F,0x0C,0x00], // 0x24 '$'
    [0x00,0x63,0x33,0x18,0x0C,0x66,0x63,0x00], // 0x25 '%'
    [0x1C,0x36,0x1C,0x6E,0x3B,0x33,0x6E,0x00], // 0x26 '&'
    [0x06,0x06,0x03,0x00,0x00,0x00,0x00,0x00], // 0x27 '''
    [0x18,0x0C,0x06,0x06,0x06,0x0C,0x18,0x00], // 0x28 '('
    [0x06,0x0C,0x18,0x18,0x18,0x0C,0x06,0x00], // 0x29 ')'
    [0x00,0x66,0x3C,0xFF,0x3C,0x66,0x00,0x00], // 0x2A '*'
    [0x00,0x0C,0x0C,0x3F,0x0C,0x0C,0x00,0x00], // 0x2B '+'
    [0x00,0x00,0x00,0x00,0x00,0x0C,0x0C,0x06], // 0x2C ','
    [0x00,0x00,0x00,0x3F,0x00,0x00,0x00,0x00], // 0x2D '-'
    [0x00,0x00,0x00,0x00,0x00,0x0C,0x0C,0x00], // 0x2E '.'
    [0x60,0x30,0x18,0x0C,0x06,0x03,0x01,0x00], // 0x2F '/'
    [0x3E,0x63,0x73,0x7B,0x6F,0x67,0x3E,0x00], // 0x30 '0'
    [0x0C,0x0E,0x0C,0x0C,0x0C,0x0C,0x3F,0x00], // 0x31 '1'
    [0x1E,0x33,0x30,0x1C,0x06,0x33,0x3F,0x00], // 0x32 '2'
    [0x1E,0x33,0x30,0x1C,0x30,0x33,0x1E,0x00], // 0x33 '3'
    [0x38,0x3C,0x36,0x33,0x7F,0x30,0x78,0x00], // 0x34 '4'
    [0x3F,0x03,0x1F,0x30,0x30,0x33,0x1E,0x00], // 0x35 '5'
    [0x1C,0x06,0x03,0x1F,0x33,0x33,0x1E,0x00], // 0x36 '6'
    [0x3F,0x33,0x30,0x18,0x0C,0x0C,0x0C,0x00], // 0x37 '7'
    [0x1E,0x33,0x33,0x1E,0x33,0x33,0x1E,0x00], // 0x38 '8'
    [0x1E,0x33,0x33,0x3E,0x30,0x18,0x0E,0x00], // 0x39 '9'
    [0x00,0x0C,0x0C,0x00,0x00,0x0C,0x0C,0x00], // 0x3A ':'
    [0x00,0x0C,0x0C,0x00,0x00,0x0C,0x0C,0x06], // 0x3B ';'
    [0x18,0x0C,0x06,0x03,0x06,0x0C,0x18,0x00], // 0x3C '<'
    [0x00,0x00,0x3F,0x00,0x00,0x3F,0x00,0x00], // 0x3D '='
    [0x06,0x0C,0x18,0x30,0x18,0x0C,0x06,0x00], // 0x3E '>'
    [0x1E,0x33,0x30,0x18,0x0C,0x00,0x0C,0x00], // 0x3F '?'
    [0x3E,0x63,0x7B,0x7B,0x7B,0x03,0x1E,0x00], // 0x40 '@'
    [0x0C,0x1E,0x33,0x33,0x3F,0x33,0x33,0x00], // 0x41 'A'
    [0x3F,0x66,0x66,0x3E,0x66,0x66,0x3F,0x00], // 0x42 'B'
    [0x3C,0x66,0x03,0x03,0x03,0x66,0x3C,0x00], // 0x43 'C'
    [0x1F,0x36,0x66,0x66,0x66,0x36,0x1F,0x00], // 0x44 'D'
    [0x7F,0x46,0x16,0x1E,0x16,0x46,0x7F,0x00], // 0x45 'E'
    [0x7F,0x46,0x16,0x1E,0x16,0x06,0x0F,0x00], // 0x46 'F'
    [0x3C,0x66,0x03,0x03,0x73,0x66,0x7C,0x00], // 0x47 'G'
    [0x33,0x33,0x33,0x3F,0x33,0x33,0x33,0x00], // 0x48 'H'
    [0x1E,0x0C,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 0x49 'I'
    [0x78,0x30,0x30,0x30,0x33,0x33,0x1E,0x00], // 0x4A 'J'
    [0x67,0x66,0x36,0x1E,0x36,0x66,0x67,0x00], // 0x4B 'K'
    [0x0F,0x06,0x06,0x06,0x46,0x66,0x7F,0x00], // 0x4C 'L'
    [0x63,0x77,0x7F,0x7F,0x6B,0x63,0x63,0x00], // 0x4D 'M'
    [0x63,0x67,0x6F,0x7B,0x73,0x63,0x63,0x00], // 0x4E 'N'
    [0x1C,0x36,0x63,0x63,0x63,0x36,0x1C,0x00], // 0x4F 'O'
    [0x3F,0x66,0x66,0x3E,0x06,0x06,0x0F,0x00], // 0x50 'P'
    [0x1E,0x33,0x33,0x33,0x3B,0x1E,0x38,0x00], // 0x51 'Q'
    [0x3F,0x66,0x66,0x3E,0x36,0x66,0x67,0x00], // 0x52 'R'
    [0x1E,0x33,0x07,0x0E,0x38,0x33,0x1E,0x00], // 0x53 'S'
    [0x3F,0x2D,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 0x54 'T'
    [0x33,0x33,0x33,0x33,0x33,0x33,0x3F,0x00], // 0x55 'U'
    [0x33,0x33,0x33,0x33,0x33,0x1E,0x0C,0x00], // 0x56 'V'
    [0x63,0x63,0x63,0x6B,0x7F,0x77,0x63,0x00], // 0x57 'W'
    [0x63,0x63,0x36,0x1C,0x1C,0x36,0x63,0x00], // 0x58 'X'
    [0x33,0x33,0x33,0x1E,0x0C,0x0C,0x1E,0x00], // 0x59 'Y'
    [0x7F,0x63,0x31,0x18,0x4C,0x66,0x7F,0x00], // 0x5A 'Z'
    [0x1E,0x06,0x06,0x06,0x06,0x06,0x1E,0x00], // 0x5B '['
    [0x03,0x06,0x0C,0x18,0x30,0x60,0x40,0x00], // 0x5C '\'
    [0x1E,0x18,0x18,0x18,0x18,0x18,0x1E,0x00], // 0x5D ']'
    [0x08,0x1C,0x36,0x63,0x00,0x00,0x00,0x00], // 0x5E '^'
    [0x00,0x00,0x00,0x00,0x00,0x00,0x00,0xFF], // 0x5F '_'
    [0x0C,0x0C,0x18,0x00,0x00,0x00,0x00,0x00], // 0x60 '`'
    [0x00,0x00,0x1E,0x30,0x3E,0x33,0x6E,0x00], // 0x61 'a'
    [0x07,0x06,0x06,0x3E,0x66,0x66,0x3B,0x00], // 0x62 'b'
    [0x00,0x00,0x1E,0x33,0x03,0x33,0x1E,0x00], // 0x63 'c'
    [0x38,0x30,0x30,0x3E,0x33,0x33,0x6E,0x00], // 0x64 'd'
    [0x00,0x00,0x1E,0x33,0x3F,0x03,0x1E,0x00], // 0x65 'e'
    [0x1C,0x36,0x06,0x0F,0x06,0x06,0x0F,0x00], // 0x66 'f'
    [0x00,0x00,0x6E,0x33,0x33,0x3E,0x30,0x1F], // 0x67 'g'
    [0x07,0x06,0x36,0x6E,0x66,0x66,0x67,0x00], // 0x68 'h'
    [0x0C,0x00,0x0E,0x0C,0x0C,0x0C,0x1E,0x00], // 0x69 'i'
    [0x30,0x00,0x30,0x30,0x30,0x33,0x33,0x1E], // 0x6A 'j'
    [0x07,0x06,0x66,0x36,0x1E,0x36,0x67,0x00], // 0x6B 'k'
    [0x0E,0x0C,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 0x6C 'l'
    [0x00,0x00,0x33,0x7F,0x7F,0x6B,0x63,0x00], // 0x6D 'm'
    [0x00,0x00,0x1F,0x33,0x33,0x33,0x33,0x00], // 0x6E 'n'
    [0x00,0x00,0x1E,0x33,0x33,0x33,0x1E,0x00], // 0x6F 'o'
    [0x00,0x00,0x3B,0x66,0x66,0x3E,0x06,0x0F], // 0x70 'p'
    [0x00,0x00,0x6E,0x33,0x33,0x3E,0x30,0x78], // 0x71 'q'
    [0x00,0x00,0x3B,0x6E,0x66,0x06,0x0F,0x00], // 0x72 'r'
    [0x00,0x00,0x3E,0x03,0x1E,0x30,0x1F,0x00], // 0x73 's'
    [0x08,0x0C,0x3E,0x0C,0x0C,0x2C,0x18,0x00], // 0x74 't'
    [0x00,0x00,0x33,0x33,0x33,0x33,0x6E,0x00], // 0x75 'u'
    [0x00,0x00,0x33,0x33,0x33,0x1E,0x0C,0x00], // 0x76 'v'
    [0x00,0x00,0x63,0x6B,0x7F,0x7F,0x36,0x00], // 0x77 'w'
    [0x00,0x00,0x63,0x36,0x1C,0x36,0x63,0x00], // 0x78 'x'
    [0x00,0x00,0x33,0x33,0x33,0x3E,0x30,0x1F], // 0x79 'y'
    [0x00,0x00,0x3F,0x19,0x0C,0x26,0x3F,0x00], // 0x7A 'z'
    [0x38,0x0C,0x0C,0x07,0x0C,0x0C,0x38,0x00], // 0x7B '{'
    [0x18,0x18,0x18,0x00,0x18,0x18,0x18,0x00], // 0x7C '|'
    [0x07,0x0C,0x0C,0x38,0x0C,0x0C,0x07,0x00], // 0x7D '}'
    [0x6E,0x3B,0x00,0x00,0x00,0x00,0x00,0x00], // 0x7E '~'
];

struct CodeBuf {
    bytes: Vec<u8>,
    labels: HashMap<String, usize>,
    fixups: Vec<(usize, String)>,
    call_fixups: Vec<(usize, String)>,
    string_pool: Vec<(usize, Vec<u8>)>,
    next_label_id: usize,
}

impl CodeBuf {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            labels: HashMap::new(),
            fixups: Vec::new(),
            call_fixups: Vec::new(),
            string_pool: Vec::new(),
            next_label_id: 0,
        }
    }

    fn pos(&self) -> usize {
        self.bytes.len()
    }

    fn fresh_label(&mut self, prefix: &str) -> String {
        let id = self.next_label_id;
        self.next_label_id += 1;
        format!("__{}_{}", prefix, id)
    }

    fn bind_label(&mut self, name: &str) {
        self.labels.insert(name.to_string(), self.pos());
    }

    fn emit_u16(&mut self, word: u16) {
        self.bytes.extend_from_slice(&word.to_be_bytes());
    }

    fn emit_u32(&mut self, long: u32) {
        self.bytes.extend_from_slice(&long.to_be_bytes());
    }

    fn emit_bra_w(&mut self, label: &str) {
        self.emit_u16(0x6000);
        let disp_pos = self.pos();
        self.emit_u16(0x0000);
        self.fixups.push((disp_pos, label.to_string()));
    }

    fn emit_beq_w(&mut self, label: &str) {
        self.emit_u16(0x6700);
        let disp_pos = self.pos();
        self.emit_u16(0x0000);
        self.fixups.push((disp_pos, label.to_string()));
    }

    fn emit_bne_w(&mut self, label: &str) {
        self.emit_u16(0x6600);
        let disp_pos = self.pos();
        self.emit_u16(0x0000);
        self.fixups.push((disp_pos, label.to_string()));
    }

    fn emit_lea_pc_string(&mut self, str_bytes: Vec<u8>) {
        self.emit_u16(0x41FA);
        let disp_pos = self.pos();
        self.emit_u16(0x0000);
        self.string_pool.push((disp_pos, str_bytes));
    }

    fn patch_local_branches(&mut self) -> Result<(), String> {
        for (disp_pos, target_name) in &self.fixups {
            let &target_pos = self
                .labels
                .get(target_name)
                .ok_or_else(|| format!("Unresolved internal label '{}'", target_name))?;
            let disp = (target_pos as isize) - (*disp_pos as isize);
            if disp < i16::MIN as isize || disp > i16::MAX as isize {
                return Err(format!("Branch displacement out of range for '{}'", target_name));
            }
            let raw = (disp as i16).to_be_bytes();
            self.bytes[*disp_pos] = raw[0];
            self.bytes[*disp_pos + 1] = raw[1];
        }
        Ok(())
    }

    fn finalize_strings(&mut self) -> Result<(), String> {
        let pool = std::mem::take(&mut self.string_pool);
        for (disp_pos, mut str_bytes) in pool {
            let str_pos = self.pos();
            let disp = (str_pos as isize) - (disp_pos as isize);
            if disp < i16::MIN as isize || disp > i16::MAX as isize {
                return Err("String literal offset out of 16-bit PC-relative range".to_string());
            }
            let raw = (disp as i16).to_be_bytes();
            self.bytes[disp_pos] = raw[0];
            self.bytes[disp_pos + 1] = raw[1];

            str_bytes.push(0);
            self.bytes.extend_from_slice(&str_bytes);
            if self.pos() % 2 != 0 {
                self.bytes.push(0);
            }
        }
        Ok(())
    }
}

pub fn compile_to_m68k_rom(program: &Program) -> Result<Vec<u8>, String> {
    let mut consts = HashMap::new();
    for c in &program.consts {
        consts.insert(c.name.clone(), c.val);
    }

    let mut cb = CodeBuf::new();

    // Boot stub @ 0x000400:
    //   MOVE #$2000, SR (enable supervisor mode + IRQ levels 1..7)
    //   JSR main
    //   STOP #$2700
    cb.emit_u16(0x46FC);
    cb.emit_u16(0x2000);
    cb.emit_u16(0x4EB9);
    let main_call_pos = cb.pos();
    cb.emit_u32(0x00000000);
    cb.emit_u16(0x4E72);
    cb.emit_u16(0x2700);

    // Default safe RTE stub for unused interrupt vectors
    let rte_stub_offset = cb.pos();
    cb.emit_u16(0x4E73); // RTE

    // TRAP #0 dispatcher wrapper if `/slag_syscall` exists
    let has_syscall_handler = program.routines.iter().any(|r| r.name == "slag_syscall");
    let trap0_stub_offset = cb.pos();
    if has_syscall_handler {
        cb.emit_u16(0x2F03); // MOVE.L D3, -(A7)
        cb.emit_u16(0x2F02); // MOVE.L D2, -(A7)
        cb.emit_u16(0x2F01); // MOVE.L D1, -(A7)
        cb.emit_u16(0x2F00); // MOVE.L D0, -(A7)
        cb.emit_u16(0x4EB9); // JSR slag_syscall
        let sc_pos = cb.pos();
        cb.emit_u32(0x00000000);
        cb.call_fixups.push((sc_pos, "slag_syscall".to_string()));
        cb.emit_u16(0x4FEF); // LEA 16(A7), A7
        cb.emit_u16(0x0010);
        cb.emit_u16(0x4E73); // RTE
    } else {
        cb.emit_u16(0x4E73); // RTE
    }

    let mut routine_addrs = HashMap::new();
    for routine in &program.routines {
        let start_addr = ROM_ENTRY_PC + cb.pos() as u32;
        routine_addrs.insert(routine.name.clone(), start_addr);
        compile_routine(&mut cb, routine, &consts)?;
    }

    cb.finalize_strings()?;

    let &main_addr = routine_addrs
        .get("main")
        .ok_or_else(|| "Missing required '/main' routine".to_string())?;
    cb.bytes[main_call_pos..main_call_pos + 4].copy_from_slice(&main_addr.to_be_bytes());

    for (patch_pos, target_name) in &cb.call_fixups {
        let &addr = routine_addrs
            .get(target_name)
            .ok_or_else(|| format!("Call to undefined routine '/{}'", target_name))?;
        cb.bytes[*patch_pos..*patch_pos + 4].copy_from_slice(&addr.to_be_bytes());
    }

    let total_end = ROM_ENTRY_PC as usize + cb.bytes.len();
    if total_end > FONT_ROM_ADDR {
        return Err(format!("Compiled ROM exceeds font boundary (0x{:06X})", total_end));
    }

    let mut rom = vec![0xFFu8; ROM_SIZE];

    // Populate exception vector table (0x000000..=0x0003FF)
    let rte_addr = ROM_ENTRY_PC + rte_stub_offset as u32;
    rom[0x00..0x04].copy_from_slice(&INITIAL_SSP.to_be_bytes());
    rom[0x04..0x08].copy_from_slice(&ROM_ENTRY_PC.to_be_bytes());
    for vec in 2..256 {
        let off = vec * 4;
        rom[off..off + 4].copy_from_slice(&rte_addr.to_be_bytes());
    }

    // Wire Autovector Level 4 (Vector 28 @ 0x000070) to `/vblank_irq` if defined
    let vblank_addr = routine_addrs.get("vblank_irq").copied().unwrap_or(rte_addr);
    rom[0x70..0x74].copy_from_slice(&vblank_addr.to_be_bytes());

    // Wire TRAP #0 (Vector 32 @ 0x000080)
    let trap0_addr = ROM_ENTRY_PC + trap0_stub_offset as u32;
    rom[0x80..0x84].copy_from_slice(&trap0_addr.to_be_bytes());

    // Copy compiled kernel code
    let code_start = ROM_ENTRY_PC as usize;
    rom[code_start..code_start + cb.bytes.len()].copy_from_slice(&cb.bytes);

    // Embed 8x8 ASCII font table at 0x00F000
    for (idx, glyph) in FONT_8X8.iter().enumerate() {
        let off = FONT_ROM_ADDR + idx * 8;
        rom[off..off + 8].copy_from_slice(glyph);
    }

    Ok(rom)
}

pub fn compile_to_sram_bin(program: &Program, base_addr: u32) -> Result<Vec<u8>, String> {
    let mut consts = HashMap::new();
    for c in &program.consts {
        consts.insert(c.name.clone(), c.val);
    }

    let mut cb = CodeBuf::new();

    // Standalone SRAM entry stub:
    //   JSR main
    //   RTS
    cb.emit_u16(0x4EB9);
    let main_call_pos = cb.pos();
    cb.emit_u32(0x00000000);
    cb.emit_u16(0x4E75);

    let mut routine_addrs = HashMap::new();
    for routine in &program.routines {
        let start_addr = base_addr + cb.pos() as u32;
        routine_addrs.insert(routine.name.clone(), start_addr);
        compile_routine(&mut cb, routine, &consts)?;
    }

    cb.finalize_strings()?;

    let &main_addr = routine_addrs
        .get("main")
        .ok_or_else(|| "Missing required '/main' routine".to_string())?;
    cb.bytes[main_call_pos..main_call_pos + 4].copy_from_slice(&main_addr.to_be_bytes());

    for (patch_pos, target_name) in &cb.call_fixups {
        let &addr = routine_addrs
            .get(target_name)
            .ok_or_else(|| format!("Call to undefined routine '/{}'", target_name))?;
        cb.bytes[*patch_pos..*patch_pos + 4].copy_from_slice(&addr.to_be_bytes());
    }

    Ok(cb.bytes)
}

fn compile_routine(
    cb: &mut CodeBuf,
    routine: &Routine,
    consts: &HashMap<String, u32>,
) -> Result<(), String> {
    let is_irq = routine.name.ends_with("_irq");
    let mut slots: HashMap<String, i16> = HashMap::new();
    let mut slot_widths: HashMap<String, Width> = HashMap::new();

    for (idx, param) in routine.params.iter().enumerate() {
        let offset = 8 + (idx as i16) * 4;
        slots.insert(param.name.clone(), offset);
        slot_widths.insert(param.name.clone(), param.width);
    }

    let mut next_local: i16 = -4;
    collect_slots(&routine.body, &mut slots, &mut slot_widths, &mut next_local);
    let frame_bytes = (-next_local - 4) as u16;

    let epilogue_label = cb.fresh_label("epilogue");
    let mut loop_exit_stack = Vec::new();

    // LINK A6, #-frame_bytes
    cb.emit_u16(0x4E56);
    cb.emit_u16((-(frame_bytes as i16)) as u16);

    // Save all working registers if this routine is an IRQ handler
    if is_irq {
        cb.emit_u16(0x48E7);
        cb.emit_u16(0xFFFE); // MOVEM.L D0-D7/A0-A6, -(A7)
    }

    for stmt in &routine.body {
        compile_stmt(
            cb,
            stmt,
            &slots,
            &slot_widths,
            consts,
            &epilogue_label,
            &mut loop_exit_stack,
        )?;
    }

    cb.bind_label(&epilogue_label);
    if is_irq {
        cb.emit_u16(0x4CDF);
        cb.emit_u16(0x7FFF); // MOVEM.L (A7)+, D0-D7/A0-A6
    }
    cb.emit_u16(0x4E5E); // UNLK A6
    if is_irq {
        cb.emit_u16(0x4E73); // RTE
    } else {
        cb.emit_u16(0x4E75); // RTS
    }

    cb.patch_local_branches()?;
    Ok(())
}

fn collect_slots(
    stmts: &[Stmt],
    slots: &mut HashMap<String, i16>,
    widths: &mut HashMap<String, Width>,
    next_local: &mut i16,
) {
    for stmt in stmts {
        match stmt {
            Stmt::SlotDecl { name, width, .. } => {
                if !slots.contains_key(name) {
                    slots.insert(name.clone(), *next_local);
                    widths.insert(name.clone(), *width);
                    *next_local -= 4;
                }
            }
            Stmt::Loop { body, .. } | Stmt::Cond { body, .. } => {
                collect_slots(body, slots, widths, next_local);
            }
            _ => {}
        }
    }
}

fn compile_stmt(
    cb: &mut CodeBuf,
    stmt: &Stmt,
    slots: &HashMap<String, i16>,
    slot_widths: &HashMap<String, Width>,
    consts: &HashMap<String, u32>,
    epilogue_label: &str,
    loop_exit_stack: &mut Vec<String>,
) -> Result<(), String> {
    match stmt {
        Stmt::Halt => {
            cb.emit_u16(0x4E72);
            cb.emit_u16(0x2700);
        }

        Stmt::Trap(vec) => {
            cb.emit_u16(0x4E40 | (*vec as u16));
        }

        Stmt::Syscall { id, args } => {
            emit_syscall(cb, id, args, slots, slot_widths, consts)?;
        }

        Stmt::IndirectCall(target) => {
            compile_expr(cb, target, slots, slot_widths, consts)?;
            cb.emit_u16(0x2040); // MOVEA.L D0, A0
            cb.emit_u16(0x4E90); // JSR (A0)
        }

        Stmt::Break => {
            let exit_label = loop_exit_stack
                .last()
                .ok_or_else(|| "'brk' used outside of '@' loop".to_string())?
                .clone();
            cb.emit_bra_w(&exit_label);
        }

        Stmt::Return(opt_expr) => {
            if let Some(expr) = opt_expr {
                compile_expr(cb, expr, slots, slot_widths, consts)?;
            }
            cb.emit_bra_w(epilogue_label);
        }

        Stmt::SlotDecl { name, width: _, init } | Stmt::Assign { name, val: init } => {
            compile_expr(cb, init, slots, slot_widths, consts)?;
            let w = match stmt {
                Stmt::SlotDecl { width, .. } => *width,
                _ => *slot_widths.get(name).unwrap_or(&Width::Long),
            };
            match w {
                Width::Byte => cb.emit_u16(0x4880), // EXT.W D0
                Width::Word => cb.emit_u16(0x48C0), // EXT.L D0
                Width::Long => {}
            }
            let &off = slots
                .get(name)
                .ok_or_else(|| format!("Unknown slot '{}'", name))?;
            cb.emit_u16(0x2D40); // MOVE.L D0, off(A6)
            cb.emit_u16(off as u16);
        }

        Stmt::BusWrite { addr, width, val } => {
            compile_expr(cb, addr, slots, slot_widths, consts)?;
            cb.emit_u16(0x2F00); // MOVE.L D0, -(A7)
            compile_expr(cb, val, slots, slot_widths, consts)?;
            cb.emit_u16(0x205F); // MOVEA.L (A7)+, A0
            match width {
                Width::Byte => cb.emit_u16(0x1080), // MOVE.B D0, (A0)
                Width::Word => cb.emit_u16(0x3080), // MOVE.W D0, (A0)
                Width::Long => cb.emit_u16(0x2080), // MOVE.L D0, (A0)
            }
        }

        Stmt::Call { target, args } => {
            for arg in args.iter().rev() {
                compile_expr(cb, arg, slots, slot_widths, consts)?;
                cb.emit_u16(0x2F00); // MOVE.L D0, -(A7)
            }
            cb.emit_u16(0x4EB9); // JSR target
            let fix_pos = cb.pos();
            cb.emit_u32(0x00000000);
            cb.call_fixups.push((fix_pos, target.clone()));

            if !args.is_empty() {
                let stack_cleanup = (args.len() * 4) as i16;
                cb.emit_u16(0x4FEF); // LEA cleanup(A7), A7
                cb.emit_u16(stack_cleanup as u16);
            }
        }

        Stmt::Cond { cond, body } => {
            let skip_label = cb.fresh_label("endif");
            compile_expr(cb, cond, slots, slot_widths, consts)?;
            cb.emit_u16(0x4A80); // TST.L D0
            cb.emit_beq_w(&skip_label);

            for s in body {
                compile_stmt(cb, s, slots, slot_widths, consts, epilogue_label, loop_exit_stack)?;
            }
            cb.bind_label(&skip_label);
        }

        Stmt::Loop { cond, body } => {
            let head_label = cb.fresh_label("loop_head");
            let exit_label = cb.fresh_label("loop_exit");

            cb.bind_label(&head_label);
            compile_expr(cb, cond, slots, slot_widths, consts)?;
            cb.emit_u16(0x4A80); // TST.L D0
            cb.emit_beq_w(&exit_label);

            loop_exit_stack.push(exit_label.clone());
            for s in body {
                compile_stmt(cb, s, slots, slot_widths, consts, epilogue_label, loop_exit_stack)?;
            }
            loop_exit_stack.pop();

            cb.emit_bra_w(&head_label);
            cb.bind_label(&exit_label);
        }
    }
    Ok(())
}

fn emit_syscall(
    cb: &mut CodeBuf,
    id: &Expr,
    args: &[Expr],
    slots: &HashMap<String, i16>,
    slot_widths: &HashMap<String, Width>,
    consts: &HashMap<String, u32>,
) -> Result<(), String> {
    if args.len() > 3 {
        return Err("syscall supports at most 3 arguments (D1..D3)".to_string());
    }
    compile_expr(cb, id, slots, slot_widths, consts)?;
    cb.emit_u16(0x2F00); // push id
    for arg in args {
        compile_expr(cb, arg, slots, slot_widths, consts)?;
        cb.emit_u16(0x2F00); // push arg
    }
    for idx in (0..args.len()).rev() {
        let pop_op = match idx {
            0 => 0x221F, // MOVE.L (A7)+, D1
            1 => 0x241F, // MOVE.L (A7)+, D2
            2 => 0x261F, // MOVE.L (A7)+, D3
            _ => unreachable!(),
        };
        cb.emit_u16(pop_op);
    }
    cb.emit_u16(0x201F); // MOVE.L (A7)+, D0
    cb.emit_u16(0x4E40); // TRAP #0
    Ok(())
}

fn compile_expr(
    cb: &mut CodeBuf,
    expr: &Expr,
    slots: &HashMap<String, i16>,
    slot_widths: &HashMap<String, Width>,
    consts: &HashMap<String, u32>,
) -> Result<(), String> {
    match expr {
        Expr::Int(v) => {
            cb.emit_u16(0x203C); // MOVE.L #imm, D0
            cb.emit_u32(*v);
        }

        Expr::Char(c) => {
            cb.emit_u16(0x203C);
            cb.emit_u32(*c as u32);
        }

        Expr::Str(bytes) => {
            cb.emit_lea_pc_string(bytes.clone());
            cb.emit_u16(0x2008); // MOVE.L A0, D0
        }

        Expr::Ident(name) => {
            if let Some(&val) = consts.get(name) {
                cb.emit_u16(0x203C);
                cb.emit_u32(val);
            } else if let Some(&off) = slots.get(name) {
                cb.emit_u16(0x202E); // MOVE.L off(A6), D0
                cb.emit_u16(off as u16);
            } else {
                return Err(format!("Undefined identifier '{}'", name));
            }
        }

        Expr::Deref { addr, width } => {
            compile_expr(cb, addr, slots, slot_widths, consts)?;
            cb.emit_u16(0x2040); // MOVEA.L D0, A0
            cb.emit_u16(0x203C); // MOVE.L #0, D0
            cb.emit_u32(0);
            match width {
                Width::Byte => cb.emit_u16(0x1010), // MOVE.B (A0), D0
                Width::Word => cb.emit_u16(0x3010), // MOVE.W (A0), D0
                Width::Long => cb.emit_u16(0x2010), // MOVE.L (A0), D0
            }
        }

        Expr::Syscall { id, args } => {
            emit_syscall(cb, id, args, slots, slot_widths, consts)?;
        }

        Expr::Call { target, args } => {
            for arg in args.iter().rev() {
                compile_expr(cb, arg, slots, slot_widths, consts)?;
                cb.emit_u16(0x2F00); // MOVE.L D0, -(A7)
            }
            cb.emit_u16(0x4EB9); // JSR target
            let fix_pos = cb.pos();
            cb.emit_u32(0x00000000);
            cb.call_fixups.push((fix_pos, target.clone()));

            if !args.is_empty() {
                let cleanup = (args.len() * 4) as i16;
                cb.emit_u16(0x4FEF);
                cb.emit_u16(cleanup as u16);
            }
        }

        Expr::Binary { op, lhs, rhs } => {
            compile_expr(cb, lhs, slots, slot_widths, consts)?;
            cb.emit_u16(0x2F00); // MOVE.L D0, -(A7)
            compile_expr(cb, rhs, slots, slot_widths, consts)?;
            cb.emit_u16(0x2200); // MOVE.L D0, D1 (rhs -> D1)
            cb.emit_u16(0x201F); // MOVE.L (A7)+, D0 (lhs -> D0)

            match op {
                BinOp::Add => cb.emit_u16(0xD081),    // ADD.L D1, D0
                BinOp::Sub => cb.emit_u16(0x9081),    // SUB.L D1, D0
                BinOp::Mul => cb.emit_u16(0xC0C1),    // MULU.W D1, D0
                BinOp::BitAnd => cb.emit_u16(0xC081), // AND.L D1, D0
                BinOp::BitOr => cb.emit_u16(0x8081),  // OR.L D1, D0
                BinOp::BitXor => cb.emit_u16(0xB380), // EOR.L D1, D0
                BinOp::Shl => cb.emit_u16(0xE3A8),    // LSL.L D1, D0
                BinOp::Shr => cb.emit_u16(0xE2A8),    // LSR.L D1, D0
                BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => {
                    cb.emit_u16(0xB081); // CMP.L D1, D0
                    let cc = match op {
                        BinOp::Eq => 0x7,
                        BinOp::NotEq => 0x6,
                        BinOp::Lt => 0xD,
                        BinOp::Gt => 0xE,
                        BinOp::LtEq => 0xF,
                        BinOp::GtEq => 0xC,
                        _ => unreachable!(),
                    };
                    cb.emit_u16(0x50C0 | (cc << 8)); // Scc D0
                    cb.emit_u16(0x0280); // ANDI.L #1, D0
                    cb.emit_u32(1);
                }
                BinOp::LogAnd => {
                    let false_lbl = cb.fresh_label("and_f");
                    let done_lbl = cb.fresh_label("and_d");
                    cb.emit_u16(0x4A80); // TST.L D0
                    cb.emit_beq_w(&false_lbl);
                    cb.emit_u16(0x4A81); // TST.L D1
                    cb.emit_beq_w(&false_lbl);
                    cb.emit_u16(0x203C);
                    cb.emit_u32(1);
                    cb.emit_bra_w(&done_lbl);
                    cb.bind_label(&false_lbl);
                    cb.emit_u16(0x203C);
                    cb.emit_u32(0);
                    cb.bind_label(&done_lbl);
                }
                BinOp::LogOr => {
                    let true_lbl = cb.fresh_label("or_t");
                    let done_lbl = cb.fresh_label("or_d");
                    cb.emit_u16(0x4A80); // TST.L D0
                    cb.emit_bne_w(&true_lbl);
                    cb.emit_u16(0x4A81); // TST.L D1
                    cb.emit_bne_w(&true_lbl);
                    cb.emit_u16(0x203C);
                    cb.emit_u32(0);
                    cb.emit_bra_w(&done_lbl);
                    cb.bind_label(&true_lbl);
                    cb.emit_u16(0x203C);
                    cb.emit_u32(1);
                    cb.bind_label(&done_lbl);
                }
            }
        }
    }
    Ok(())
}