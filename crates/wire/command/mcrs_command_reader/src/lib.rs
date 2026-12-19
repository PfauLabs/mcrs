#![no_std]

mod argument;
mod number;
mod pair_list;
mod reader;

pub use argument::{
    Argument, BoolArgument, DoubleArgument, FloatArgument, IntegerArgument, LongArgument,
    NumberArgument, StringArgument,
};
pub use number::Number;
pub use pair_list::{NoValueAt, Pair, PairList, Pairs, Reached, UnclosedAt, entries};
pub use reader::{Reader, StringValue, is_whitespace};
