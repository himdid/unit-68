pub mod ast;
pub mod codegen_m68k;
pub mod lexer;
pub mod parser;

use codegen_m68k::M68kEmitter;
use lexer::Lexer;
use parser::Parser;

/// Compiles HUM source code into a 64 KB bootable UNIT-68 Motorola 68000 ROM image
pub fn compile_to_m68k_rom(source: &str) -> Result<Vec<u8>, String> {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize()?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program()?;
    let emitter = M68kEmitter::new();
    emitter.compile(&program)
}