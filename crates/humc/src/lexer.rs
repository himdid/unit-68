#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Routine & Block Delimiters
    Slash,      // /
    Backslash,  // \
    At,         // @ (loop)
    Question,   // ? (conditional)
    Semicolon,  // ; (terminates @ or ?)

    // Width Suffixes (.b, .w, .l)
    DotB,
    DotW,
    DotL,

    // Hardware & Control Verbs
    Halt,       // halt
    Trap,       // trap <0..15>
    Syscall,    // syscall <id> [a1] [a2] [a3]
    Brk,        // brk (break out of @ loop)
    Call,       // call <addr> (indirect JSR to raw address)

    // Identifiers & Literals
    Ident(String),
    IntLit(u32),
    CharLit(u8),
    StrLit(Vec<u8>),

    // Grouping
    LParen,
    RParen,

    // Operators
    LeftArrow,  // <- (assignment, bus write, or bare `<- expr` return)
    Eq,         // =  (top-level constant)
    Plus,       // +
    Minus,      // -
    Star,       // *
    Amp,        // &
    AmpAmp,     // &&
    Pipe,       // |
    PipePipe,   // ||
    Caret,      // ^
    Shl,        // <<
    Shr,        // >>
    EqEq,       // ==
    NotEq,      // !=
    Lt,         // <
    Gt,         // >
    LtEq,       // <=
    GtEq,       // >=

    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
}

pub struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { src: source.as_bytes(), pos: 0, line: 1 }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.src.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let ch = self.peek()?;
        self.pos += 1;
        if ch == b'\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_ascii_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'-') && self.peek_next() == Some(b'-') {
                while let Some(ch) = self.advance() {
                    if ch == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn parse_escape(&mut self, line: usize) -> Result<u8, String> {
        match self.advance() {
            Some(b'n') => Ok(b'\n'),
            Some(b'r') => Ok(b'\r'),
            Some(b't') => Ok(b'\t'),
            Some(b'0') => Ok(0),
            Some(b'\\') => Ok(b'\\'),
            Some(b'\'') => Ok(b'\''),
            Some(b'"') => Ok(b'"'),
            other => Err(format!("Line {}: invalid escape {:?}", line, other)),
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();

        loop {
            self.skip_whitespace_and_comments();
            let line = self.line;

            let Some(ch) = self.advance() else {
                tokens.push(Token { kind: TokenKind::Eof, line });
                break;
            };

            let kind = match ch {
                b'/' => TokenKind::Slash,
                b'\\' => TokenKind::Backslash,
                b'@' => TokenKind::At,
                b'?' => TokenKind::Question,
                b';' => TokenKind::Semicolon,
                b'(' => TokenKind::LParen,
                b')' => TokenKind::RParen,
                b'+' => TokenKind::Plus,
                b'-' => TokenKind::Minus,
                b'*' => TokenKind::Star,
                b'^' => TokenKind::Caret,

                b'&' => {
                    if self.peek() == Some(b'&') {
                        self.advance();
                        TokenKind::AmpAmp
                    } else {
                        TokenKind::Amp
                    }
                }
                b'|' => {
                    if self.peek() == Some(b'|') {
                        self.advance();
                        TokenKind::PipePipe
                    } else {
                        TokenKind::Pipe
                    }
                }

                b'.' => match self.advance() {
                    Some(b'b') => TokenKind::DotB,
                    Some(b'w') => TokenKind::DotW,
                    Some(b'l') => TokenKind::DotL,
                    other => return Err(format!("Line {}: expected .b/.w/.l, got {:?}", line, other)),
                },

                b'<' => {
                    if self.peek() == Some(b'-') {
                        self.advance();
                        TokenKind::LeftArrow
                    } else if self.peek() == Some(b'=') {
                        self.advance();
                        TokenKind::LtEq
                    } else if self.peek() == Some(b'<') {
                        self.advance();
                        TokenKind::Shl
                    } else {
                        TokenKind::Lt
                    }
                }

                b'=' => {
                    if self.peek() == Some(b'=') {
                        self.advance();
                        TokenKind::EqEq
                    } else {
                        TokenKind::Eq
                    }
                }

                b'!' => {
                    if self.peek() == Some(b'=') {
                        self.advance();
                        TokenKind::NotEq
                    } else {
                        return Err(format!("Line {}: unexpected '!'", line));
                    }
                }

                b'>' => {
                    if self.peek() == Some(b'=') {
                        self.advance();
                        TokenKind::GtEq
                    } else if self.peek() == Some(b'>') {
                        self.advance();
                        TokenKind::Shr
                    } else {
                        TokenKind::Gt
                    }
                }

                b'\'' => {
                    let byte = match self.advance() {
                        Some(b'\\') => self.parse_escape(line)?,
                        Some(b) => b,
                        None => return Err(format!("Line {}: unterminated char literal", line)),
                    };
                    if self.advance() != Some(b'\'') {
                        return Err(format!("Line {}: expected closing quote", line));
                    }
                    TokenKind::CharLit(byte)
                }

                b'"' => {
                    let mut bytes = Vec::new();
                    loop {
                        match self.advance() {
                            Some(b'"') => break,
                            Some(b'\\') => bytes.push(self.parse_escape(line)?),
                            Some(b) => bytes.push(b),
                            None => return Err(format!("Line {}: unterminated string literal", line)),
                        }
                    }
                    TokenKind::StrLit(bytes)
                }

                b'$' => {
                    let start = self.pos;
                    while let Some(c) = self.peek() {
                        if c.is_ascii_hexdigit() || c == b'_' {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    let hex_str: String = std::str::from_utf8(&self.src[start..self.pos])
                        .unwrap()
                        .chars()
                        .filter(|&c| c != '_')
                        .collect();
                    let val = u32::from_str_radix(&hex_str, 16)
                        .map_err(|_| format!("Line {}: invalid $hex literal", line))?;
                    TokenKind::IntLit(val)
                }

                b'0'..=b'9' => {
                    if ch == b'0' && matches!(self.peek(), Some(b'x' | b'X')) {
                        self.advance();
                        let start = self.pos;
                        while let Some(c) = self.peek() {
                            if c.is_ascii_hexdigit() || c == b'_' {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                        let hex_str: String = std::str::from_utf8(&self.src[start..self.pos])
                            .unwrap()
                            .chars()
                            .filter(|&c| c != '_')
                            .collect();
                        let val = u32::from_str_radix(&hex_str, 16)
                            .map_err(|_| format!("Line {}: invalid 0x literal", line))?;
                        TokenKind::IntLit(val)
                    } else {
                        let start = self.pos - 1;
                        while let Some(c) = self.peek() {
                            if c.is_ascii_digit() || c == b'_' {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                        let dec_str: String = std::str::from_utf8(&self.src[start..self.pos])
                            .unwrap()
                            .chars()
                            .filter(|&c| c != '_')
                            .collect();
                        let val = dec_str
                            .parse::<u32>()
                            .map_err(|_| format!("Line {}: invalid integer", line))?;
                        TokenKind::IntLit(val)
                    }
                }

                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    let start = self.pos - 1;
                    while let Some(c) = self.peek() {
                        if c.is_ascii_alphanumeric() || c == b'_' {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    let word = std::str::from_utf8(&self.src[start..self.pos]).unwrap();
                    match word {
                        "halt"    => TokenKind::Halt,
                        "trap"    => TokenKind::Trap,
                        "syscall" => TokenKind::Syscall,
                        "brk"     => TokenKind::Brk,
                        "call"    => TokenKind::Call,
                        _ => TokenKind::Ident(word.to_string()),
                    }
                }

                _ => return Err(format!("Line {}: unexpected byte 0x{:02X}", line, ch)),
            };

            tokens.push(Token { kind, line });
        }

        Ok(tokens)
    }
}