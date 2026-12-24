use crate::permission::PermissionCheck;
use crate::source::Source;
use mcrs_command::ContextView;
use mcrs_command_graph::{Graph, NodeId, NodeKind, Suggests};
use mcrs_command_syntax::{SuggestionBuilder, SuggestionList};
use mcrs_minecraft_command_tree::{ArgumentParser, CommandNode, CommandNodeKind, SuggestionType};
use mcrs_minecraft_keys::command_suggestion_type::ASK_SERVER;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{VarInt, utf16_position};
use std::borrow::Cow;

pub trait WireArgument {
    type WireError: core::error::Error + Send + Sync + 'static;

    fn wire(&self) -> Result<ArgumentParser<'static>, Self::WireError>;

    fn suggestion_type(&self) -> Option<SuggestionType<'static>>;

    fn is_signed(&self) -> bool {
        false
    }

    fn reads_rest(&self) -> bool {
        false
    }
}

pub trait SuggestType<L> {
    fn suggest<'t>(
        &'t self,
        source: &'t Source<'_, L>,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, &'static str>,
    );
}

pub fn signed_argument_names<A: WireArgument, R, H>(
    graph: &Graph<A, R, H>,
    nodes: impl Iterator<Item = NodeId>,
) -> impl Iterator<Item = &str> {
    nodes.filter_map(|node| match graph.node(node)?.kind() {
        NodeKind::Argument { name, argument } if argument.is_signed() => Some(&**name),
        _ => None,
    })
}

pub fn signatures_match<'g, I: Iterator<Item = &'g str>>(
    entries: &[String],
    arguments: impl Fn() -> I,
) -> bool {
    entries.is_empty()
        || (entries
            .iter()
            .all(|entry| arguments().any(|argument| argument == entry))
            && arguments().all(|argument| entries.iter().any(|entry| entry == argument)))
}

const MAX_SUGGESTIONS: usize = 1000;

fn number(index: usize) -> VarInt {
    VarInt(i32::try_from(index).unwrap_or(i32::MAX))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerTree<'a> {
    pub nodes: Vec<CommandNode<'a>>,
    pub root: VarInt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionEntry {
    pub text: String,
    pub tooltip: Option<Text>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionReply {
    pub start: VarInt,
    pub length: VarInt,
    pub entries: Vec<SuggestionEntry>,
}

pub fn player_tree<'a, A: WireArgument, H, L>(
    graph: &'a Graph<A, PermissionCheck, H>,
    source: &Source<'_, L>,
) -> Result<PlayerTree<'a>, A::WireError> {
    let mut visible = vec![false; graph.node_count()];
    for (id, node) in graph.nodes() {
        let shown = match node.parent() {
            None => true,
            Some(parent) => {
                visible.get(parent.index()).copied().unwrap_or(false)
                    && node.requirement().passes(source.level)
            }
        };
        if let Some(slot) = visible.get_mut(id.index()) {
            *slot = shown;
        }
    }
    let mut numbers: Vec<Option<usize>> = vec![None; graph.node_count()];
    let mut order = Vec::new();
    let mut pending = vec![NodeId::ROOT];
    while let Some(id) = pending.pop() {
        let Some(slot) = numbers.get_mut(id.index()) else {
            continue;
        };
        if slot.is_some() || !visible.get(id.index()).copied().unwrap_or(false) {
            continue;
        }
        *slot = Some(order.len());
        order.push(id);
        if let Some(node) = graph.node(id) {
            pending.extend(node.children().iter().rev());
        }
    }
    let number_of = |id: NodeId| numbers.get(id.index()).copied().flatten();
    let mut nodes = Vec::with_capacity(order.len());
    for &id in &order {
        let Some(node) = graph.node(id) else {
            continue;
        };
        let kind = match node.kind() {
            NodeKind::Root => CommandNodeKind::Root,
            NodeKind::Literal(name) => CommandNodeKind::Literal(Cow::Borrowed(name)),
            NodeKind::Argument { name, argument } => CommandNodeKind::Argument {
                name: Cow::Borrowed(name),
                parser: argument.wire()?,
                suggestions: match node.suggests() {
                    Suggests::Type => argument.suggestion_type(),
                    Suggests::Strings(strings) => Some(SuggestionType::Literal(
                        strings.iter().map(|text| Cow::Borrowed(&**text)).collect(),
                    )),
                    Suggests::Source(_) => Some(SuggestionType::Key(ASK_SERVER)),
                },
            },
        };
        nodes.push(CommandNode {
            kind,
            children: node
                .children()
                .iter()
                .filter_map(|&child| number_of(child).map(number))
                .collect(),
            redirect: graph
                .followed_redirect(id, source)
                .and_then(number_of)
                .map(number),
            executable: node.command().is_some(),
            restricted: node.requirement().is_restricted(),
        });
    }
    Ok(PlayerTree {
        nodes,
        root: VarInt(0),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tooltip<'t> {
    Key(&'static str),
    Text(&'t Text),
}

impl From<&'static str> for Tooltip<'_> {
    fn from(key: &'static str) -> Self {
        Tooltip::Key(key)
    }
}

impl From<Tooltip<'_>> for Text {
    fn from(tooltip: Tooltip<'_>) -> Self {
        match tooltip {
            Tooltip::Key(key) => Text::translate(key, vec![]),
            Tooltip::Text(text) => text.clone(),
        }
    }
}

pub fn suggestion_reply<'b, T: Copy + Into<Tooltip<'b>>>(
    text: &str,
    list: &SuggestionList<'_, '_, T>,
) -> SuggestionReply {
    let start = utf16_position(text, list.span.start);
    let end = utf16_position(text, list.span.end);
    SuggestionReply {
        start: number(start),
        length: number(end - start),
        entries: list
            .iter()
            .take(MAX_SUGGESTIONS)
            .map(|(suggestion, tooltip)| SuggestionEntry {
                text: suggestion.chars().collect(),
                tooltip: tooltip.map(|&tooltip| Text::from(tooltip.into())),
            })
            .collect(),
    }
}
