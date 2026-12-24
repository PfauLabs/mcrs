use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_snbt::{SnbtError, check_compound, read_compound};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NbtCompoundArgument;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NbtCompoundText<'a> {
    input: &'a str,
    start: usize,
}

impl NbtCompoundText<'_> {
    pub fn read(&self) -> Result<NbtCompound, SnbtError> {
        read_compound(self.input, self.start).map(|(compound, _)| compound)
    }
}

impl ArgumentType for NbtCompoundArgument {
    type Value<'a> = NbtCompoundText<'a>;
    type Error = SnbtError;
}

impl<S> Argument<S> for NbtCompoundArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        _: &S,
    ) -> Result<NbtCompoundText<'a>, SyntaxError<SnbtError>> {
        let start = reader.cursor();
        let end = check_compound(reader.input(), start)
            .map_err(|error| SyntaxError::argument(error, error.position))?;
        reader.set_cursor(end);
        Ok(NbtCompoundText {
            input: reader.input(),
            start,
        })
    }
}
