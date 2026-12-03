pub mod ast;
pub mod codegen_m68k;
pub mod lexer;
pub mod parser;
pub mod vm;

use lexer::Lexer;
use parser::Parser;
use vm::HumVm;

pub fn compile_to_m68k_rom(source: &str) -> Result<Vec<u8>, String> {
    let tokens = Lexer::new(source).tokenize()?;
    let program = Parser::new(tokens).parse_program()?;
    codegen_m68k::compile_to_m68k_rom(&program)
}

pub fn compile_to_sram_bin(source: &str, base_addr: u32) -> Result<Vec<u8>, String> {
    let tokens = Lexer::new(source).tokenize()?;
    let program = Parser::new(tokens).parse_program()?;
    codegen_m68k::compile_to_sram_bin(&program, base_addr)
}

pub fn run_standalone(source: &str) -> Result<u32, String> {
    let tokens = Lexer::new(source).tokenize()?;
    let program = Parser::new(tokens).parse_program()?;
    let mut machine = HumVm::new(&program);
    machine.run()
}