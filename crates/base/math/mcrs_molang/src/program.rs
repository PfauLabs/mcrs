use alloc::vec;
use alloc::vec::Vec;

use crate::diagnostic::Span;
use crate::ir::{Function, Op, Region, ValueId};
use crate::layout::{Bank, VariableSlot};
use crate::math::{BinaryFn, TernaryFn, UnaryFn};
use crate::query::QuerySlot;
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
    const fn load_var(dst: Reg, slot: VariableSlot) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::LoadVar { dst, slot },
            Bank::Bits => Self::LoadVarBits { dst, slot },
        }
    }

    const fn var_missing(dst: Reg, slot: VariableSlot) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::VarMissing { dst, slot },
            Bank::Bits => Self::VarMissingBits { dst, slot },
        }
    }

    const fn store_var(slot: VariableSlot, src: Reg, missing: Reg) -> Self {
        let VariableSlot { index: slot, bank } = slot;
        match bank {
            Bank::Number => Self::StoreVar { slot, src, missing },
            Bank::Bits => Self::StoreVarBits { slot, src, missing },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    code: Vec<Instr>,
    spans: Vec<Span>,
    number_registers: usize,
    bits_registers: usize,
    tables: Vec<Vec<u64>>,
    output: ValueType,
    rate: Rate,
    accesses: Accesses,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Accesses {
    pub variables_read: Vec<VariableSlot>,
    pub variables_written: Vec<VariableSlot>,
    pub queries_read: Vec<QuerySlot>,
}

impl Accesses {
    #[must_use]
    pub fn reads_own_write(&self) -> bool {
        self.variables_written
            .iter()
            .any(|slot| self.variables_read.binary_search(slot).is_ok())
    }

    pub fn merge(&mut self, other: &Accesses) {
        self.variables_read.extend_from_slice(&other.variables_read);
        self.variables_written
            .extend_from_slice(&other.variables_written);
        self.queries_read.extend_from_slice(&other.queries_read);
        self.normalize();
    }

    fn normalize(&mut self) {
        for list in [&mut self.variables_read, &mut self.variables_written] {
            list.sort_unstable();
            list.dedup();
        }
        self.queries_read.sort_unstable();
        self.queries_read.dedup();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Registers,
    RightConstant,
    LeftConstant,
}

fn binary_form(function: &Function, a: ValueId, b: ValueId) -> Form {
    if function.constant(b).is_some() {
        Form::RightConstant
    } else if function.constant(a).is_some() {
        Form::LeftConstant
    } else {
        Form::Registers
    }
}

fn register_uses(function: &Function, op: &Op) -> Vec<ValueId> {
    match *op {
        Op::Binary(_, a, b) => match binary_form(function, a, b) {
            Form::Registers => vec![a, b],
            Form::RightConstant => vec![a],
            Form::LeftConstant => vec![b],
        },
        Op::If { condition, .. } => vec![condition],
        _ => op.operands().as_slice().to_vec(),
    }
}

struct Uses {
    last: Vec<Option<u32>>,
    position: u32,
}

impl Uses {
    fn record(&mut self, id: ValueId) {
        if let Some(slot) = self.last.get_mut(id.index()) {
            *slot = Some(self.position);
        }
    }

    fn walk(&mut self, function: &Function, region: &Region) {
        for id in &region.insts {
            let Some(op) = function.op(*id) else {
                continue;
            };
            if let Op::If {
                condition,
                then,
                otherwise,
                results,
            } = op
            {
                self.position += 1;
                self.record(*condition);
                self.arm(function, then, results);
                self.position += 1;
                self.record(*condition);
                self.arm(function, otherwise, results);
                self.position += 1;
                continue;
            }
            self.position += 1;
            for operand in register_uses(function, op) {
                self.record(operand);
            }
        }
    }

    fn arm(&mut self, function: &Function, region: &Region, results: &[ValueId]) {
        self.walk(function, region);
        self.position += 1;
        for (index, _) in results.iter().enumerate() {
            if let Some(value) = region.yields.get(index) {
                self.record(*value);
            }
        }
    }
}

struct Emitter<'a> {
    function: &'a Function,
    last: Vec<Option<u32>>,
    position: u32,
    registers: Vec<Option<Reg>>,
    free: [Vec<Reg>; 2],
    counts: [usize; 2],
    code: Vec<Instr>,
    spans: Vec<Span>,
}

const fn bank_index(bank: Bank) -> usize {
    match bank {
        Bank::Number => 0,
        Bank::Bits => 1,
    }
}

impl Emitter<'_> {
    fn bank_of(&self, id: ValueId) -> Bank {
        self.function
            .value(id)
            .map_or(Bank::Number, |data| Bank::from(data.value_type))
    }

    fn allocate(&mut self, id: ValueId) -> Reg {
        let bank = bank_index(self.bank_of(id));
        let register = if let Some(register) = self.free.get_mut(bank).and_then(Vec::pop) {
            register
        } else {
            let count = self.counts.get(bank).copied().unwrap_or(0);
            if let Some(slot) = self.counts.get_mut(bank) {
                *slot += 1;
            }
            Reg::try_from(count).unwrap_or(Reg::MAX)
        };
        if let Some(slot) = self.registers.get_mut(id.index()) {
            *slot = Some(register);
        }
        register
    }

    fn register(&self, id: ValueId) -> Option<Reg> {
        self.registers.get(id.index()).copied().flatten()
    }

    fn has_uses(&self, id: ValueId) -> bool {
        self.last.get(id.index()).copied().flatten().is_some()
    }

    fn release(&mut self, id: ValueId) {
        if self.last.get(id.index()).copied().flatten() != Some(self.position) {
            return;
        }
        self.free_now(id);
    }

    fn free_now(&mut self, id: ValueId) {
        let bank = bank_index(self.bank_of(id));
        if let Some(register) = self.registers.get_mut(id.index()).and_then(Option::take)
            && let Some(free) = self.free.get_mut(bank)
        {
            free.push(register);
        }
    }

    fn push(&mut self, instr: Instr, span: Span) -> u32 {
        let index = u32::try_from(self.code.len()).unwrap_or(u32::MAX);
        self.code.push(instr);
        self.spans.push(span);
        index
    }

    fn reg(&self, id: ValueId) -> Reg {
        self.register(id).unwrap_or(0)
    }

    fn walk(&mut self, region: &Region) {
        let function = self.function;
        for id in &region.insts {
            let Some(data) = function.value(*id) else {
                continue;
            };
            if let Op::If {
                condition,
                then,
                otherwise,
                results,
            } = &data.op
            {
                self.position += 1;
                for result in results {
                    if self.has_uses(*result) {
                        self.allocate(*result);
                    }
                }
                let condition_register = self.reg(*condition);
                let if_index = self.push(
                    Instr::IfNot {
                        condition: condition_register,
                        otherwise: 0,
                    },
                    data.span,
                );
                self.arm(then, results, data.span);
                self.position += 1;
                let else_index = self.push(
                    Instr::Else {
                        condition: condition_register,
                        end: 0,
                    },
                    data.span,
                );
                self.release(*condition);
                if let Some(Instr::IfNot { otherwise, .. }) = self.code.get_mut(if_index as usize) {
                    *otherwise = else_index;
                }
                self.arm(otherwise, results, data.span);
                self.position += 1;
                let end_index = self.push(Instr::EndIf, data.span);
                if let Some(Instr::Else { end, .. }) = self.code.get_mut(else_index as usize) {
                    *end = end_index;
                }
                continue;
            }
            self.position += 1;
            let is_const = matches!(data.op, Op::Const(_) | Op::ConstBits(_));
            if is_const && !self.has_uses(*id) {
                continue;
            }
            let dst = match data.op {
                Op::StoreVar { .. } | Op::MissOr(_) | Op::Return(_) => 0,
                _ => self.allocate(*id),
            };
            let instr = self.instr(&data.op, dst, data.value_type);
            self.push(instr, data.span);
            for operand in register_uses(function, &data.op) {
                self.release(operand);
            }
            if !self.has_uses(*id) {
                self.free_now(*id);
            }
        }
    }

    fn arm(&mut self, region: &Region, results: &[ValueId], span: Span) {
        self.walk(region);
        self.position += 1;
        for (index, result) in results.iter().enumerate() {
            let Some(value) = region.yields.get(index) else {
                continue;
            };
            if let (Some(dst), Some(src)) = (self.register(*result), self.register(*value)) {
                let instr = match self.bank_of(*result) {
                    Bank::Number => Instr::Move { dst, src },
                    Bank::Bits => Instr::MoveBits { dst, src },
                };
                self.push(instr, span);
            }
        }
        for value in region.yields.iter().take(results.len()) {
            self.release(*value);
        }
    }

    fn instr(&self, op: &Op, dst: Reg, value_type: ValueType) -> Instr {
        let bits = value_type.is_bits();
        match *op {
            Op::Const(value) => Instr::LoadK { dst, value },
            Op::ConstBits(value) => Instr::LoadKBits { dst, value },
            Op::This => Instr::This { dst },
            Op::Query(slot) if bits => Instr::QueryBits { dst, slot: slot.0 },
            Op::Query(slot) => Instr::Query { dst, slot: slot.0 },
            Op::QueryMissing(slot) => Instr::QueryMissing { dst, slot: slot.0 },
            Op::LoadVar(slot) => Instr::load_var(dst, slot),
            Op::VarMissing(slot) => Instr::var_missing(dst, slot),
            Op::StoreVar {
                slot,
                value,
                missing,
            } => Instr::store_var(slot, self.reg(value), self.reg(missing)),
            Op::MissTake => Instr::MissTake { dst },
            Op::MissOr(flag) => Instr::MissOr {
                src: self.reg(flag),
            },
            Op::Unary(function, a) => Instr::Unary {
                function,
                dst,
                a: self.reg(a),
            },
            Op::Binary(function, a, b) => match binary_form(self.function, a, b) {
                Form::Registers => Instr::Binary {
                    function,
                    dst,
                    a: self.reg(a),
                    b: self.reg(b),
                },
                Form::RightConstant => Instr::BinaryRk {
                    function,
                    dst,
                    a: self.reg(a),
                    k: self.function.constant(b).unwrap_or(0.0),
                },
                Form::LeftConstant => Instr::BinaryKr {
                    function,
                    dst,
                    k: self.function.constant(a).unwrap_or(0.0),
                    b: self.reg(b),
                },
            },
            Op::Ternary(function, a, b, c) => Instr::Ternary {
                function,
                dst,
                a: self.reg(a),
                b: self.reg(b),
                c: self.reg(c),
            },
            Op::CompareBits { negate, a, b } => Instr::CompareBits {
                negate,
                dst,
                a: self.reg(a),
                b: self.reg(b),
            },
            Op::Select(condition, a, b) if bits => Instr::SelectBits {
                dst,
                condition: self.reg(condition),
                a: self.reg(a),
                b: self.reg(b),
            },
            Op::Select(condition, a, b) => Instr::Select {
                dst,
                condition: self.reg(condition),
                a: self.reg(a),
                b: self.reg(b),
            },
            Op::Table(table, index) if bits => Instr::TableBits {
                dst,
                table,
                index: self.reg(index),
            },
            Op::Table(table, index) => Instr::Table {
                dst,
                table,
                index: self.reg(index),
            },
            Op::Return(src) if bits => Instr::ReturnBits { src: self.reg(src) },
            Op::Return(src) => Instr::Return { src: self.reg(src) },
            Op::If { .. } | Op::Phi => Instr::EndIf,
        }
    }
}

fn reached_rate(function: &Function, region: &Region) -> Rate {
    let mut rate = Rate::Constant;
    for id in &region.insts {
        let Some(data) = function.value(*id) else {
            continue;
        };
        rate = rate.max(data.rate);
        if let Op::If {
            then, otherwise, ..
        } = &data.op
        {
            rate = rate
                .max(reached_rate(function, then))
                .max(reached_rate(function, otherwise));
        }
    }
    rate
}

pub(crate) fn emit(function: &Function) -> Program {
    let mut uses = Uses {
        last: vec![None; function.values.len()],
        position: 0,
    };
    uses.walk(function, &function.body);
    let mut emitter = Emitter {
        function,
        last: uses.last,
        position: 0,
        registers: vec![None; function.values.len()],
        free: [Vec::new(), Vec::new()],
        counts: [0, 0],
        code: Vec::new(),
        spans: Vec::new(),
    };
    emitter.walk(&function.body);
    let [number_registers, bits_registers] = emitter.counts;
    let accesses = accesses_of(&emitter.code);
    Program {
        accesses,
        code: emitter.code,
        spans: emitter.spans,
        number_registers: number_registers.max(1),
        bits_registers: bits_registers.max(1),
        tables: function.tables.clone(),
        output: function.output,
        rate: reached_rate(function, &function.body),
    }
}

fn accesses_of(code: &[Instr]) -> Accesses {
    let mut accesses = Accesses::default();
    for instr in code {
        match *instr {
            Instr::Query { slot, .. }
            | Instr::QueryBits { slot, .. }
            | Instr::QueryMissing { slot, .. } => accesses.queries_read.push(QuerySlot(slot)),
            Instr::LoadVar { slot, .. } | Instr::VarMissing { slot, .. } => {
                accesses.variables_read.push(variable(slot, Bank::Number));
            }
            Instr::LoadVarBits { slot, .. } | Instr::VarMissingBits { slot, .. } => {
                accesses.variables_read.push(variable(slot, Bank::Bits));
            }
            Instr::StoreVar { slot, .. } => {
                accesses
                    .variables_written
                    .push(variable(slot, Bank::Number));
            }
            Instr::StoreVarBits { slot, .. } => {
                accesses.variables_written.push(variable(slot, Bank::Bits));
            }
            _ => {}
        }
    }
    accesses.normalize();
    accesses
}

fn variable(index: u16, bank: Bank) -> VariableSlot {
    VariableSlot { index, bank }
}
