#![cfg(test)]

mod block;
mod block_alloc_free;
mod entity;
mod entity_alloc_free;
mod feedback;
mod item;
mod message;
mod tree;

use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{CommandLevel, NoLookup, Source};
use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

pub const OP: Source<'static, NoLookup> = Source::new(CommandLevel::Gamemasters, &NoLookup);
pub const GUEST: Source<'static, NoLookup> = Source::new(CommandLevel::All, &NoLookup);

pub fn read<'a, T: Argument<Source<'static, NoLookup>>>(
    argument: &T,
    input: &'a str,
    source: &Source<'static, NoLookup>,
) -> (Result<T::Value<'a>, SyntaxError<T::Error>>, usize) {
    let mut reader = Reader::at(input, 0);
    let value = argument.parse(&mut reader, source);
    (value, reader.cursor())
}
