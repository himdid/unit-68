use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::time::Instant;
use crate::ast::{BinOp, Expr, Program, Routine, Stmt, Width};

const MEM_SIZE: usize = 16 * 1024 * 1024; // 16 MB flat address space (matches 24-bit bus)

pub struct HumVm {
    pub mem: Vec<u8>,
    consts: HashMap<String, u32>,
    routines: HashMap<String, Routine>,
    boot_time: Instant,
}

enum Flow {
    Next,
    Break,
    Return(u32),
    Halt,
}

impl HumVm {
    pub fn new(program: &Program) -> Self {
        let mut consts = HashMap::new();
        for c in &program.consts {
            consts.insert(c.name.clone(), c.val);
        }
        let mut routines = HashMap::new();
        for r in &program.routines {
            routines.insert(r.name.clone(), r.clone());
        }
        Self {
            mem: vec![0u8; MEM_SIZE],
            consts,
            routines,
            boot_time: Instant::now(),
        }
    }

    pub fn run(&mut self) -> Result<u32, String> {
        let main = self
            .routines
            .get("main")
            .cloned()
            .ok_or_else(|| "Missing required '/main' routine".to_string())?;
        self.exec_routine(&main, &[])
    }

    fn read_bus(&self, addr: u32, width: Width) -> u32 {
        let a = (addr as usize) & (MEM_SIZE - 1);
        match width {
            Width::Byte => self.mem[a] as u32,
            Width::Word => u16::from_be_bytes([self.mem[a], self.mem[(a + 1) & (MEM_SIZE - 1)]]) as u32,
            Width::Long => u32::from_be_bytes([
                self.mem[a],
                self.mem[(a + 1) & (MEM_SIZE - 1)],
                self.mem[(a + 2) & (MEM_SIZE - 1)],
                self.mem[(a + 3) & (MEM_SIZE - 1)],
            ]),
        }
    }

    fn write_bus(&mut self, addr: u32, width: Width, val: u32) {
        let a = (addr as usize) & (MEM_SIZE - 1);
        match width {
            Width::Byte => self.mem[a] = val as u8,
            Width::Word => {
                let b = (val as u16).to_be_bytes();
                self.mem[a] = b[0];
                self.mem[(a + 1) & (MEM_SIZE - 1)] = b[1];
            }
            Width::Long => {
                let b = val.to_be_bytes();
                self.mem[a] = b[0];
                self.mem[(a + 1) & (MEM_SIZE - 1)] = b[1];
                self.mem[(a + 2) & (MEM_SIZE - 1)] = b[2];
                self.mem[(a + 3) & (MEM_SIZE - 1)] = b[3];
            }
        }
    }

    fn alloc_string(&mut self, bytes: &[u8]) -> u32 {
        // Place host string literals in high scratch region 0x080000+
        static mut NEXT_STR: u32 = 0x080000;
        let addr = unsafe {
            let cur = NEXT_STR;
            NEXT_STR = (cur + bytes.len() as u32 + 2) & !1;
            if NEXT_STR >= 0x0F0000 {
                NEXT_STR = 0x080000;
            }
            cur
        };
        for (i, &b) in bytes.iter().enumerate() {
            self.write_bus(addr + i as u32, Width::Byte, b as u32);
        }
        self.write_bus(addr + bytes.len() as u32, Width::Byte, 0);
        addr
    }

    fn exec_routine(&mut self, routine: &Routine, args: &[u32]) -> Result<u32, String> {
        let mut locals: HashMap<String, u32> = HashMap::new();
        for (idx, param) in routine.params.iter().enumerate() {
            let val = args.get(idx).copied().unwrap_or(0);
            locals.insert(param.name.clone(), val);
        }

        match self.exec_block(&routine.body, &mut locals)? {
            Flow::Return(v) => Ok(v),
            _ => Ok(0),
        }
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        locals: &mut HashMap<String, u32>,
    ) -> Result<Flow, String> {
        for stmt in stmts {
            match stmt {
                Stmt::Halt => return Ok(Flow::Halt),
                Stmt::Break => return Ok(Flow::Break),
                Stmt::Return(expr) => {
                    let v = match expr {
                        Some(e) => self.eval_expr(e, locals)?,
                        None => 0,
                    };
                    return Ok(Flow::Return(v));
                }
                Stmt::SlotDecl { name, width, init } => {
                    let raw = self.eval_expr(init, locals)?;
                    let masked = match width {
                        Width::Byte => (raw as u8 as i8 as i32) as u32,
                        Width::Word => (raw as u16 as i16 as i32) as u32,
                        Width::Long => raw,
                    };
                    locals.insert(name.clone(), masked);
                }
                Stmt::Assign { name, val } => {
                    let v = self.eval_expr(val, locals)?;
                    if !locals.contains_key(name) {
                        return Err(format!("Assignment to undeclared slot '{}'", name));
                    }
                    locals.insert(name.clone(), v);
                }
                Stmt::BusWrite { addr, width, val } => {
                    let a = self.eval_expr(addr, locals)?;
                    let v = self.eval_expr(val, locals)?;
                    self.write_bus(a, *width, v);
                }
                Stmt::Call { target, args } => {
                    let mut eval_args = Vec::with_capacity(args.len());
                    for a in args {
                        eval_args.push(self.eval_expr(a, locals)?);
                    }
                    let callee = self
                        .routines
                        .get(target)
                        .cloned()
                        .ok_or_else(|| format!("Undefined routine '/{}'", target))?;
                    self.exec_routine(&callee, &eval_args)?;
                }
                Stmt::IndirectCall(target_expr) => {
                    let addr = self.eval_expr(target_expr, locals)?;
                    return Err(format!(
                        "Indirect call to 0x{:06X} is only supported on M68k hardware/emulator",
                        addr
                    ));
                }
                Stmt::Trap(vec) => {
                    return Err(format!("Raw TRAP #{} is only supported on M68k targets", vec));
                }
                Stmt::Syscall { id, args } => {
                    self.exec_syscall(id, args, locals)?;
                }
                Stmt::Cond { cond, body } => {
                    if self.eval_expr(cond, locals)? != 0 {
                        match self.exec_block(body, locals)? {
                            Flow::Next => {}
                            other => return Ok(other),
                        }
                    }
                }
                Stmt::Loop { cond, body } => {
                    while self.eval_expr(cond, locals)? != 0 {
                        match self.exec_block(body, locals)? {
                            Flow::Next => {}
                            Flow::Break => break,
                            other => return Ok(other),
                        }
                    }
                }
            }
        }
        Ok(Flow::Next)
    }

    fn exec_syscall(
        &mut self,
        id_expr: &Expr,
        arg_exprs: &[Expr],
        locals: &mut HashMap<String, u32>,
    ) -> Result<u32, String> {
        let id = self.eval_expr(id_expr, locals)?;
        let mut a = [0u32; 3];
        for (i, expr) in arg_exprs.iter().take(3).enumerate() {
            a[i] = self.eval_expr(expr, locals)?;
        }

        match id {
            // 0: putc(ch)
            0 => {
                print!("{}", (a[0] as u8) as char);
                let _ = io::stdout().flush();
                Ok(0)
            }
            // 1: puts(str_addr)
            1 => {
                let mut ptr = a[0];
                loop {
                    let ch = self.read_bus(ptr, Width::Byte) as u8;
                    if ch == 0 {
                        break;
                    }
                    print!("{}", ch as char);
                    ptr = ptr.wrapping_add(1);
                }
                let _ = io::stdout().flush();
                Ok(0)
            }
            // 2: getc()
            2 => {
                let mut buf = [0u8; 1];
                io::stdin().read_exact(&mut buf).map_err(|e| e.to_string())?;
                Ok(buf[0] as u32)
            }
            // 3: vga_clear() -> ANSI clear screen in standalone CLI
            3 => {
                print!("\x1B[2J\x1B[H");
                let _ = io::stdout().flush();
                Ok(0)
            }
            // 4: vga_pixel(x, y, col) -> writes into virtual 0xF00000 VRAM buffer
            4 => {
                if a[0] < 320 && a[1] < 200 {
                    self.write_bus(0xF00000 + a[1] * 320 + a[0], Width::Byte, a[2]);
                }
                Ok(0)
            }
            // 5: ticks() -> 60 Hz monotonic tick counter
            5 => {
                let ms = self.boot_time.elapsed().as_millis() as u64;
                Ok(((ms * 60) / 1000) as u32)
            }
            other => Err(format!("Unknown standalone syscall ID {}", other)),
        }
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        locals: &mut HashMap<String, u32>,
    ) -> Result<u32, String> {
        match expr {
            Expr::Int(v) => Ok(*v),
            Expr::Char(c) => Ok(*c as u32),
            Expr::Str(bytes) => Ok(self.alloc_string(bytes)),
            Expr::Ident(name) => {
                if let Some(&v) = self.consts.get(name) {
                    Ok(v)
                } else if let Some(&v) = locals.get(name) {
                    Ok(v)
                } else {
                    Err(format!("Undefined identifier '{}'", name))
                }
            }
            Expr::Deref { addr, width } => {
                let a = self.eval_expr(addr, locals)?;
                Ok(self.read_bus(a, *width))
            }
            Expr::Syscall { id, args } => self.exec_syscall(id, args, locals),
            Expr::Call { target, args } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for a in args {
                    eval_args.push(self.eval_expr(a, locals)?);
                }
                let callee = self
                    .routines
                    .get(target)
                    .cloned()
                    .ok_or_else(|| format!("Undefined routine '/{}'", target))?;
                self.exec_routine(&callee, &eval_args)
            }
            Expr::Binary { op, lhs, rhs } => {
                if matches!(op, BinOp::LogAnd) {
                    let l = self.eval_expr(lhs, locals)?;
                    if l == 0 {
                        return Ok(0);
                    }
                    return Ok((self.eval_expr(rhs, locals)? != 0) as u32);
                }
                if matches!(op, BinOp::LogOr) {
                    let l = self.eval_expr(lhs, locals)?;
                    if l != 0 {
                        return Ok(1);
                    }
                    return Ok((self.eval_expr(rhs, locals)? != 0) as u32);
                }

                let l = self.eval_expr(lhs, locals)?;
                let r = self.eval_expr(rhs, locals)?;
                Ok(match op {
                    BinOp::Add => l.wrapping_add(r),
                    BinOp::Sub => l.wrapping_sub(r),
                    BinOp::Mul => l.wrapping_mul(r),
                    BinOp::BitAnd => l & r,
                    BinOp::BitOr => l | r,
                    BinOp::BitXor => l ^ r,
                    BinOp::Shl => l.wrapping_shl(r),
                    BinOp::Shr => l.wrapping_shr(r),
                    BinOp::Eq => (l == r) as u32,
                    BinOp::NotEq => (l != r) as u32,
                    BinOp::Lt => ((l as i32) < (r as i32)) as u32,
                    BinOp::Gt => ((l as i32) > (r as i32)) as u32,
                    BinOp::LtEq => ((l as i32) <= (r as i32)) as u32,
                    BinOp::GtEq => ((l as i32) >= (r as i32)) as u32,
                    BinOp::LogAnd | BinOp::LogOr => unreachable!(),
                })
            }
        }
    }
}