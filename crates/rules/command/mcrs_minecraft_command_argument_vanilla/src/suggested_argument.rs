use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::SyntaxError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuggestedArgument<A> {
    pub argument: A,
    pub strings: &'static [&'static str],
}

impl<A: ArgumentType> ArgumentType for SuggestedArgument<A> {
    type Value<'a> = A::Value<'a>;
    type Error = A::Error;
}

impl<S, A: Argument<S>> Argument<S> for SuggestedArgument<A> {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &S,
    ) -> Result<A::Value<'a>, SyntaxError<A::Error>> {
        self.argument.parse(reader, source)
    }
}
