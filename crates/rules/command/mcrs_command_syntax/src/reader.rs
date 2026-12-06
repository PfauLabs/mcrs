use crate::error::{LibraryError, SyntaxError};
use crate::number::Number;
use crate::span::{Span, StringSpan};

pub const SEPARATOR: char = ' ';

pub const fn is_whitespace(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}

const fn is_number_char(c: char) -> bool {
    matches!(c, '0'..='9' | '.' | '-')
}

const fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'')
}

const fn is_unquoted_char(c: char) -> bool {
    matches!(c, '0'..='9' | 'A'..='Z' | 'a'..='z' | '_' | '-' | '.' | '+')
}

#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    input: &'a str,
    cursor: usize,
}

impl<'a> Reader<'a> {
    pub const fn new(input: &'a str) -> Self {
        Self { input, cursor: 0 }
    }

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

    pub fn remaining(&self) -> &'a str {
        self.input.get(self.cursor..).unwrap_or_default()
    }

    pub const fn at_end(&self) -> bool {
        self.cursor >= self.input.len()
    }

    pub fn peek(&self) -> Option<char> {
        self.remaining().chars().next()
    }

    pub fn peek_is(&self, c: char) -> bool {
        self.peek() == Some(c)
    }

    pub fn skip(&mut self) {
        self.read();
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
        if self.peek_is(c) {
            self.skip();
            Ok(())
        } else {
            Err(SyntaxError::library(
                LibraryError::ExpectedSymbol(c),
                self.cursor,
            ))
        }
    }

    pub fn read_unquoted(&mut self) -> Span {
        self.read_while(is_unquoted_char)
    }

    pub fn read_number<T: Number, E>(&mut self) -> Result<T, SyntaxError<E>> {
        let token = self.read_while(is_number_char);
        if token.is_empty() {
            return Err(SyntaxError::library(T::EXPECTED, self.cursor));
        }
        if let Some(value) = token
            .text(self.input)
            .parse()
            .ok()
            .filter(|&value| T::is_finite(value))
        {
            Ok(value)
        } else {
            self.cursor = token.start;
            Err(SyntaxError::library(T::invalid(token), token.start))
        }
    }

    fn read_quoted_body<E>(&mut self, terminator: char) -> Result<StringSpan, SyntaxError<E>> {
        let start = self.cursor;
        loop {
            let Some(c) = self.read() else {
                return Err(SyntaxError::library(
                    LibraryError::ExpectedEndOfQuote,
                    self.cursor,
                ));
            };
            if c == '\\' {
                match self.peek() {
                    Some(next) if next == terminator || next == '\\' => self.skip(),
                    Some(next) => {
                        return Err(SyntaxError::library(
                            LibraryError::InvalidEscape(next),
                            self.cursor,
                        ));
                    }
                    None => {
                        return Err(SyntaxError::library(
                            LibraryError::ExpectedEndOfQuote,
                            self.cursor,
                        ));
                    }
                }
            } else if c == terminator {
                return Ok(StringSpan {
                    span: Span::new(start, self.cursor - c.len_utf8()),
                    quoted: true,
                });
            }
        }
    }

    pub fn read_string<E>(&mut self) -> Result<StringSpan, SyntaxError<E>> {
        match self.peek() {
            Some(quote) if is_quote(quote) => {
                self.skip();
                self.read_quoted_body(quote)
            }
            _ => Ok(StringSpan {
                span: self.read_unquoted(),
                quoted: false,
            }),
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
