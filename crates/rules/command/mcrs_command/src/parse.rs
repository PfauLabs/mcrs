use crate::argument::{Argument, ArgumentSet};
use crate::argument_handle::ArgumentHandle;
use crate::contains::Contains;
use crate::context_view::{ContextView, Entry, SuggestionParent, contexts};
use crate::error::{LibraryError, SyntaxError};
use crate::graph::Graph;
use crate::node_id::NodeId;
use crate::node_kind::NodeKind;
use crate::reader::{Reader, SEPARATOR};
use crate::requirement::Requirement;
use crate::span::Span;
use crate::suggest::{Suggestion, SuggestionBuilder, starts_with_ignore_case};
use alloc::vec::Vec;

const MAX_DEPTH: usize = 512;

#[derive(Debug)]
pub struct ParseScratch<E> {
    entries: Vec<Entry>,
    errors: Vec<SyntaxError<E>>,
}

impl<E> Default for ParseScratch<E> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }
}

impl<E> ParseScratch<E> {
    fn keep(&mut self, entry_base: usize, entry: usize, error_base: usize, error: usize) {
        move_down(&mut self.entries, entry_base, entry);
        move_down(&mut self.errors, error_base, error);
    }
}

fn move_down<T>(items: &mut Vec<T>, base: usize, from: usize) {
    if from > base && from <= items.len() {
        items.drain(base..from);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    complete: bool,
    clean: bool,
}

impl Rank {
    const BEST: Rank = Rank {
        complete: true,
        clean: true,
    };
}

#[derive(Clone, Copy, Debug)]
struct Best {
    rank: Rank,
    end: usize,
}

#[derive(Debug)]
pub struct ParseResult<'a, 's, E> {
    input: &'a str,
    cursor: usize,
    entries: &'s [Entry],
    errors: &'s [SyntaxError<E>],
}

impl<'a, 's, E: Copy> ParseResult<'a, 's, E> {
    pub fn input(&self) -> &'a str {
        self.input
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn contexts(&self) -> impl Iterator<Item = ContextView<'s>> + 's {
        contexts(self.entries)
    }

    pub fn errors(&self) -> impl Iterator<Item = SyntaxError<E>> + 's {
        self.errors.iter().copied()
    }

    pub(crate) fn entries(&self) -> &'s [Entry] {
        self.entries
    }

    pub(crate) fn command_context(&self) -> Result<ContextView<'s>, SyntaxError<E>> {
        if self.cursor < self.input.len() {
            if let [only] = self.errors {
                return Err(*only);
            }
            let top_is_empty = self
                .contexts()
                .next()
                .is_none_or(|top| top.span().is_empty());
            let kind = if top_is_empty {
                LibraryError::UnknownCommand
            } else {
                LibraryError::UnknownArgument
            };
            return Err(SyntaxError::library(kind, self.cursor));
        }
        self.contexts().last().ok_or(SyntaxError::library(
            LibraryError::UnknownCommand,
            self.cursor,
        ))
    }

    pub fn suggestion_parent_at(&self, cursor: usize) -> SuggestionParent<'s> {
        let cursor = cursor.min(self.input.len());
        let mut contexts = self.contexts().peekable();
        while let Some(context) = contexts.next() {
            if context.span().end < cursor && contexts.peek().is_some() {
                continue;
            }
            return context.suggestion_parent(cursor);
        }
        SuggestionParent::root(cursor)
    }
}

impl<A, R, H> Graph<A, R, H> {
    pub fn check<'s, E: Copy>(
        &self,
        parse: &ParseResult<'_, 's, E>,
    ) -> Result<(ContextView<'s>, &H), SyntaxError<E>> {
        let context = parse.command_context()?;
        context
            .last()
            .and_then(|(node, _)| self.node(node)?.command())
            .map(|command| (context, command))
            .ok_or(SyntaxError::library(
                LibraryError::UnknownCommand,
                parse.cursor(),
            ))
    }

    pub fn parse<'a, 's, S>(
        &self,
        input: &'a str,
        start: usize,
        source: &S,
        scratch: &'s mut ParseScratch<A::Error>,
    ) -> ParseResult<'a, 's, A::Error>
    where
        A: ArgumentSet<S>,
        R: Requirement<S>,
    {
        scratch.entries.clear();
        scratch.errors.clear();
        let start = start.min(input.len());
        scratch.entries.push(Entry::Context {
            root: NodeId::ROOT,
            start,
        });
        let cursor = self.level(NodeId::ROOT, input, start, source, scratch, 0);
        ParseResult {
            input,
            cursor,
            entries: &scratch.entries,
            errors: &scratch.errors,
        }
    }

    fn level<S>(
        &self,
        node: NodeId,
        input: &str,
        cursor: usize,
        source: &S,
        scratch: &mut ParseScratch<A::Error>,
        depth: usize,
    ) -> usize
    where
        A: ArgumentSet<S>,
        R: Requirement<S>,
    {
        let Some(parent) = self.node(node).filter(|_| depth < MAX_DEPTH) else {
            return cursor;
        };
        let entry_base = scratch.entries.len();
        let error_base = scratch.errors.len();
        let rest = input.get(cursor..).unwrap_or_default();
        let token = rest.split(SEPARATOR).next().unwrap_or_default();
        let literal = parent.children().iter().copied().find(|&child| {
            self.node(child).is_some_and(|child| {
                matches!(child.kind(), NodeKind::Literal(name) if **name == *token)
                    && child.requirement().test(source)
            })
        });
        let only_literal = literal.as_slice();
        let candidates = if literal.is_some() {
            only_literal
        } else {
            parent.children()
        };

        let mut best: Option<Best> = None;
        for &child in candidates {
            let Some(child_node) = self.node(child) else {
                continue;
            };
            if literal.is_none()
                && (child_node.is_literal() || !child_node.requirement().test(source))
            {
                continue;
            }
            let entry_start = scratch.entries.len();
            let error_start = scratch.errors.len();
            let mut reader = Reader::at(input, cursor);
            let parsed = match child_node.kind() {
                NodeKind::Root => continue,
                NodeKind::Literal(name) => {
                    reader.set_cursor(cursor + name.len());
                    Ok(())
                }
                NodeKind::Argument { argument, .. } => argument.check(&mut reader, source),
            }
            .and_then(|()| {
                if reader.at_end() || reader.peek_is(SEPARATOR) {
                    Ok(())
                } else {
                    Err(SyntaxError::library(
                        LibraryError::ExpectedSeparator,
                        reader.cursor(),
                    ))
                }
            });
            if let Err(error) = parsed {
                if best.is_none() {
                    scratch.errors.push(error);
                }
                continue;
            }

            let end = reader.cursor();
            scratch.entries.push(Entry::Node {
                node: child,
                span: Span::new(cursor, end),
            });
            let remaining = input.len() - end;
            if let Some(target) = self
                .followed_redirect(child, source)
                .filter(|_| remaining >= 1)
            {
                scratch.entries.push(Entry::Context {
                    root: target,
                    start: end + 1,
                });
                let nested = self.level(target, input, end + 1, source, scratch, depth + 1);
                scratch.keep(entry_base, entry_start, error_base, error_start);
                return nested;
            }
            let nested = if remaining >= 2 {
                self.level(child, input, end + 1, source, scratch, depth + 1)
            } else {
                end
            };
            let rank = Rank {
                complete: nested >= input.len(),
                clean: scratch.errors.len() == error_start,
            };
            match best {
                Some(best) if rank <= best.rank => {
                    scratch.entries.truncate(entry_start);
                    scratch.errors.truncate(error_start);
                }
                _ => {
                    scratch.keep(entry_base, entry_start, error_base, error_start);
                    best = Some(Best { rank, end: nested });
                }
            }
            if rank == Rank::BEST {
                break;
            }
        }
        best.map_or(cursor, |best| best.end)
    }

    pub fn suggest<'t, S, E: Copy>(
        &'t self,
        parse: &ParseResult<'t, '_, E>,
        source: &'t S,
        out: &mut Vec<Suggestion<'t, A::Tooltip>>,
    ) where
        A: ArgumentSet<S>,
        R: Requirement<S>,
    {
        let SuggestionParent {
            node,
            start,
            context,
        } = parse.suggestion_parent_at(parse.input().len());
        let Some(parent) = self.node(node) else {
            return;
        };
        let mut builder = SuggestionBuilder::new(parse.input(), start, out);
        for &child in parent.children() {
            let Some(child) = self
                .node(child)
                .filter(|child| child.requirement().test(source))
            else {
                continue;
            };
            match child.kind() {
                NodeKind::Root => {}
                NodeKind::Literal(name) => {
                    builder.suggest_matching([&**name], starts_with_ignore_case);
                }
                NodeKind::Argument { argument, .. } => {
                    argument.suggest(source, &context, &mut builder);
                }
            }
        }
    }

    pub fn value<'a, S, T>(
        &self,
        input: &'a str,
        span: Span,
        arg: ArgumentHandle<T>,
        source: &S,
    ) -> Option<Result<T::Value<'a>, SyntaxError<T::Error>>>
    where
        A: Contains<T>,
        T: Argument<S>,
    {
        let argument = self.node(arg.node())?.argument()?.get()?;
        let mut reader = Reader::at(input, span.start);
        Some(argument.parse(&mut reader, source))
    }
}
