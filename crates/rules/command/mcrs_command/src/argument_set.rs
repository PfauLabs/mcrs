use crate::context_view::ContextView;
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};

pub trait ArgumentSet<S> {
    type Error: Copy;
    type Tooltip: PartialEq;

    fn check(
        &self,
        input: &str,
        start: usize,
        source: &S,
    ) -> Result<usize, SyntaxError<Self::Error>>;

    fn suggest<'t>(
        &'t self,
        source: &'t S,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, Self::Tooltip>,
    );
}
