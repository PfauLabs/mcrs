use alloc::vec::Vec;

use crate::accesses::Accesses;
use crate::diagnostic::Span;
use crate::layout::{Bank, VariableSlot};
use crate::math::{BinaryFn, TernaryFn, UnaryFn};
use crate::value::{Rate, Value, ValueType};

pub type Reg = u16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Instr {
    LoadK {
        dst: Reg,
        value: f32,
    },
    LoadKBits {
        dst: Reg,
        value: u64,
    },
    This {
        dst: Reg,
    },
    Query {
        dst: Reg,
        slot: u16,
    },
    QueryBits {
        dst: Reg,
        slot: u16,
    },
    QueryMissing {
        dst: Reg,
        slot: u16,
    },
    LoadVar {
        dst: Reg,
        slot: u16,
    },
    LoadVarBits {
        dst: Reg,
        slot: u16,
    },
    VarMissing {
        dst: Reg,
        slot: u16,
    },
    VarMissingBits {
        dst: Reg,
        slot: u16,
    },
    StoreVar {
        slot: u16,
        src: Reg,
        missing: Reg,
    },
    StoreVarBits {
        slot: u16,
        src: Reg,
        missing: Reg,
    },
    MissTake {
        dst: Reg,
    },
    MissOr {
        src: Reg,
    },
    Unary {
        function: UnaryFn,
        dst: Reg,
        a: Reg,
    },
    Binary {
        function: BinaryFn,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    BinaryRk {
        function: BinaryFn,
        dst: Reg,
        a: Reg,
        k: f32,
    },
    BinaryKr {
        function: BinaryFn,
        dst: Reg,
        k: f32,
        b: Reg,
    },
    Ternary {
        function: TernaryFn,
        dst: Reg,
        a: Reg,
        b: Reg,
        c: Reg,
    },
    CompareBits {
        negate: bool,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    Select {
        dst: Reg,
        condition: Reg,
        a: Reg,
        b: Reg,
    },
    SelectBits {
        dst: Reg,
        condition: Reg,
        a: Reg,
        b: Reg,
    },
    Table {
        dst: Reg,
        table: u16,
        index: Reg,
    },
    TableBits {
        dst: Reg,
        table: u16,
        index: Reg,
    },
    Move {
        dst: Reg,
        src: Reg,
    },
    MoveBits {
        dst: Reg,
        src: Reg,
    },
    IfNot {
        condition: Reg,
        otherwise: u32,
    },
    Else {
        condition: Reg,
        end: u32,
    },
    EndIf,
    Return {
        src: Reg,
    },
    ReturnBits {
        src: Reg,
    },
}

impl Instr {
    pub(crate) const fn load_var(dst: Reg, slot: VariableSlot) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::LoadVar { dst, slot },
            Bank::Bits => Self::LoadVarBits { dst, slot },
        }
    }

    pub(crate) const fn var_missing(dst: Reg, slot: VariableSlot) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::VarMissing { dst, slot },
            Bank::Bits => Self::VarMissingBits { dst, slot },
        }
    }

    pub(crate) const fn store_var(slot: VariableSlot, src: Reg, missing: Reg) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::StoreVar { slot, src, missing },
            Bank::Bits => Self::StoreVarBits { slot, src, missing },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub(crate) code: Vec<Instr>,
    pub(crate) spans: Vec<Span>,
    pub(crate) number_registers: usize,
    pub(crate) bits_registers: usize,
    pub(crate) tables: Vec<Vec<u64>>,
    pub(crate) output: ValueType,
    pub(crate) rate: Rate,
    pub(crate) accesses: Accesses,
}

impl Program {
    #[must_use]
    pub const fn output(&self) -> ValueType {
        self.output
    }

    #[must_use]
    pub const fn rate(&self) -> Rate {
        self.rate
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.code.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.code.is_empty()
    }

    #[must_use]
    pub fn accesses(&self) -> &Accesses {
        &self.accesses
    }

    #[inline]
    #[must_use]
    pub fn code(&self) -> &[Instr] {
        &self.code
    }

    #[inline]
    #[must_use]
    pub fn tables(&self) -> &[Vec<u64>] {
        &self.tables
    }

    #[inline]
    #[must_use]
    pub const fn number_registers(&self) -> usize {
        self.number_registers
    }

    #[inline]
    #[must_use]
    pub const fn bits_registers(&self) -> usize {
        self.bits_registers
    }

    #[inline]
    #[must_use]
    pub fn span(&self, instruction: usize) -> Span {
        self.spans.get(instruction).copied().unwrap_or_default()
    }
}

static NO_ACCESSES: Accesses = Accesses {
    variables_read: Vec::new(),
    variables_written: Vec::new(),
    queries_read: Vec::new(),
};

#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Constant(Value),
    Program(Program),
}

impl Expression {
    #[must_use]
    pub const fn as_constant(&self) -> Option<Value> {
        match self {
            Self::Constant(value) => Some(*value),
            Self::Program(_) => None,
        }
    }

    #[must_use]
    pub const fn rate(&self) -> Rate {
        match self {
            Self::Constant(_) => Rate::Constant,
            Self::Program(program) => program.rate(),
        }
    }

    #[must_use]
    pub const fn output(&self) -> ValueType {
        match self {
            Self::Constant(value) => value.value_type(),
            Self::Program(program) => program.output(),
        }
    }

    #[must_use]
    pub fn accesses(&self) -> &Accesses {
        match self {
            Self::Constant(_) => &NO_ACCESSES,
            Self::Program(program) => program.accesses(),
        }
    }
}
