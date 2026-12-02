#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    Byte,
    Word,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    LogAnd,
    LogOr,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int(u32),
    Char(u8),
    Str(Vec<u8>),
    Ident(String),
    Deref {
        addr: Box<Expr>,
        width: Width,
    },
    Call {
        target: String,
        args: Vec<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    SlotDecl {
        name: String,
        width: Width,
        init: Expr,
    },
    Assign {
        name: String,
        val: Expr,
    },
    BusWrite {
        addr: Expr,
        width: Width,
        val: Expr,
    },
    Loop {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Cond {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Call {
        target: String,
        args: Vec<Expr>,
    },
    /// Return from routine (`<- expr` or bare `<-`)
    Return(Option<Expr>),
    /// Break out of innermost `@` loop (`brk`)
    Break,
    /// Indirect JSR to raw address (`call 0x012000`)
    IndirectCall(Expr),
    Halt,
    Trap(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub width: Width,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routine {
    pub name: String,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstDef {
    pub name: String,
    pub val: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub consts: Vec<ConstDef>,
    pub routines: Vec<Routine>,
}