pub mod ast;
pub mod codegen_m68k;
pub mod lexer;
pub mod parser;

use lexer::Lexer;
use parser::Parser;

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