use crate::ask::TextForm;
use crate::handlers::HandlerKey;
use crate::registrar::{Builder, CommandRegistrar, Modifiers, Registration, RegistrationError};
use bevy_ecs::resource::Resource;
use mcrs_command_graph::{BuildError, GraphBuilder, NodeId, NodeKind};
use mcrs_minecraft_command::{PermissionCheck, WireArgument};
use mcrs_minecraft_command_context::{CommandSet, Handler, HandlerWorld, NodeArgument, SetGraph};
use std::fmt;
use std::mem;
use std::panic::Location;

type Caller = &'static Location<'static>;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TreeFault {
    #[error(transparent)]
    Tree(#[from] BuildError),
    #[error("the argument cannot read its suggestion {0:?}")]
    Suggestion(Box<str>),
    #[error("the parameter of the argument type {0} writes to the world")]
    WritingParam(&'static str),
    #[error("the command tree holds as many handlers as a handler key can count")]
    TooManyHandlers,
}

pub(crate) fn write_suggestions(
    form: TextForm,
    texts: impl IntoIterator<Item = impl AsRef<str>>,
    faults: &mut Vec<TreeFault>,
) -> Box<[Box<str>]> {
    let mut written = Vec::new();
    for text in texts {
        let text = text.as_ref();
        match form.write(text) {
            Some(text) => written.push(text.into()),
            None => faults.push(TreeFault::Suggestion(text.into())),
        }
    }
    written.into()
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandTreeError {
    pub fault: TreeFault,
    pub path: String,
    pub argument: Option<String>,
    pub caller: Caller,
    pub owner: Option<Caller>,
}

impl fmt::Display for CommandTreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: `{}`: {}", self.caller, self.path, self.fault)?;
        if let Some(argument) = &self.argument {
            write!(f, "; the argument is `{argument}`")?;
        }
        match self.owner {
            Some(owner) if owner != self.caller => write!(f, "; {owner} added the node"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for CommandTreeError {}

struct Alias {
    name: Box<str>,
    node: NodeId,
    caller: Caller,
}

struct Promise {
    argument: NodeId,
    node: NodeId,
    caller: Caller,
}

#[derive(Resource)]
pub struct CommandTreeBuilder<S: CommandSet> {
    builder: Builder<S>,
    next: u16,
    owners: Vec<Caller>,
    aliases: Vec<Alias>,
    promises: Vec<Promise>,
    any_world: Vec<NodeId>,
    errors: Vec<CommandTreeError>,
}

impl<S: CommandSet> Default for CommandTreeBuilder<S> {
    #[track_caller]
    fn default() -> Self {
        Self {
            builder: GraphBuilder::new(),
            next: 0,
            owners: vec![Location::caller()],
            aliases: Vec::new(),
            promises: Vec::new(),
            any_world: Vec::new(),
            errors: Vec::new(),
        }
    }
}

impl<S: CommandSet> CommandTreeBuilder<S> {
    pub fn freeze(mut self) -> Result<SetGraph<S>, Vec<CommandTreeError>> {
        for node in mem::take(&mut self.any_world) {
            let updated = self.builder.update_handlers(node, |handler| {
                *handler = Handler::new(handler.command(), handler.branch(), HandlerWorld::Any);
            });
            self.keep(updated, self.owner(node));
        }
        for Alias { name, node, caller } in mem::take(&mut self.aliases) {
            let added = self.add_alias(&name, node);
            self.own_new_nodes(caller);
            self.keep(added, caller);
        }
        for promise in mem::take(&mut self.promises) {
            let reached = self.builder.check_reached(promise.argument, promise.node);
            self.keep(reached, promise.caller);
        }
        let mut errors = self.builder.check_lines(WireArgument::reads_rest);
        errors.extend(self.builder.check_redirects());
        for error in errors {
            let caller = self.owner(self.blamed(error));
            self.fail(error, caller);
        }
        if !self.errors.is_empty() {
            return Err(self.errors);
        }
        let caller = self.owner(NodeId::ROOT);
        self.builder.freeze(S::ROOT_ORDER).map_err(|error| {
            vec![CommandTreeError {
                fault: error.into(),
                path: "/".to_owned(),
                argument: None,
                caller,
                owner: None,
            }]
        })
    }

    pub(crate) fn register<B: Copy + PartialEq, C>(
        &mut self,
        caller: Caller,
        modifiers: Modifiers,
        build: impl FnOnce(&mut CommandRegistrar<'_, S, B>) -> Result<C, BuildError>,
    ) -> Result<Option<Registration<B, C>>, RegistrationError> {
        let key = HandlerKey(self.next);
        let next = self
            .next
            .checked_add(1)
            .ok_or(RegistrationError::TooManyCommands)?;
        let before = self.builder.clone();
        let mut registrar = CommandRegistrar::new(&mut self.builder, key);
        let built = build(&mut registrar);
        match registrar.finish(modifiers, built) {
            Ok(registration) => {
                self.next = next;
                self.own_new_nodes(caller);
                Ok(registration)
            }
            Err(error) => {
                self.builder = before;
                Err(error)
            }
        }
    }

    pub(crate) fn next_key(&mut self, node: NodeId, caller: Caller) -> Option<HandlerKey> {
        let key = HandlerKey(self.next);
        let Some(next) = self.next.checked_add(1) else {
            self.fault(TreeFault::TooManyHandlers, node, caller);
            return None;
        };
        self.next = next;
        Some(key)
    }

    pub(crate) fn alias(&mut self, name: &str, node: NodeId, caller: Caller) {
        self.aliases.push(Alias {
            name: name.into(),
            node,
            caller,
        });
    }

    pub(crate) fn promise(&mut self, argument: NodeId, node: NodeId, caller: Caller) {
        self.promises.push(Promise {
            argument,
            node,
            caller,
        });
    }

    pub(crate) fn run_in_any_world(&mut self, node: NodeId) {
        self.any_world.push(node);
    }

    pub(crate) fn add_child(
        &mut self,
        parent: NodeId,
        name: &str,
        caller: Caller,
        add: impl FnOnce(&mut Builder<S>, PermissionCheck) -> Result<NodeId, BuildError>,
    ) -> Option<NodeId> {
        let check = self
            .child(parent, name)
            .and_then(|child| self.builder.node(child))
            .map_or(PermissionCheck::AlwaysPass, |child| *child.requirement());
        let added = add(&mut self.builder, check);
        self.own_new_nodes(caller);
        self.keep(added, caller)
    }

    pub(crate) fn edit(
        &mut self,
        caller: Caller,
        edit: impl FnOnce(&mut Builder<S>) -> Result<(), BuildError>,
    ) {
        let edited = edit(&mut self.builder);
        self.keep(edited, caller);
    }

    pub(crate) fn argument(&self, node: NodeId) -> Option<&NodeArgument<S>> {
        self.builder.node(node)?.argument()
    }

    fn own_new_nodes(&mut self, caller: Caller) {
        self.owners.resize(self.builder.node_count(), caller);
    }

    fn keep<T>(&mut self, result: Result<T, BuildError>, caller: Caller) -> Option<T> {
        result.map_err(|error| self.fail(error, caller)).ok()
    }

    pub(crate) fn fault(&mut self, fault: TreeFault, node: NodeId, caller: Caller) {
        self.errors.push(CommandTreeError {
            fault,
            path: self.path(node),
            argument: None,
            caller,
            owner: self.owners.get(node.index()).copied(),
        });
    }

    fn child(&self, parent: NodeId, name: &str) -> Option<NodeId> {
        let children = self.builder.node(parent)?.children();
        children.iter().copied().find(|&child| {
            let child = self.builder.node(child);
            child.is_some_and(|child| child.kind().name() == name)
        })
    }

    fn add_alias(&mut self, name: &str, node: NodeId) -> Result<(), BuildError> {
        if let Some(existing) = self.child(NodeId::ROOT, name) {
            let same = self
                .builder
                .node(existing)
                .is_some_and(|existing| existing.redirect() == Some(node));
            let parent = NodeId::ROOT;
            return if same {
                Ok(())
            } else {
                Err(BuildError::Conflict { parent, existing })
            };
        }
        let requirement = self.requirement_of_path(node);
        let command = self.builder.node(node).and_then(|node| node.command());
        let command = command.copied();
        let alias = self.builder.literal(NodeId::ROOT, name, requirement)?;
        self.builder.redirect(alias, node, None)?;
        command.map_or(Ok(()), |command| self.builder.executes(alias, command))
    }

    fn requirement_of_path(&self, node: NodeId) -> PermissionCheck {
        self.path_up(node)
            .filter_map(|node| Some(*self.builder.node(node)?.requirement()))
            .fold(PermissionCheck::AlwaysPass, |a, b| match (a, b) {
                (PermissionCheck::Require(a), PermissionCheck::Require(b)) => {
                    PermissionCheck::Require(a.max(b))
                }
                (PermissionCheck::AlwaysPass, check) | (check, PermissionCheck::AlwaysPass) => {
                    check
                }
            })
    }

    fn path_up(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(node), |&node| self.builder.node(node)?.parent())
    }

    fn path(&self, node: NodeId) -> String {
        let mut names: Vec<_> = self
            .path_up(node)
            .filter_map(|node| match self.builder.node(node)?.kind() {
                NodeKind::Root => None,
                NodeKind::Literal(name) => Some(name.to_string()),
                NodeKind::Argument { name, .. } => Some(format!("<{name}>")),
            })
            .collect();
        names.reverse();
        format!("/{}", names.join(" "))
    }

    fn owner(&self, node: NodeId) -> Caller {
        self.owners
            .get(node.index())
            .copied()
            .unwrap_or(Location::caller())
    }

    fn blamed(&self, error: BuildError) -> NodeId {
        let node = named_node(error);
        match error {
            BuildError::ChildOfGreedy(_) => self
                .builder
                .node(node)
                .and_then(|node| node.children().first().copied())
                .unwrap_or(node),
            _ => node,
        }
    }

    fn fail(&mut self, error: BuildError, caller: Caller) {
        let argument = match error {
            BuildError::SkippedArgument { argument, .. }
            | BuildError::UnreachedArgument { argument, .. } => Some(self.path(argument)),
            _ => None,
        };
        let node = named_node(error);
        self.errors.push(CommandTreeError {
            fault: error.into(),
            path: self.path(node),
            argument,
            caller,
            owner: self.owners.get(node.index()).copied(),
        });
    }
}

fn named_node(error: BuildError) -> NodeId {
    match error {
        BuildError::Conflict { existing, .. } => existing,
        BuildError::UnknownNode(node)
        | BuildError::RedirectConflict(node)
        | BuildError::RedirectWithChildren(node)
        | BuildError::RedirectCycle(node)
        | BuildError::RedirectSibling(node)
        | BuildError::CommandConflict(node)
        | BuildError::SuggestionConflict(node)
        | BuildError::InvalidLiteral(node)
        | BuildError::ChildOfGreedy(node)
        | BuildError::SkippedArgument { node, .. }
        | BuildError::UnreachedArgument { node, .. } => node,
        _ => NodeId::ROOT,
    }
}
