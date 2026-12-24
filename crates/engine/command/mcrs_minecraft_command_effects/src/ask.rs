use crate::input::Input;
use bevy_ecs::system::SystemInput;
use mcrs_command::Chain;
use mcrs_command_reader::{Reader, StringArgument};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{WireArgument, text_matches};
use mcrs_minecraft_command_context::{Handler, Invocation, NotLoaded};
use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_text::{IntoText, Text};
use std::borrow::Cow;
use std::convert::Infallible;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Suggested {
    #[default]
    Done,
    OfType,
    NotLoaded,
}

impl From<()> for Suggested {
    fn from((): ()) -> Self {
        Self::Done
    }
}

impl<T: Into<Suggested>> From<Result<T, NotLoaded>> for Suggested {
    fn from(result: Result<T, NotLoaded>) -> Self {
        result.map_or(Self::NotLoaded, Into::into)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    Word,
    Quotable,
    Free,
}

impl TextForm {
    pub fn of(argument: &impl WireArgument) -> Self {
        let id = argument.wire().ok().map(|parser| parser.id.0);
        let key = id
            .and_then(|id| usize::try_from(id).ok())
            .and_then(|id| parser::ENTRIES.get(id));
        match key {
            Some(key) if *key == parser::WORD => Self::Word,
            Some(key) if *key == parser::QUOTED_STRING => Self::Quotable,
            _ => Self::Free,
        }
    }

    pub(crate) fn write(self, text: &str) -> Option<Cow<'_, str>> {
        match self {
            Self::Free => Some(Cow::Borrowed(text)),
            _ if is_word(text) => Some(Cow::Borrowed(text)),
            Self::Quotable => Some(Cow::Owned(quoted(text))),
            Self::Word => None,
        }
    }
}

fn is_word(text: &str) -> bool {
    let mut reader = Reader::at(text, 0);
    let read: Result<_, SyntaxError<Infallible>> = StringArgument::Word.read(&mut reader);
    !text.is_empty() && read.is_ok() && reader.cursor() == text.len()
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub start: usize,
    pub text: String,
    pub tooltip: Option<Text>,
}

pub struct SourceRequest<'a> {
    pub line: &'a str,
    pub chain: &'a Chain<Handler>,
    pub invocation: &'a Invocation,
    pub start: usize,
    pub form: TextForm,
    pub candidates: &'a mut Vec<Candidate>,
    pub warned: &'a mut bool,
}

impl<'a> SourceRequest<'a> {
    pub(crate) fn ask<T: Input>(self, input: T::At<'a>) -> Ask<'a, T> {
        Ask {
            input,
            invocation: self.invocation,
            token: self.line.get(self.start..).unwrap_or_default(),
            start: self.start,
            form: self.form,
            matches: text_matches,
            candidates: self.candidates,
            warned: self.warned,
        }
    }
}

pub struct Ask<'a, T: Input = ()> {
    pub input: T::At<'a>,
    pub invocation: &'a Invocation,
    token: &'a str,
    start: usize,
    form: TextForm,
    matches: fn(&str, &str) -> bool,
    candidates: &'a mut Vec<Candidate>,
    warned: &'a mut bool,
}

impl<'a, T: Input> Ask<'a, T> {
    pub fn typed(&self) -> &'a str {
        match self.form {
            TextForm::Quotable => self.token.strip_prefix(['"', '\'']).unwrap_or(self.token),
            TextForm::Word | TextForm::Free => self.token,
        }
    }

    pub fn at(&mut self, offset: usize) -> Ask<'_> {
        let quote = self.token.len() - self.typed().len();
        let (offset, form) = match self.form {
            form if offset == 0 => (0, form),
            TextForm::Quotable if quote == 0 => (offset, TextForm::Word),
            TextForm::Quotable => (offset.saturating_add(quote), TextForm::Free),
            form => (offset, form),
        };
        let offset = self.token.floor_char_boundary(offset);
        Ask {
            input: (),
            invocation: self.invocation,
            token: self.token.get(offset..).unwrap_or_default(),
            start: self.start + offset,
            form,
            matches: self.matches,
            candidates: self.candidates,
            warned: self.warned,
        }
    }

    pub fn matching(&mut self, matches: fn(&str, &str) -> bool) -> Ask<'_> {
        Ask {
            matches,
            ..self.at(0)
        }
    }

    pub fn suggest(&mut self, text: impl AsRef<str>) {
        self.push(text.as_ref(), || None);
    }

    pub fn suggest_with<D: IntoText>(
        &mut self,
        text: impl AsRef<str>,
        tooltip: impl FnOnce() -> D,
    ) {
        self.push(text.as_ref(), || Some(tooltip().into_text()));
    }

    pub fn suggest_all(&mut self, texts: impl IntoIterator<Item = impl AsRef<str>>) {
        for text in texts {
            self.suggest(text);
        }
    }

    fn push(&mut self, text: &str, tooltip: impl FnOnce() -> Option<Text>) {
        let typed = self.typed();
        if !(self.matches)(text, typed) {
            return;
        }
        let written = if typed.len() == self.token.len() {
            self.form.write(text)
        } else {
            Some(Cow::Owned(quoted(text)))
        };
        let Some(written) = written else {
            if !std::mem::replace(self.warned, true) {
                tracing::warn!("the argument cannot read the suggestion {text:?} of its source");
            }
            return;
        };
        if written != self.token {
            self.candidates.push(Candidate {
                start: self.start,
                text: written.into_owned(),
                tooltip: tooltip(),
            });
        }
    }
}

impl<T: Input> SystemInput for Ask<'_, T> {
    type Param<'i> = Ask<'i, T>;
    type Inner<'i> = Ask<'i, T>;

    fn wrap(this: Self::Inner<'_>) -> Self::Param<'_> {
        this
    }
}

#[non_exhaustive]
pub struct Call<'a, T: Input = ()> {
    pub input: T::At<'a>,
    pub invocation: &'a Invocation,
    pub line: &'a str,
}

impl<T: Input> SystemInput for Call<'_, T> {
    type Param<'i> = Call<'i, T>;
    type Inner<'i> = Call<'i, T>;

    fn wrap(this: Self::Inner<'_>) -> Self::Param<'_> {
        this
    }
}
