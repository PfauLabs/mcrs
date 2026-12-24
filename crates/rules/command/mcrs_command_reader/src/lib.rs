#![no_std]

mod argument;
mod number;
mod reader;

pub use argument::{
    Argument, ArgumentType, BoolArgument, DoubleArgument, FloatArgument, IntegerArgument,
    LongArgument, NumberArgument, StringArgument,
};
pub use number::Number;
pub use reader::{Reader, StringValue, is_whitespace};
