use std::collections::HashMap;
use crate::ast::{BinOp, Expr, Program, Routine, Stmt, Width};

const FONT8X8_ROM_OFFSET: usize = 0xF000;

const FONT8X8_BASIC: [[u8; 8]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // 0x20 ' '
    [0x18, 0x3C, 0x3C, 0x18, 0x18, 0x00, 0x18, 0x00], // 0x21 '!'
    [0x36, 0x36, 0x14, 0x00, 0x00, 0x00, 0x00, 0x00], // 0x22 '"'
    [0x36, 0x36, 0x7F, 0x36, 0x7F, 0x36, 0x36, 0x00], // 0x23 '#'
    [0x0C, 0x3E, 0x03, 0x1E, 0x30, 0x1F, 0x0C, 0x00], // 0x24 '$'
    [0x00, 0x63, 0x33, 0x18, 0x0C, 0x66, 0x63, 0x00], // 0x25 '%'
    [0x1C, 0x36, 0x1C, 0x6E, 0x3B, 0x33, 0x6E, 0x00], // 0x26 '&'
    [0x06, 0x06, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00], // 0x27 '''
    [0x18, 0x0C, 0x06, 0x06, 0x06, 0x0C, 0x18, 0x00], // 0x28 '('
    [0x06, 0x0C, 0x18, 0x18, 0x18, 0x0C, 0x06, 0x00], // 0x29 ')'
    [0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00], // 0x2A '*'
    [0x00, 0x0C, 0x0C, 0x3F, 0x0C, 0x0C, 0x00, 0x00], // 0x2B '+'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C, 0x06], // 0x2C ','
    [0x00, 0x00, 0x00, 0x3F, 0x00, 0x00, 0x00, 0x00], // 0x2D '-'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C, 0x00], // 0x2E '.'
    [0x60, 0x30, 0x18, 0x0C, 0x06, 0x03, 0x01, 0x00], // 0x2F '/'
    [0x3E, 0x63, 0x73, 0x7B, 0x6F, 0x67, 0x3E, 0x00], // 0x30 '0'
    [0x0C, 0x0E, 0x0C, 0x0C, 0x0C, 0x0C, 0x3F, 0x00], // 0x31 '1'
    [0x1E, 0x33, 0x30, 0x1C, 0x06, 0x33, 0x3F, 0x00], // 0x32 '2'
    [0x1E, 0x33, 0x30, 0x1C, 0x30, 0x33, 0x1E, 0x00], // 0x33 '3'
    [0x38, 0x3C, 0x36, 0x33, 0x7F, 0x30, 0x78, 0x00], // 0x34 '4'
    [0x3F, 0x03, 0x1F, 0x30, 0x30, 0x33, 0x1E, 0x00], // 0x35 '5'
    [0x1C, 0x06, 0x03, 0x1F, 0x33, 0x33, 0x1E, 0x00], // 0x36 '6'
    [0x3F, 0x33, 0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x00], // 0x37 '7'
    [0x1E, 0x33, 0x33, 0x1E, 0x33, 0x33, 0x1E, 0x00], // 0x38 '8'
    [0x1E, 0x33, 0x33, 0x3E, 0x30, 0x18, 0x0E, 0x00], // 0x39 '9'
    [0x00, 0x0C, 0x0C, 0x00, 0x00, 0x0C, 0x0C, 0x00], // 0x3A ':'
    [0x00, 0x0C, 0x0C, 0x00, 0x00, 0x0C, 0x0C, 0x06], // 0x3B ';'
    [0x18, 0x0C, 0x06, 0x03, 0x06, 0x0C, 0x18, 0x00], // 0x3C '<'
    [0x00, 0x00, 0x3F, 0x00, 0x00, 0x3F, 0x00, 0x00], // 0x3D '='
    [0x06, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x06, 0x00], // 0x3E '>'
    [0x1E, 0x33, 0x30, 0x18, 0x0C, 0x00, 0x0C, 0x00], // 0x3F '?'
    [0x3E, 0x63, 0x7B, 0x7B, 0x7B, 0x03, 0x1E, 0x00], // 0x40 '@'
    [0x0C, 0x1E, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x00], // 0x41 'A'
    [0x3F, 0x66, 0x66, 0x3E, 0x66, 0x66, 0x3F, 0x00], // 0x42 'B'
    [0x3C, 0x66, 0x03, 0x03, 0x03, 0x66, 0x3C, 0x00], // 0x43 'C'
    [0x1F, 0x36, 0x66, 0x66, 0x66, 0x36, 0x1F, 0x00], // 0x44 'D'
    [0x7F, 0x46, 0x16, 0x1E, 0x16, 0x46, 0x7F, 0x00], // 0x45 'E'
    [0x7F, 0x46, 0x16, 0x1E, 0x16, 0x06, 0x0F, 0x00], // 0x46 'F'
    [0x3C, 0x66, 0x03, 0x03, 0x73, 0x66, 0x7C, 0x00], // 0x47 'G'
    [0x33, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x33, 0x00], // 0x48 'H'
    [0x1E, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00], // 0x49 'I'
    [0x78, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1E, 0x00], // 0x4A 'J'
    [0x67, 0x66, 0x36, 0x1E, 0x36, 0x66, 0x67, 0x00], // 0x4B 'K'
    [0x0F, 0x06, 0x06, 0x06, 0x46, 0x66, 0x7F, 0x00], // 0x4C 'L'
    [0x63, 0x77, 0x7F, 0x7F, 0x6B, 0x63, 0x63, 0x00], // 0x4D 'M'
    [0x63, 0x67, 0x6F, 0x7B, 0x73, 0x63, 0x63, 0x00], // 0x4E 'N'
    [0x1C, 0x36, 0x63, 0x63, 0x63, 0x36, 0x1C, 0x00], // 0x4F 'O'
    [0x3F, 0x66, 0x66, 0x3E, 0x06, 0x06, 0x0F, 0x00], // 0x50 'P'
    [0x1E, 0x33, 0x33, 0x33, 0x3B, 0x1E, 0x38, 0x00], // 0x51 'Q'
    [0x3F, 0x66, 0x66, 0x3E, 0x36, 0x66, 0x67, 0x00], // 0x52 'R'
    [0x1E, 0x33, 0x07, 0x0E, 0x38, 0x33, 0x1E, 0x00], // 0x53 'S'
    [0x3F, 0x2D, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00], // 0x54 'T'
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x3F, 0x00], // 0x55 'U'
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x1E, 0x0C, 0x00], // 0x56 'V'
    [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00], // 0x57 'W'
    [0x63, 0x63, 0x36, 0x1C, 0x1C, 0x36, 0x63, 0x00], // 0x58 'X'
    [0x33, 0x33, 0x33, 0x1E, 0x0C, 0x0C, 0x1E, 0x00], // 0x59 'Y'
    [0x7F, 0x63, 0x31, 0x18, 0x4C, 0x66, 0x7F, 0x00], // 0x5A 'Z'
    [0x1E, 0x06, 0x06, 0x06, 0x06, 0x06, 0x1E, 0x00], // 0x5B '['
    [0x03, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00], // 0x5C '\'
    [0x1E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x1E, 0x00], // 0x5D ']'
    [0x08, 0x1C, 0x36, 0x63, 0x00, 0x00, 0x00, 0x00], // 0x5E '^'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF], // 0x5F '_'
    [0x0C, 0x0C, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00], // 0x60 '`'
    [0x00, 0x00, 0x1E, 0x30, 0x3E, 0x33, 0x6E, 0x00], // 0x61 'a'
    [0x07, 0x06, 0x06, 0x3E, 0x66, 0x66, 0x3B, 0x00], // 0x62 'b'
    [0x00, 0x00, 0x1E, 0x33, 0x03, 0x33, 0x1E, 0x00], // 0x63 'c'
    [0x38, 0x30, 0x30, 0x3E, 0x33, 0x33, 0x6E, 0x00], // 0x64 'd'
    [0x00, 0x00, 0x1E, 0x33, 0x3F, 0x03, 0x1E, 0x00], // 0x65 'e'
    [0x1C, 0x36, 0x06, 0x0F, 0x06, 0x06, 0x0F, 0x00], // 0x66 'f'
    [0x00, 0x00, 0x6E, 0x33, 0x33, 0x3E, 0x30, 0x1F], // 0x67 'g'
    [0x07, 0x06, 0x36, 0x6E, 0x66, 0x66, 0x67, 0x00], // 0x68 'h'
    [0x0C, 0x00, 0x0E, 0x0C, 0x0C, 0x0C, 0x1E, 0x00], // 0x69 'i'
    [0x30, 0x00, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1E], // 0x6A 'j'
    [0x07, 0x06, 0x66, 0x36, 0x1E, 0x36, 0x67, 0x00], // 0x6B 'k'
    [0x0E, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00], // 0x6C 'l'
    [0x00, 0x00, 0x33, 0x7F, 0x7F, 0x6B, 0x63, 0x00], // 0x6D 'm'
    [0x00, 0x00, 0x1F, 0x33, 0x33, 0x33, 0x33, 0x00], // 0x6E 'n'
    [0x00, 0x00, 0x1E, 0x33, 0x33, 0x33, 0x1E, 0x00], // 0x6F 'o'
    [0x00, 0x00, 0x3B, 0x66, 0x66, 0x3E, 0x06, 0x0F], // 0x70 'p'
    [0x00, 0x00, 0x6E, 0x33, 0x33, 0x3E, 0x30, 0x78], // 0x71 'q'
    [0x00, 0x00, 0x3B, 0x6E, 0x66, 0x06, 0x0F, 0x00], // 0x72 'r'
    [0x00, 0x00, 0x3E, 0x03, 0x1E, 0x30, 0x1F, 0x00], // 0x73 's'
    [0x08, 0x0C, 0x3E, 0x0C, 0x0C, 0x2C, 0x18, 0x00], // 0x74 't'
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x33, 0x6E, 0x00], // 0x75 'u'
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x1E, 0x0C, 0x00], // 0x76 'v'
    [0x00, 0x00, 0x63, 0x6B, 0x7F, 0x7F, 0x36, 0x00], // 0x77 'w'
    [0x00, 0x00, 0x63, 0x36, 0x1C, 0x36, 0x63, 0x00], // 0x78 'x'
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x3E, 0x30, 0x1F], // 0x79 'y'
    [0x00, 0x00, 0x3F, 0x19, 0x0C, 0x26, 0x3F, 0x00], // 0x7A 'z'
    [0x38, 0x0C, 0x0C, 0x07, 0x0C, 0x0C, 0x38, 0x00], // 0x7B '{'
    [0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x18, 0x00], // 0x7C '|'
    [0x07, 0x0C, 0x0C, 0x38, 0x0C, 0x0C, 0x07, 0x00], // 0x7D '}'
    [0x6E, 0x3B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // 0x7E '~'
];

pub struct M68kEmitter {
    buf: Vec<u8>,
    base_addr: u32,
    cursor: usize,
    consts: HashMap<String, u32>,
    labels: HashMap<String, usize>,
    fixups: Vec<(usize, String, bool)>,
    string_pool: Vec<(String, Vec<u8>)>,
    label_counter: usize,
    loop_break_stack: Vec<String>,
    current_epilogue_label: String,
}

impl M68kEmitter {
    pub fn new() -> Self {
        Self {
            buf: vec![0u8; 64 * 1024],
            base_addr: 0x0000_0000,
            cursor: 0x0400,
            consts: HashMap::new(),
            labels: HashMap::new(),
            fixups: Vec::new(),
            string_pool: Vec::new(),
            label_counter: 0,
            loop_break_stack: Vec::new(),
            current_epilogue_label: String::new(),
        }
    }

    fn fresh_label(&mut self, prefix: &str) -> String {
        let id = self.label_counter;
        self.label_counter += 1;
        format!("__hum_{}_{}", prefix, id)
    }

    fn emit_u16(&mut self, word: u16) {
        self.buf[self.cursor..self.cursor + 2].copy_from_slice(&word.to_be_bytes());
        self.cursor += 2;
    }

    fn emit_u32(&mut self, long: u32) {
        self.buf[self.cursor..self.cursor + 4].copy_from_slice(&long.to_be_bytes());
        self.cursor += 4;
    }

    fn mark_label(&mut self, name: &str) {
        self.labels.insert(name.to_string(), self.cursor);
    }

    pub fn compile(mut self, prog: &Program) -> Result<Vec<u8>, String> {
        self.base_addr = 0x0000_0000;
        for c in &prog.consts {
            self.consts.insert(c.name.clone(), c.val);
        }

        // Vector 0: SSP = 0x00100000, Vector 1: Initial PC = 0x000400
        self.buf[0..4].copy_from_slice(&0x0010_0000u32.to_be_bytes());
        self.buf[4..8].copy_from_slice(&0x0000_0400u32.to_be_bytes());

        // Vector 32 (0x000080): TRAP #0 Kernel Syscall Handler
        if prog.routines.iter().any(|r| r.name == "slag_syscall") {
            self.fixups.push((0x0080, "__hum_trap0_entry".to_string(), false));
        }

        // Boot stub at 0x000400: JSR fn_main; STOP #$2700
        self.emit_u16(0x4EB9);
        self.fixups.push((self.cursor, "fn_main".to_string(), false));
        self.emit_u32(0);
        self.emit_u16(0x4E72);
        self.emit_u16(0x2700);

        if prog.routines.iter().any(|r| r.name == "slag_syscall") {
            self.mark_label("__hum_trap0_entry");
            // MOVEM.L D1-D7/A0-A6, -(A7) -> 0x48E7 0x7FFE
            self.emit_u16(0x48E7);
            self.emit_u16(0x7FFE);
            // Push args right-to-left: D3, D2, D1, D0
            self.emit_u16(0x2F03);
            self.emit_u16(0x2F02);
            self.emit_u16(0x2F01);
            self.emit_u16(0x2F00);
            // JSR fn_slag_syscall
            self.emit_u16(0x4EB9);
            self.fixups.push((self.cursor, "fn_slag_syscall".to_string(), false));
            self.emit_u32(0);
            // ADDA.L #16, A7
            self.emit_u16(0xDFFC);
            self.emit_u32(16);
            // MOVEM.L (A7)+, D1-D7/A0-A6 -> 0x4CDF 0x7FFE (leaves return value in D0!)
            self.emit_u16(0x4CDF);
            self.emit_u16(0x7FFE);
            // RTE -> 0x4E73
            self.emit_u16(0x4E73);
        }

        for routine in &prog.routines {
            self.compile_routine(routine)?;
        }

        self.emit_string_pool();

        if self.cursor > FONT8X8_ROM_OFFSET {
            return Err("Code/strings overflowed into FONT8X8 ROM area (0xF000)".to_string());
        }
        for (glyph_idx, glyph) in FONT8X8_BASIC.iter().enumerate() {
            let base = FONT8X8_ROM_OFFSET + glyph_idx * 8;
            self.buf[base..base + 8].copy_from_slice(glyph);
        }

        self.resolve_fixups()?;
        Ok(self.buf)
    }

    pub fn compile_user_bin(mut self, prog: &Program, base_addr: u32) -> Result<Vec<u8>, String> {
        self.base_addr = base_addr;
        self.cursor = 0;
        for c in &prog.consts {
            self.consts.insert(c.name.clone(), c.val);
        }

        // Entry stub at base_addr: JSR fn_main; RTS
        self.emit_u16(0x4EB9);
        self.fixups.push((self.cursor, "fn_main".to_string(), false));
        self.emit_u32(0);
        self.emit_u16(0x4E75);

        for routine in &prog.routines {
            self.compile_routine(routine)?;
        }

        self.emit_string_pool();
        self.resolve_fixups()?;
        Ok(self.buf[..self.cursor].to_vec())
    }

    fn emit_string_pool(&mut self) {
        for (label, bytes) in self.string_pool.clone() {
            if self.cursor & 1 != 0 {
                self.buf[self.cursor] = 0;
                self.cursor += 1;
            }
            self.mark_label(&label);
            for &b in &bytes {
                self.buf[self.cursor] = b;
                self.cursor += 1;
            }
            self.buf[self.cursor] = 0;
            self.cursor += 1;
        }
        if self.cursor & 1 != 0 {
            self.buf[self.cursor] = 0;
            self.cursor += 1;
        }
    }

    fn resolve_fixups(&mut self) -> Result<(), String> {
        for (patch_off, label, is_rel16) in &self.fixups {
            let &target_off = self
                .labels
                .get(label)
                .ok_or_else(|| format!("Undefined routine or label '{}'", label))?;

            if *is_rel16 {
                let disp = (target_off as i32) - (*patch_off as i32);
                if !(-32768..=32767).contains(&disp) {
                    return Err(format!("Branch displacement out of 16-bit range for '{}'", label));
                }
                self.buf[*patch_off..*patch_off + 2].copy_from_slice(&(disp as i16).to_be_bytes());
            } else {
                let abs_addr = self.base_addr + (target_off as u32);
                self.buf[*patch_off..*patch_off + 4].copy_from_slice(&abs_addr.to_be_bytes());
            }
        }
        Ok(())
    }

    fn compile_routine(&mut self, routine: &Routine) -> Result<(), String> {
        self.mark_label(&format!("fn_{}", routine.name));
        let epilogue_lbl = self.fresh_label(&format!("ret_{}", routine.name));
        self.current_epilogue_label = epilogue_lbl.clone();

        let mut slots: HashMap<String, i16> = HashMap::new();
        for (idx, param) in routine.params.iter().enumerate() {
            slots.insert(param.name.clone(), 8 + (idx as i16) * 4);
        }

        let mut local_bytes: i16 = 0;
        Self::collect_locals(&routine.body, &mut slots, &mut local_bytes);

        self.emit_u16(0x4E56);
        self.emit_u16((-local_bytes) as u16);

        for stmt in &routine.body {
            self.compile_stmt(stmt, &slots)?;
        }

        self.mark_label(&epilogue_lbl);
        self.emit_u16(0x4E5E);
        self.emit_u16(0x4E75);
        Ok(())
    }

    fn collect_locals(stmts: &[Stmt], slots: &mut HashMap<String, i16>, local_bytes: &mut i16) {
        for stmt in stmts {
            match stmt {
                Stmt::SlotDecl { name, .. } => {
                    if !slots.contains_key(name) {
                        *local_bytes += 4;
                        slots.insert(name.clone(), -*local_bytes);
                    }
                }
                Stmt::Loop { body, .. } | Stmt::Cond { body, .. } => {
                    Self::collect_locals(body, slots, local_bytes);
                }
                _ => {}
            }
        }
    }

    fn emit_call(&mut self, target: &str, args: &[Expr], slots: &HashMap<String, i16>) -> Result<(), String> {
        for arg in args.iter().rev() {
            self.compile_expr(arg, slots)?;
            self.emit_u16(0x2F00);
        }
        self.emit_u16(0x4EB9);
        self.fixups.push((self.cursor, format!("fn_{}", target), false));
        self.emit_u32(0);

        if !args.is_empty() {
            self.emit_u16(0xDFFC);
            self.emit_u32((args.len() * 4) as u32);
        }
        Ok(())
    }

    fn emit_syscall(&mut self, id: &Expr, args: &[Expr], slots: &HashMap<String, i16>) -> Result<(), String> {
        let count = args.len().min(3);
        for arg in &args[..count] {
            self.compile_expr(arg, slots)?;
            self.emit_u16(0x2F00);
        }
        self.compile_expr(id, slots)?;
        for idx in (0..count).rev() {
            let pop_op = match idx {
                0 => 0x221F,
                1 => 0x241F,
                2 => 0x261F,
                _ => unreachable!(),
            };
            self.emit_u16(pop_op);
        }
        self.emit_u16(0x4E40);
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt, slots: &HashMap<String, i16>) -> Result<(), String> {
        match stmt {
            Stmt::Halt => {
                self.emit_u16(0x4E72);
                self.emit_u16(0x2700);
            }
            Stmt::Trap(vec) => {
                self.emit_u16(0x4E40 | (*vec as u16 & 0x0F));
            }
            Stmt::Syscall { id, args } => {
                self.emit_syscall(id, args, slots)?;
            }
            Stmt::Return(opt_expr) => {
                if let Some(expr) = opt_expr {
                    self.compile_expr(expr, slots)?;
                }
                self.emit_u16(0x6000);
                self.fixups.push((self.cursor, self.current_epilogue_label.clone(), true));
                self.emit_u16(0);
            }
            Stmt::Break => {
                let end_lbl = self
                    .loop_break_stack
                    .last()
                    .ok_or_else(|| "'brk' used outside of a '@' loop".to_string())?
                    .clone();
                self.emit_u16(0x6000);
                self.fixups.push((self.cursor, end_lbl, true));
                self.emit_u16(0);
            }
            Stmt::IndirectCall(addr_expr) => {
                self.compile_expr(addr_expr, slots)?;
                self.emit_u16(0x2040);
                self.emit_u16(0x4E90);
            }
            Stmt::SlotDecl { name, init, .. } | Stmt::Assign { name, val: init } => {
                self.compile_expr(init, slots)?;
                let &off = slots.get(name).ok_or_else(|| format!("Unknown slot '{}'", name))?;
                self.emit_u16(0x2D40);
                self.emit_u16(off as u16);
            }
            Stmt::BusWrite { addr, width, val } => {
                self.compile_expr(val, slots)?;
                self.emit_u16(0x2F00);
                self.compile_expr(addr, slots)?;
                self.emit_u16(0x2040);
                self.emit_u16(0x201F);
                match width {
                    Width::Byte => self.emit_u16(0x1080),
                    Width::Word => self.emit_u16(0x3080),
                    Width::Long => self.emit_u16(0x2080),
                }
            }
            Stmt::Cond { cond, body } => {
                let end_lbl = self.fresh_label("endif");
                self.compile_expr(cond, slots)?;
                self.emit_u16(0x4A80);
                self.emit_u16(0x6700);
                self.fixups.push((self.cursor, end_lbl.clone(), true));
                self.emit_u16(0);
                for s in body {
                    self.compile_stmt(s, slots)?;
                }
                self.mark_label(&end_lbl);
            }
            Stmt::Loop { cond, body } => {
                let top_lbl = self.fresh_label("loop");
                let end_lbl = self.fresh_label("endloop");
                self.loop_break_stack.push(end_lbl.clone());
                self.mark_label(&top_lbl);
                self.compile_expr(cond, slots)?;
                self.emit_u16(0x4A80);
                self.emit_u16(0x6700);
                self.fixups.push((self.cursor, end_lbl.clone(), true));
                self.emit_u16(0);
                for s in body {
                    self.compile_stmt(s, slots)?;
                }
                self.emit_u16(0x6000);
                self.fixups.push((self.cursor, top_lbl, true));
                self.emit_u16(0);
                self.mark_label(&end_lbl);
                self.loop_break_stack.pop();
            }
            Stmt::Call { target, args } => {
                self.emit_call(target, args, slots)?;
            }
        }
        Ok(())
    }

    fn compile_expr(&mut self, expr: &Expr, slots: &HashMap<String, i16>) -> Result<(), String> {
        match expr {
            Expr::Int(v) => {
                self.emit_u16(0x203C);
                self.emit_u32(*v);
            }
            Expr::Char(c) => {
                self.emit_u16(0x7000 | (*c as u16));
            }
            Expr::Str(bytes) => {
                let lbl = self.fresh_label("str");
                self.string_pool.push((lbl.clone(), bytes.clone()));
                self.emit_u16(0x41F9);
                self.fixups.push((self.cursor, lbl, false));
                self.emit_u32(0);
                self.emit_u16(0x2008);
            }
            Expr::Ident(name) => {
                if let Some(&val) = self.consts.get(name) {
                    self.emit_u16(0x203C);
                    self.emit_u32(val);
                } else if let Some(&off) = slots.get(name) {
                    self.emit_u16(0x202E);
                    self.emit_u16(off as u16);
                } else {
                    return Err(format!("Undefined identifier '{}'", name));
                }
            }
            Expr::Call { target, args } => {
                self.emit_call(target, args, slots)?;
            }
            Expr::Syscall { id, args } => {
                self.emit_syscall(id, args, slots)?;
            }
            Expr::Deref { addr, width } => {
                self.compile_expr(addr, slots)?;
                self.emit_u16(0x2040);
                self.emit_u16(0x7000);
                match width {
                    Width::Byte => self.emit_u16(0x1010),
                    Width::Word => self.emit_u16(0x3010),
                    Width::Long => self.emit_u16(0x2010),
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                self.compile_expr(lhs, slots)?;
                self.emit_u16(0x2F00);
                self.compile_expr(rhs, slots)?;
                self.emit_u16(0x2200);
                self.emit_u16(0x201F);
                match op {
                    BinOp::Add    => self.emit_u16(0xD081),
                    BinOp::Sub    => self.emit_u16(0x9081),
                    BinOp::Mul    => self.emit_u16(0xC1C1),
                    BinOp::BitAnd => self.emit_u16(0xC081),
                    BinOp::BitOr  => self.emit_u16(0x8081),
                    BinOp::BitXor => self.emit_u16(0xB380),
                    BinOp::Shl    => self.emit_u16(0xE3A8),
                    BinOp::Shr    => self.emit_u16(0xE2A8),
                    BinOp::LogAnd => {
                        self.emit_u16(0x4A80);
                        self.emit_u16(0x6708);
                        self.emit_u16(0x4A81);
                        self.emit_u16(0x6704);
                        self.emit_u16(0x7001);
                        self.emit_u16(0x6002);
                        self.emit_u16(0x7000);
                    }
                    BinOp::LogOr => {
                        self.emit_u16(0x8081);
                        self.emit_u16(0x6704);
                        self.emit_u16(0x7001);
                        self.emit_u16(0x6002);
                        self.emit_u16(0x7000);
                    }
                    BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => {
                        self.emit_u16(0xB081);
                        let branch_op = match op {
                            BinOp::Eq    => 0x6704,
                            BinOp::NotEq => 0x6604,
                            BinOp::Lt    => 0x6D04,
                            BinOp::Gt    => 0x6E04,
                            BinOp::LtEq  => 0x6F04,
                            BinOp::GtEq  => 0x6C04,
                            _ => unreachable!(),
                        };
                        self.emit_u16(branch_op);
                        self.emit_u16(0x7000);
                        self.emit_u16(0x6002);
                        self.emit_u16(0x7001);
                    }
                }
            }
        }
        Ok(())
    }
}