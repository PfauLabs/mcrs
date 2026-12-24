use crate::error::{ArgumentError, CommandSyntaxError};
use crate::vanilla_argument::{VanillaArgument, VanillaLookup, parser_key};
use core::fmt;
use mcrs_command::{ArgumentSet, ContextView};
use mcrs_command_graph::{BuildError, Graph, GraphBuilder, NodeId};
use mcrs_command_syntax::SuggestionBuilder;
use mcrs_minecraft_command::{Lookup, Source, SuggestType, identifier_matches, text_matches};
use mcrs_minecraft_command_tree::{ArgumentParser, CommandNode, CommandNodeKind, SuggestionType};
use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_keys::command_suggestion_type;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::VarInt;
use std::collections::VecDeque;

const SOUND_EVENT: ResourceLocation<'static> =
    mcrs_minecraft_resource::rl!("minecraft:sound_event");

pub type ClientGraph = Graph<ClientArgument, (), ()>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientSuggestions {
    OfType,
    AskServer,
    AvailableSounds,
    Literal(Vec<String>),
}

impl From<ResourceLocation<'_>> for ClientSuggestions {
    fn from(name: ResourceLocation<'_>) -> Self {
        if name == command_suggestion_type::AVAILABLE_SOUNDS {
            ClientSuggestions::AvailableSounds
        } else {
            ClientSuggestions::AskServer
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientArgument {
    pub grammar: Option<VanillaArgument>,
    pub suggestions: ClientSuggestions,
    pub message: bool,
}

impl ClientArgument {
    pub fn needs_server<L: Lookup>(&self, lookup: &L) -> bool {
        let Some(grammar) = self.grammar else {
            return true;
        };
        match &self.suggestions {
            ClientSuggestions::AskServer => return true,
            ClientSuggestions::Literal(_) => return false,
            ClientSuggestions::AvailableSounds => return !lookup.has_registry(SOUND_EVENT),
            ClientSuggestions::OfType => {}
        }
        grammar
            .registry()
            .is_some_and(|registry| !lookup.has_registry(registry))
    }
}

impl<L: VanillaLookup> ArgumentSet<Source<'_, L>> for ClientArgument {
    type Error = ArgumentError;

    fn check(
        &self,
        input: &str,
        start: usize,
        source: &mut Source<'_, L>,
    ) -> Result<usize, CommandSyntaxError> {
        if let Some(grammar) = &self.grammar {
            grammar.check(input, start, source)
        } else {
            Ok(input.len())
        }
    }
}

impl<L: VanillaLookup> SuggestType<L> for ClientArgument {
    fn suggest<'t>(
        &'t self,
        source: &'t Source<'_, L>,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, &'static str>,
    ) {
        match (&self.grammar, &self.suggestions) {
            (Some(grammar), ClientSuggestions::OfType) => grammar.suggest(source, context, builder),
            (Some(_), ClientSuggestions::AvailableSounds) => {
                builder.suggest_matching(source.lookup.entries(SOUND_EVENT), identifier_matches);
            }
            (Some(_), ClientSuggestions::Literal(strings)) => {
                builder.suggest_matching(strings.iter().map(String::as_str), text_matches);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TreeError {
    Index(usize),
    NotRoot,
    ChildCycle(usize),
    Unreachable(usize),
    Build(BuildError),
}

impl From<BuildError> for TreeError {
    fn from(error: BuildError) -> Self {
        TreeError::Build(error)
    }
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TreeError::Index(index) => write!(f, "node index {index} is out of range"),
            TreeError::NotRoot => f.write_str("the root index does not name a root node"),
            TreeError::ChildCycle(index) => write!(f, "the children of node {index} form a cycle"),
            TreeError::Unreachable(index) => {
                write!(
                    f,
                    "node {index} is a redirect target that no child link reaches"
                )
            }
            TreeError::Build(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for TreeError {}

fn index(value: VarInt, len: usize) -> Result<usize, TreeError> {
    usize::try_from(value.0)
        .ok()
        .filter(|&index| index < len)
        .ok_or(TreeError::Index(value.0.unsigned_abs() as usize))
}

fn argument(
    parser: &ArgumentParser<'_>,
    suggestions: ClientSuggestions,
    registries: &[ResourceLocation<'static>],
) -> ClientArgument {
    let key = parser_key(parser.id);
    let grammar = VanillaArgument::from_wire(parser, |name| {
        registries
            .iter()
            .copied()
            .find(|registry| *registry == name)
    });
    ClientArgument {
        grammar,
        suggestions: if grammar.is_some() {
            suggestions
        } else {
            ClientSuggestions::AskServer
        },
        message: key == Some(parser::MESSAGE),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visit {
    New,
    OnStack,
    Done,
}

fn check_child_cycles(nodes: &[CommandNode<'_>]) -> Result<(), TreeError> {
    let len = nodes.len();
    let mut visits = vec![Visit::New; len];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for start in 0..len {
        if visits.get(start) != Some(&Visit::New) {
            continue;
        }
        stack.push((start, 0));
        if let Some(visit) = visits.get_mut(start) {
            *visit = Visit::OnStack;
        }
        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            let child = nodes
                .get(node)
                .and_then(|entry| entry.children.get(*next))
                .copied();
            *next += 1;
            match child {
                None => {
                    if let Some(visit) = visits.get_mut(node) {
                        *visit = Visit::Done;
                    }
                    stack.pop();
                }
                Some(child) => {
                    let child = index(child, len)?;
                    match visits.get(child) {
                        Some(Visit::OnStack) => return Err(TreeError::ChildCycle(child)),
                        Some(Visit::New) => {
                            if let Some(visit) = visits.get_mut(child) {
                                *visit = Visit::OnStack;
                            }
                            stack.push((child, 0));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn client_tree(
    nodes: &[CommandNode<'_>],
    root: VarInt,
    registries: &[ResourceLocation<'static>],
) -> Result<ClientGraph, TreeError> {
    let len = nodes.len();
    let root = index(root, len)?;
    if !matches!(
        nodes.get(root).map(|node| &node.kind),
        Some(CommandNodeKind::Root)
    ) {
        return Err(TreeError::NotRoot);
    }
    check_child_cycles(nodes)?;
    let mut builder = GraphBuilder::<ClientArgument, (), ()>::new();
    let mut ids: Vec<Option<NodeId>> = vec![None; len];
    if let Some(slot) = ids.get_mut(root) {
        *slot = Some(NodeId::ROOT);
    }
    let mut queue = VecDeque::from([root]);
    while let Some(at) = queue.pop_front() {
        let (Some(node), Some(Some(parent))) = (nodes.get(at), ids.get(at).copied()) else {
            continue;
        };
        for &child in &node.children {
            let child = index(child, len)?;
            if let Some(&Some(existing)) = ids.get(child) {
                builder.link(parent, existing)?;
                continue;
            }
            let Some(entry) = nodes.get(child) else {
                return Err(TreeError::Index(child));
            };
            let id = match &entry.kind {
                CommandNodeKind::Root => return Err(TreeError::NotRoot),
                CommandNodeKind::Literal(name) => builder.literal(parent, name, ())?,
                CommandNodeKind::Argument {
                    name,
                    parser,
                    suggestions,
                } => {
                    let suggestions = match suggestions {
                        None => ClientSuggestions::OfType,
                        Some(SuggestionType::Key(name)) => ClientSuggestions::from(*name),
                        Some(SuggestionType::Literal(strings)) => ClientSuggestions::Literal(
                            strings.iter().map(ToString::to_string).collect(),
                        ),
                    };
                    builder
                        .argument(parent, name, argument(parser, suggestions, registries), ())?
                        .node()
                }
            };
            if let Some(slot) = ids.get_mut(child) {
                *slot = Some(id);
            }
            queue.push_back(child);
        }
    }
    for (at, node) in nodes.iter().enumerate() {
        let Some(Some(id)) = ids.get(at).copied() else {
            continue;
        };
        let has_command = builder
            .node(id)
            .is_some_and(|node| node.command().is_some());
        if node.executable && !has_command {
            builder.executes(id, ())?;
        }
        if let Some(target) = node.redirect {
            let target = index(target, len)?;
            let target = ids
                .get(target)
                .copied()
                .flatten()
                .ok_or(TreeError::Unreachable(target))?;
            builder.redirect(id, target, None)?;
        }
    }
    Ok(builder.freeze(&[])?)
}
