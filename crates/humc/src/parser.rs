use std::collections::HashSet;
use crate::ast::{BinOp, ConstDef, Expr, Param, Program, Routine, Stmt, Width};
use crate::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    routine_names: HashSet<String>,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        let mut routine_names = HashSet::new();
        for i in 0..tokens.len().saturating_sub(1) {
            if tokens[i].kind == TokenKind::Slash {
                if let TokenKind::Ident(ref name) = tokens[i + 1].kind {
                    routine_names.insert(name.clone());
                }
            }
        }
        Self { tokens, pos: 0, routine_names }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn parse_width(&mut self) -> Option<Width> {
        match self.peek().kind {
            TokenKind::DotB => { self.advance(); Some(Width::Byte) }
            TokenKind::DotW => { self.advance(); Some(Width::Word) }
            TokenKind::DotL => { self.advance(); Some(Width::Long) }
            _ => None,
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, String> {
        let mut consts = Vec::new();
        let mut routines = Vec::new();

        while self.peek().kind != TokenKind::Eof {
            match &self.peek().kind {
                TokenKind::Ident(_) => {
                    let name_tok = self.advance();
                    let name = match name_tok.kind {
                        TokenKind::Ident(s) => s,
                        _ => unreachable!(),
                    };
                    if self.peek().kind != TokenKind::Eq {
                        return Err(format!("Line {}: expected '=' after constant '{}'", name_tok.line, name));
                    }
                    self.advance();
                    let val_tok = self.advance();
                    let val = match val_tok.kind {
                        TokenKind::IntLit(v) => v,
                        TokenKind::CharLit(c) => c as u32,
                        _ => return Err(format!("Line {}: expected integer for '{}'", val_tok.line, name)),
                    };
                    consts.push(ConstDef { name, val });
                }
                TokenKind::Slash => {
                    routines.push(self.parse_routine()?);
                }
                other => {
                    return Err(format!("Line {}: unexpected top-level token {:?}", self.peek().line, other));
                }
            }
        }

        Ok(Program { consts, routines })
    }

    fn parse_routine(&mut self) -> Result<Routine, String> {
        let slash = self.advance();
        let header_line = slash.line;

        let name_tok = self.advance();
        let name = match name_tok.kind {
            TokenKind::Ident(s) => s,
            _ => return Err(format!("Line {}: expected routine name after '/'", header_line)),
        };

        let mut params = Vec::new();
        while self.peek().line == header_line && self.peek().kind != TokenKind::Eof {
            let p_tok = self.advance();
            let p_name = match p_tok.kind {
                TokenKind::Ident(s) => s,
                _ => return Err(format!("Line {}: expected parameter name in '/{}'", header_line, name)),
            };
            let width = self.parse_width().ok_or_else(|| {
                format!("Line {}: parameter '{}' requires width (.b, .w, .l)", p_tok.line, p_name)
            })?;
            params.push(Param { name: p_name, width });
        }

        let mut body = Vec::new();
        while self.peek().kind != TokenKind::Backslash {
            if self.peek().kind == TokenKind::Eof {
                return Err(format!("Line {}: unclosed routine '/{}'", header_line, name));
            }
            body.push(self.parse_stmt()?);
        }
        self.advance();

        Ok(Routine { name, params, body })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let line = self.peek().line;

        match &self.peek().kind {
            TokenKind::Halt => {
                self.advance();
                Ok(Stmt::Halt)
            }

            TokenKind::Brk => {
                self.advance();
                Ok(Stmt::Break)
            }

            TokenKind::Trap => {
                self.advance();
                let num_tok = self.advance();
                match num_tok.kind {
                    TokenKind::IntLit(n) if n <= 15 => Ok(Stmt::Trap(n as u8)),
                    _ => Err(format!("Line {}: 'trap' expects vector 0..=15", line)),
                }
            }

            TokenKind::Syscall => {
                self.advance();
                let id = self.parse_primary()?;
                let mut args = Vec::new();
                while self.peek().line == line
                    && !matches!(
                        self.peek().kind,
                        TokenKind::Semicolon | TokenKind::Backslash | TokenKind::Eof
                    )
                {
                    args.push(self.parse_primary()?);
                }
                Ok(Stmt::Syscall { id, args })
            }

            TokenKind::Call => {
                self.advance();
                let target = self.parse_expr()?;
                Ok(Stmt::IndirectCall(target))
            }

            TokenKind::LeftArrow => {
                self.advance();
                if self.peek().line == line
                    && !matches!(
                        self.peek().kind,
                        TokenKind::Semicolon | TokenKind::Backslash | TokenKind::Eof
                    )
                {
                    let val = self.parse_expr()?;
                    Ok(Stmt::Return(Some(val)))
                } else {
                    Ok(Stmt::Return(None))
                }
            }

            TokenKind::At => {
                self.advance();
                let cond = self.parse_expr()?;
                let mut body = Vec::new();
                while self.peek().kind != TokenKind::Semicolon {
                    if matches!(self.peek().kind, TokenKind::Backslash | TokenKind::Eof) {
                        return Err(format!("Line {}: unclosed '@' loop (missing ';')", line));
                    }
                    body.push(self.parse_stmt()?);
                }
                self.advance();
                Ok(Stmt::Loop { cond, body })
            }

            TokenKind::Question => {
                self.advance();
                let cond = self.parse_expr()?;
                let mut body = Vec::new();
                while self.peek().kind != TokenKind::Semicolon {
                    if matches!(self.peek().kind, TokenKind::Backslash | TokenKind::Eof) {
                        return Err(format!("Line {}: unclosed '?' branch (missing ';')", line));
                    }
                    body.push(self.parse_stmt()?);
                }
                self.advance();
                Ok(Stmt::Cond { cond, body })
            }

            TokenKind::LParen => {
                let lhs = self.parse_primary()?;
                match lhs {
                    Expr::Deref { addr, width } => {
                        if self.peek().line != line || self.peek().kind != TokenKind::LeftArrow {
                            return Err(format!("Line {}: expected '<-' after bus target", line));
                        }
                        self.advance();
                        let val = self.parse_expr()?;
                        Ok(Stmt::BusWrite { addr: *addr, width, val })
                    }
                    _ => Err(format!("Line {}: invalid assignment target", line)),
                }
            }

            TokenKind::Ident(_) => {
                let ident_tok = self.advance();
                let name = match ident_tok.kind {
                    TokenKind::Ident(s) => s,
                    _ => unreachable!(),
                };

                if let Some(width) = self.parse_width() {
                    if self.peek().line != line || self.peek().kind != TokenKind::LeftArrow {
                        return Err(format!("Line {}: expected '<-' after '{}.*'", line, name));
                    }
                    self.advance();
                    let rhs = self.parse_expr()?;

                    if name.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit()) {
                        Ok(Stmt::BusWrite { addr: Expr::Ident(name), width, val: rhs })
                    } else {
                        Ok(Stmt::SlotDecl { name, width, init: rhs })
                    }
                } else if self.peek().line == line && self.peek().kind == TokenKind::LeftArrow {
                    self.advance();
                    let val = self.parse_expr()?;
                    Ok(Stmt::Assign { name, val })
                } else {
                    let mut args = Vec::new();
                    while self.peek().line == line
                        && !matches!(
                            self.peek().kind,
                            TokenKind::Semicolon | TokenKind::Backslash | TokenKind::Eof
                        )
                    {
                        args.push(self.parse_expr()?);
                    }
                    Ok(Stmt::Call { target: name, args })
                }
            }

            other => Err(format!("Line {}: unexpected statement token {:?}", line, other)),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_log_or()
    }

    fn parse_log_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_log_and()?;
        while self.peek().kind == TokenKind::PipePipe {
            self.advance();
            let rhs = self.parse_log_and()?;
            lhs = Expr::Binary { op: BinOp::LogOr, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_log_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        while self.peek().kind == TokenKind::AmpAmp {
            self.advance();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary { op: BinOp::LogAnd, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::NotEq => BinOp::NotEq,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::LtEq => BinOp::LtEq,
                TokenKind::GtEq => BinOp::GtEq,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                TokenKind::Pipe => BinOp::BitOr,
                TokenKind::Caret => BinOp::BitXor,
                TokenKind::Shl => BinOp::Shl,
                TokenKind::Shr => BinOp::Shr,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_primary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Amp => BinOp::BitAnd,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_primary()?;
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.advance();
        let mut expr = match tok.kind {
            TokenKind::IntLit(v) => Expr::Int(v),
            TokenKind::CharLit(c) => Expr::Char(c),
            TokenKind::StrLit(bytes) => Expr::Str(bytes),
            TokenKind::Syscall => {
                let id = self.parse_primary()?;
                let mut args = Vec::new();
                while self.peek().line == tok.line
                    && matches!(
                        self.peek().kind,
                        TokenKind::IntLit(_)
                            | TokenKind::CharLit(_)
                            | TokenKind::StrLit(_)
                            | TokenKind::Ident(_)
                            | TokenKind::LParen
                    )
                {
                    args.push(self.parse_primary()?);
                }
                Expr::Syscall { id: Box::new(id), args }
            }
            TokenKind::Ident(s) => {
                if self.routine_names.contains(&s) {
                    let mut args = Vec::new();
                    while self.peek().line == tok.line
                        && matches!(
                            self.peek().kind,
                            TokenKind::IntLit(_)
                                | TokenKind::CharLit(_)
                                | TokenKind::StrLit(_)
                                | TokenKind::Ident(_)
                                | TokenKind::LParen
                        )
                    {
                        args.push(self.parse_primary()?);
                    }
                    Expr::Call { target: s, args }
                } else {
                    Expr::Ident(s)
                }
            }
            TokenKind::LParen => {
                let inner = self.parse_expr()?;
                if self.peek().kind != TokenKind::RParen {
                    return Err(format!("Line {}: expected ')'", tok.line));
                }
                self.advance();
                inner
            }
            other => return Err(format!("Line {}: expected expression, got {:?}", tok.line, other)),
        };

        while let Some(width) = self.parse_width() {
            expr = Expr::Deref { addr: Box::new(expr), width };
        }

        Ok(expr)
    }
}