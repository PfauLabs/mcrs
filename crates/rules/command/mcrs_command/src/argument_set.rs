use crate::context_view::ContextView;
use crate::error::SyntaxError;
use crate::reader::Reader;
use crate::suggest::SuggestionBuilder;

pub trait ArgumentSet<S> {
    type Error: Copy;
    type Tooltip: PartialEq;

    fn check(&self, reader: &mut Reader<'_>, source: &S) -> Result<(), SyntaxError<Self::Error>>;

    fn suggest<'t>(
        &'t self,
        source: &'t S,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, Self::Tooltip>,
    );
}
