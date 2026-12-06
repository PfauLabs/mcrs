mod alloc_free;
mod coordinates;

use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;

pub fn read<'a, T: Argument<()>>(
    argument: &T,
    input: &'a str,
) -> (Result<T::Value<'a>, SyntaxError<T::Error>>, usize) {
    let mut reader = Reader::at(input, 0);
    let value = argument.parse(&mut reader, &());
    (value, reader.cursor())
}
