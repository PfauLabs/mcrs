use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuggestedArgument<A> {
    pub argument: A,
    pub strings: &'static [&'static str],
}

impl<S, A: Argument<S>> Argument<S> for SuggestedArgument<A> {
    type Value<'a> = A::Value<'a>;
    type Error = A::Error;

    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &S,
    ) -> Result<A::Value<'a>, SyntaxError<A::Error>> {
        self.argument.parse(reader, source)
    }
}
