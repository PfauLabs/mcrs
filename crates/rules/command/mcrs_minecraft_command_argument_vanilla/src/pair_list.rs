use mcrs_command_reader::{Reader, StringArgument};
use mcrs_command_syntax::{StringSpan, SyntaxError};

#[derive(Clone, Copy)]
pub(crate) enum Reached<R> {
    Name { first: bool },
    Key,
    Equals,
    Value { name: StringSpan, resolved: R },
    AfterValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoValueAt {
    Cursor,
    NameStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnclosedAt {
    End,
    ValueStart,
}

pub(crate) struct Pair<V> {
    pub(crate) name: StringSpan,
    pub(crate) value: V,
}

pub(crate) trait Pairs<'a> {
    type Error;
    type Resolved: Copy;
    type Value;
    const NO_VALUE: NoValueAt;
    const UNCLOSED: UnclosedAt;

    fn reached(&mut self, _step: Reached<Self::Resolved>, _cursor: usize) {}

    fn name(
        &mut self,
        reader: &Reader<'a>,
        name: StringSpan,
    ) -> Result<Self::Resolved, Self::Error>;

    fn no_value(&self, name: StringSpan) -> Self::Error;

    fn value(
        &mut self,
        reader: &mut Reader<'a>,
        name: StringSpan,
        resolved: Self::Resolved,
    ) -> Result<Self::Value, SyntaxError<Self::Error>>;

    fn unclosed(&self) -> Self::Error;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Name,
    Separator,
    Closed,
}

pub(crate) struct PairList<G> {
    grammar: G,
    phase: Phase,
    first: bool,
    value_start: Option<usize>,
}

impl<'a, G: Pairs<'a>> PairList<G> {
    pub(crate) fn open(reader: &mut Reader<'a>, grammar: G) -> Self {
        reader.skip_whitespace();
        Self {
            grammar,
            phase: Phase::Name,
            first: true,
            value_start: None,
        }
    }

    pub(crate) fn next(
        &mut self,
        reader: &mut Reader<'a>,
    ) -> Result<Option<Pair<G::Value>>, SyntaxError<G::Error>> {
        let step = self.advance(reader);
        if !matches!(step, Ok(Some(_))) {
            self.phase = Phase::Closed;
        }
        step
    }

    fn advance(
        &mut self,
        reader: &mut Reader<'a>,
    ) -> Result<Option<Pair<G::Value>>, SyntaxError<G::Error>> {
        if self.phase == Phase::Closed {
            return Ok(None);
        }
        if self.phase == Phase::Separator {
            reader.skip_whitespace();
            self.grammar.reached(Reached::AfterValue, reader.cursor());
            if reader.peek().is_none() {
                return self.close(reader);
            }
            self.value_start = None;
            if reader.peek() == Some(']') {
                return self.close(reader);
            }
            if !reader.accept(',') {
                let kind = self.grammar.unclosed();
                return Err(SyntaxError::argument(kind, reader.cursor()));
            }
            self.first = false;
            self.phase = Phase::Name;
        }
        self.grammar
            .reached(Reached::Name { first: self.first }, reader.cursor());
        if reader.peek().is_none() || reader.peek() == Some(']') {
            return self.close(reader);
        }
        reader.skip_whitespace();
        self.grammar.reached(Reached::Key, reader.cursor());
        let name_start = reader.cursor();
        let name = StringArgument::Phrase.read(reader)?;
        let resolved = match self.grammar.name(reader, name) {
            Ok(resolved) => resolved,
            Err(kind) => {
                reader.set_cursor(name_start);
                return Err(SyntaxError::argument(kind, name_start));
            }
        };
        reader.skip_whitespace();
        self.grammar.reached(Reached::Equals, reader.cursor());
        if !reader.accept('=') {
            let at = match G::NO_VALUE {
                NoValueAt::Cursor => reader.cursor(),
                NoValueAt::NameStart => name_start,
            };
            reader.set_cursor(at);
            return Err(SyntaxError::argument(self.grammar.no_value(name), at));
        }
        reader.skip_whitespace();
        self.grammar
            .reached(Reached::Value { name, resolved }, reader.cursor());
        self.value_start = Some(reader.cursor());
        let value = self.grammar.value(reader, name, resolved)?;
        self.phase = Phase::Separator;
        Ok(Some(Pair { name, value }))
    }

    fn close(
        &mut self,
        reader: &mut Reader<'a>,
    ) -> Result<Option<Pair<G::Value>>, SyntaxError<G::Error>> {
        if reader.peek().is_some() {
            reader.set_cursor(reader.cursor() + 1);
            return Ok(None);
        }
        let at = match (G::UNCLOSED, self.value_start) {
            (UnclosedAt::ValueStart, Some(start)) => start,
            _ => reader.cursor(),
        };
        reader.set_cursor(at);
        Err(SyntaxError::argument(self.grammar.unclosed(), at))
    }
}

struct Skim;

impl Pairs<'_> for Skim {
    type Error = ();
    type Resolved = ();
    type Value = StringSpan;
    const NO_VALUE: NoValueAt = NoValueAt::Cursor;
    const UNCLOSED: UnclosedAt = UnclosedAt::End;

    fn name(&mut self, _reader: &Reader<'_>, _name: StringSpan) -> Result<(), ()> {
        Ok(())
    }

    fn no_value(&self, _name: StringSpan) -> Self::Error {}

    fn value(
        &mut self,
        reader: &mut Reader<'_>,
        _name: StringSpan,
        (): (),
    ) -> Result<StringSpan, SyntaxError<()>> {
        StringArgument::Phrase.read(reader)
    }

    fn unclosed(&self) -> Self::Error {}
}

pub(crate) fn entries(
    input: &str,
    list: Option<usize>,
) -> impl Iterator<Item = (StringSpan, StringSpan)> + '_ {
    let mut open = list.map(|start| {
        let mut reader = Reader::at(input, start + 1);
        let pairs = PairList::open(&mut reader, Skim);
        (reader, pairs)
    });
    core::iter::from_fn(move || {
        let (reader, pairs) = open.as_mut()?;
        let pair = pairs.next(reader).ok().flatten()?;
        Some((pair.name, pair.value))
    })
}
