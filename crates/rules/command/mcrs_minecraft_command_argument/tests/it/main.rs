mod keyword;
mod resource;
mod time;

use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{CommandLevel, NoLookup, Source};

pub const OP: Source<'static, NoLookup> = Source::new(CommandLevel::Gamemasters, &NoLookup);

pub fn read<'a, T: Argument<Source<'static, NoLookup>>>(
    argument: &T,
    input: &'a str,
    source: &Source<'static, NoLookup>,
) -> (Result<T::Value<'a>, SyntaxError<T::Error>>, usize) {
    let mut reader = Reader::at(input, 0);
    let value = argument.parse(&mut reader, source);
    (value, reader.cursor())
}
