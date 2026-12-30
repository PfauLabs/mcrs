use mcrs_command_syntax::SyntaxError;

pub trait ArgumentSet<S> {
    type Error: Copy;

    fn check(
        &self,
        input: &str,
        start: usize,
        source: &mut S,
    ) -> Result<usize, SyntaxError<Self::Error>>;
}
