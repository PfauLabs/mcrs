use alloc::borrow::Cow;
use mcrs_command_syntax::{LibraryError, Span, StringSpan, SyntaxError};

pub const fn is_whitespace(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}

#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    input: &'a str,
    cursor: usize,
}

impl<'a> Reader<'a> {
    pub const fn at(input: &'a str, cursor: usize) -> Self {
        Self { input, cursor }
    }

    pub const fn input(&self) -> &'a str {
        self.input
    }

    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        self.cursor = cursor.min(self.input.len());
    }

    pub fn peek(&self) -> Option<char> {
        self.input.get(self.cursor..)?.chars().next()
    }

    pub fn accept(&mut self, c: char) -> bool {
        let accepted = self.peek() == Some(c);
        if accepted {
            self.cursor += c.len_utf8();
        }
        accepted
    }

    pub(crate) fn read(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.cursor += c.len_utf8();
        Some(c)
    }

    pub(crate) fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.cursor)
    }

    pub fn read_while(&mut self, accept: impl Fn(char) -> bool) -> Span {
        let start = self.cursor;
        while let Some(c) = self.peek().filter(|&c| accept(c)) {
            self.cursor += c.len_utf8();
        }
        self.span_from(start)
    }

    pub fn skip_whitespace(&mut self) {
        self.read_while(is_whitespace);
    }

    pub fn expect<E>(&mut self, c: char) -> Result<(), SyntaxError<E>> {
        if self.accept(c) {
            Ok(())
        } else {
            Err(SyntaxError::library(
                LibraryError::ExpectedSymbol(c),
                self.cursor,
            ))
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StringValue<'a> {
    raw: &'a str,
    quoted: bool,
}

impl<'a> StringValue<'a> {
    pub fn new(input: &'a str, string: StringSpan) -> Self {
        Self {
            raw: string.span.text(input),
            quoted: string.quoted,
        }
    }

    pub fn as_unescaped(&self) -> Option<&'a str> {
        (!self.quoted || !self.raw.contains('\\')).then_some(self.raw)
    }

    pub fn to_str(&self) -> Cow<'a, str> {
        self.as_unescaped()
            .map_or_else(|| Cow::Owned(self.chars().collect()), Cow::Borrowed)
    }

    pub fn chars(&self) -> impl Iterator<Item = char> + 'a {
        let mut escaped = false;
        let quoted = self.quoted;
        self.raw.chars().filter(move |&c| {
            if quoted && c == '\\' && !escaped {
                escaped = true;
                return false;
            }
            escaped = false;
            true
        })
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn len(&self) -> usize {
        self.chars().map(char::len_utf8).sum()
    }
}

impl PartialEq<str> for StringValue<'_> {
    fn eq(&self, other: &str) -> bool {
        self.chars().eq(other.chars())
    }
}

impl PartialEq<&str> for StringValue<'_> {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}
