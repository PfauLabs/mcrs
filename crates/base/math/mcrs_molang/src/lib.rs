#![no_std]

extern crate alloc;

mod accesses;
mod bytecode;
mod compile;
mod diagnostic;
mod emit;
mod ir;
mod layout;
mod lower;
mod lowering;
pub mod math;
mod parse;
mod pass;
mod query;
mod syntax;
mod value;

pub use accesses::Accesses;
pub use bytecode::{Expression, Instr, Program, Reg};
pub use compile::{CompileOptions, Compiled, Source, compile, compile_text};
pub use diagnostic::{Diagnostic, ErrorKind, Span, Warning, WarningKind};
pub use layout::{Bank, TypeConflict, VariableLayout, VariableSlot};
pub use lowering::{ResourceArray, ResourceSet};
pub use parse::parse;
pub use query::{
    Argument, Arguments, Literal, LiteralKey, QueryBinding, QueryDeclaration, QueryError,
    QueryHost, QueryRegistry, QueryScope, QuerySlot, Resolution, SlotKey, UseContext,
};
pub use syntax::{BinaryOp, Body, Expr, ExprKind, Stmt, StmtKind, Syntax, UnaryOp, VariableSpace};
pub use value::{Milestone, Rate, Resource, ResourceKind, Value, ValueType, string_hash};
