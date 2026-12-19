use mcrs_command_graph::NodeId;
use mcrs_command_syntax::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Context { root: NodeId, start: usize },
    Node { node: NodeId, span: Span },
}

#[derive(Clone, Copy, Debug)]
pub struct ContextView<'s> {
    root: NodeId,
    start: usize,
    nodes: &'s [Entry],
}

pub(crate) fn contexts(entries: &[Entry]) -> impl Iterator<Item = ContextView<'_>> + '_ {
    entries
        .iter()
        .enumerate()
        .filter_map(move |(index, entry)| match *entry {
            Entry::Context { root, start } => {
                let rest = entries.get(index + 1..).unwrap_or_default();
                let len = rest
                    .iter()
                    .position(|entry| matches!(entry, Entry::Context { .. }))
                    .unwrap_or(rest.len());
                Some(ContextView {
                    root,
                    start,
                    nodes: rest.get(..len).unwrap_or_default(),
                })
            }
            Entry::Node { .. } => None,
        })
}

impl<'s> ContextView<'s> {
    #[must_use]
    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, Span)> + use<'s> {
        self.nodes.iter().filter_map(|entry| match *entry {
            Entry::Node { node, span } => Some((node, span)),
            Entry::Context { .. } => None,
        })
    }

    pub fn last(&self) -> Option<(NodeId, Span)> {
        self.nodes().last()
    }

    pub(crate) fn span(&self) -> Span {
        Span::new(
            self.start,
            self.last()
                .map_or(self.start, |(_, span)| span.end.max(self.start)),
        )
    }

    pub(crate) fn suggestion_parent(mut self, cursor: usize) -> SuggestionParent<'s> {
        let span = self.span();
        let parent = if span.end < cursor {
            match self.last() {
                Some((node, span)) => (node, span.end + 1),
                None => (self.root, span.start),
            }
        } else {
            let mut previous = self.root;
            let mut parent = (self.last().map_or(self.root, |(node, _)| node), span.start);
            for (node, node_span) in self.nodes() {
                if node_span.contains(cursor) {
                    parent = (previous, node_span.start);
                    break;
                }
                previous = node;
            }
            parent
        };
        let start = parent.1.min(cursor);
        let before = self
            .nodes
            .iter()
            .position(|entry| matches!(*entry, Entry::Node { span, .. } if span.end >= start))
            .unwrap_or(self.nodes.len());
        self.nodes = self.nodes.get(..before).unwrap_or_default();
        SuggestionParent {
            node: parent.0,
            start,
            context: self,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SuggestionParent<'s> {
    pub node: NodeId,
    pub start: usize,
    pub context: ContextView<'s>,
}

impl SuggestionParent<'_> {
    pub(crate) const fn root(cursor: usize) -> Self {
        Self {
            node: NodeId::ROOT,
            start: cursor,
            context: ContextView {
                root: NodeId::ROOT,
                start: 0,
                nodes: &[],
            },
        }
    }
}
