use crate::argument_set::ArgumentSet;
use crate::context_view::{ContextView, Entry, SuggestionParent, contexts};
use alloc::vec::Vec;
use mcrs_command_graph::{Graph, Node, NodeId, NodeKind, Requirement, Suggests};
use mcrs_command_syntax::{
    LibraryError, SEPARATOR, Span, Suggestion, SuggestionBuilder, SyntaxError,
    starts_with_ignore_case,
};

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
    pub fn parse<'a, 's, A, R, H, S>(
        &'s mut self,
        graph: &Graph<A, R, H>,
        input: &'a str,
        start: usize,
        source: &mut S,
    ) -> ParseResult<'a, 's, E>
    where
        A: ArgumentSet<S, Error = E>,
        R: Requirement<S>,
    {
        self.entries.clear();
        self.errors.clear();
        let start = start.min(input.len());
        self.entries.push(Entry::Context {
            root: NodeId::ROOT,
            start,
        });
        let cursor = level(graph, NodeId::ROOT, input, start, source, self, 0);
        ParseResult {
            input,
            cursor,
            entries: &self.entries,
            errors: &self.errors,
        }
    }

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

    pub fn contexts_before_root_redirect(&self) -> impl Iterator<Item = ContextView<'s>> + 's {
        self.contexts()
            .enumerate()
            .take_while(|(stage, context)| *stage == 0 || context.root() != NodeId::ROOT)
            .map(|(_, context)| context)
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

    pub fn command<'g, A, R, H>(
        &self,
        graph: &'g Graph<A, R, H>,
    ) -> Result<(ContextView<'s>, &'g H), SyntaxError<E>> {
        let context = self.command_context()?;
        context
            .last()
            .and_then(|(node, _)| graph.node(node)?.command())
            .map(|command| (context, command))
            .ok_or(SyntaxError::library(
                LibraryError::UnknownCommand,
                self.cursor(),
            ))
    }

    pub fn suggest<'t, A, R, H, S, T>(
        &self,
        graph: &'t Graph<A, R, H>,
        source: &S,
        matches: fn(&str, &str) -> bool,
        out: &mut Vec<Suggestion<'t, T>>,
        mut argument: impl FnMut(&'t Node<A, R, H>, &ContextView<'_>, &mut SuggestionBuilder<'t, '_, T>),
    ) -> usize
    where
        'a: 't,
        R: Requirement<S>,
        T: PartialEq,
    {
        let SuggestionParent {
            node,
            start,
            context,
        } = self.suggestion_parent_at(self.input().len());
        let Some(parent) = graph.node(node) else {
            return start;
        };
        let mut builder = SuggestionBuilder::new(self.input(), start, out);
        for &child in parent.children() {
            let Some(child) = graph
                .node(child)
                .filter(|child| child.requirement().test(source))
            else {
                continue;
            };
            match (child.kind(), child.suggests()) {
                (NodeKind::Root, _) => {}
                (NodeKind::Literal(name), _) => {
                    builder.suggest_matching([&**name], starts_with_ignore_case);
                }
                (NodeKind::Argument { .. }, Suggests::Strings(strings)) => {
                    builder.suggest_matching(strings.iter().map(|text| &**text), matches);
                }
                (NodeKind::Argument { .. }, Suggests::Type | Suggests::Source(_)) => {
                    argument(child, &context, &mut builder);
                }
            }
        }
        start
    }
}

fn level<A, R, H, S>(
    graph: &Graph<A, R, H>,
    node: NodeId,
    input: &str,
    cursor: usize,
    source: &mut S,
    scratch: &mut ParseScratch<A::Error>,
    depth: usize,
) -> usize
where
    A: ArgumentSet<S>,
    R: Requirement<S>,
{
    let Some(parent) = graph.node(node).filter(|_| depth < MAX_DEPTH) else {
        return cursor;
    };
    let entry_base = scratch.entries.len();
    let error_base = scratch.errors.len();
    let rest = input.get(cursor..).unwrap_or_default();
    let token = rest.split(SEPARATOR).next().unwrap_or_default();
    let literal = parent.children().iter().copied().find(|&child| {
        graph.node(child).is_some_and(|child| {
            matches!(child.kind(), NodeKind::Literal(name) if **name == *token)
                && child.requirement().test(&*source)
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
        let Some(child_node) = graph.node(child) else {
            continue;
        };
        if literal.is_none()
            && (matches!(child_node.kind(), NodeKind::Literal(_))
                || !child_node.requirement().test(&*source))
        {
            continue;
        }
        let entry_start = scratch.entries.len();
        let error_start = scratch.errors.len();
        let parsed = match child_node.kind() {
            NodeKind::Root => continue,
            NodeKind::Literal(name) => Ok(cursor + name.len()),
            NodeKind::Argument { argument, .. } => argument.check(input, cursor, source),
        }
        .and_then(|end| {
            if input
                .get(end..)
                .is_none_or(|rest| rest.is_empty() || rest.starts_with(SEPARATOR))
            {
                Ok(end)
            } else {
                Err(SyntaxError::library(LibraryError::ExpectedSeparator, end))
            }
        });
        let end = match parsed {
            Ok(end) => end,
            Err(error) => {
                if best.is_none() {
                    scratch.errors.push(error);
                }
                continue;
            }
        };
        scratch.entries.push(Entry::Node {
            node: child,
            span: Span::new(cursor, end),
        });
        let remaining = input.len() - end;
        if let Some(target) = graph
            .followed_redirect(child, source)
            .filter(|_| remaining >= 1)
        {
            scratch.entries.push(Entry::Context {
                root: target,
                start: end + 1,
            });
            let nested = level(graph, target, input, end + 1, source, scratch, depth + 1);
            scratch.keep(entry_base, entry_start, error_base, error_start);
            return nested;
        }
        let nested = if remaining >= 2 {
            level(graph, child, input, end + 1, source, scratch, depth + 1)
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
