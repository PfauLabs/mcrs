mod alloc_free;
mod coordinates;

use mcrs_command_syntax::{Argument, Reader, SyntaxError};

pub fn read<'a, T: Argument<()>>(
    argument: &T,
    input: &'a str,
) -> (Result<T::Value<'a>, SyntaxError<T::Error>>, usize) {
    let mut reader = Reader::at(input, 0);
    let value = argument.parse(&mut reader, &());
    (value, reader.cursor())
}
