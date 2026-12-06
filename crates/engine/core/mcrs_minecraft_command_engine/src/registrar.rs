use crate::command_set::CommandSet;
use crate::handlers::HandlerKey;
use mcrs_command_graph::{ArgumentHandle, BuildError, ForkMode, GraphBuilder, NodeId};
use mcrs_minecraft_command::PermissionCheck;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handler {
    pub(crate) key: HandlerKey,
    pub(crate) branch: u16,
    pub(crate) world: HandlerWorld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandlerWorld {
    SourceDimension,
    Any,
}

pub(crate) type Builder<S> = GraphBuilder<<S as CommandSet>::Argument, PermissionCheck, Handler>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TablesUsed {
    Run,
    Modify,
    Both,
}

impl TablesUsed {
    pub(crate) fn runs(self) -> bool {
        matches!(self, Self::Run | Self::Both)
    }

    pub(crate) fn modifies(self) -> bool {
        matches!(self, Self::Modify | Self::Both)
    }

    fn with(self, table: Table) -> Self {
        if self == Self::from(table) {
            self
        } else {
            Self::Both
        }
    }
}

impl From<Table> for TablesUsed {
    fn from(table: Table) -> Self {
        match table {
            Table::Run => Self::Run,
            Table::Modify => Self::Modify,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BranchUse<B> {
    pub(crate) branch: B,
    pub(crate) tables: TablesUsed,
}

pub struct CommandRegistrar<'a, S: CommandSet, B> {
    pub(crate) builder: &'a mut Builder<S>,
    pub(crate) key: HandlerKey,
    pub(crate) branches: Vec<BranchUse<B>>,
    pub(crate) overflowed: bool,
}

impl<'a, S: CommandSet, B: Copy + PartialEq> CommandRegistrar<'a, S, B> {
    pub fn literal<'r>(
        &'r mut self,
        parent: NodeId,
        name: &'r str,
    ) -> NodeRef<'r, 'a, S, B, LiteralNode> {
        NodeRef::new(self, parent, name, LiteralNode)
    }

    pub fn arg<'r, T: Into<S::Argument>>(
        &'r mut self,
        parent: NodeId,
        name: &'r str,
        argument: T,
    ) -> NodeRef<'r, 'a, S, B, ArgumentNode<T>> {
        NodeRef::new(self, parent, name, ArgumentNode(argument))
    }

    fn handler(&mut self, branch: B, table: Table, world: HandlerWorld) -> Option<Handler> {
        let index = if let Some(index) = self
            .branches
            .iter()
            .position(|known| known.branch == branch)
        {
            index
        } else {
            self.branches.push(BranchUse {
                branch,
                tables: table.into(),
            });
            self.branches.len() - 1
        };
        let Ok(slot) = u16::try_from(index) else {
            self.overflowed = true;
            return None;
        };
        let used = self.branches.get_mut(index)?;
        used.tables = used.tables.with(table);
        Some(Handler {
            key: self.key,
            branch: slot,
            world,
        })
    }
}

#[derive(Clone, Copy)]
enum Table {
    Run,
    Modify,
}

#[derive(Clone, Copy)]
struct Modifier<B> {
    branch: B,
    mode: ForkMode,
}

pub struct LiteralNode;

pub struct ArgumentNode<T>(T);

pub trait Placement<S: CommandSet> {
    type Handle: Copy;

    fn add(
        self,
        builder: &mut GraphBuilder<S::Argument, PermissionCheck, Handler>,
        parent: NodeId,
        name: &str,
        check: PermissionCheck,
    ) -> Result<Self::Handle, BuildError>;

    fn node(handle: Self::Handle) -> NodeId;
}

impl<S: CommandSet> Placement<S> for LiteralNode {
    type Handle = NodeId;

    fn add(
        self,
        builder: &mut GraphBuilder<S::Argument, PermissionCheck, Handler>,
        parent: NodeId,
        name: &str,
        check: PermissionCheck,
    ) -> Result<NodeId, BuildError> {
        builder.literal(parent, name, check)
    }

    fn node(handle: NodeId) -> NodeId {
        handle
    }
}

impl<S: CommandSet, T: Into<S::Argument>> Placement<S> for ArgumentNode<T> {
    type Handle = ArgumentHandle<T>;

    fn add(
        self,
        builder: &mut GraphBuilder<S::Argument, PermissionCheck, Handler>,
        parent: NodeId,
        name: &str,
        check: PermissionCheck,
    ) -> Result<ArgumentHandle<T>, BuildError> {
        builder.argument(parent, name, self.0, check)
    }

    fn node(handle: ArgumentHandle<T>) -> NodeId {
        handle.node()
    }
}

#[must_use]
pub struct NodeRef<'r, 'a, S: CommandSet, B, P> {
    registrar: &'r mut CommandRegistrar<'a, S, B>,
    parent: NodeId,
    name: &'r str,
    placement: P,
    check: PermissionCheck,
    branch: Option<B>,
    redirect: Option<NodeId>,
    modifier: Option<Modifier<B>>,
    world: HandlerWorld,
}

impl<'r, 'a, S: CommandSet, B: Copy + PartialEq, P: Placement<S>> NodeRef<'r, 'a, S, B, P> {
    fn new(
        registrar: &'r mut CommandRegistrar<'a, S, B>,
        parent: NodeId,
        name: &'r str,
        placement: P,
    ) -> Self {
        Self {
            registrar,
            parent,
            name,
            placement,
            check: PermissionCheck::AlwaysPass,
            branch: None,
            redirect: None,
            modifier: None,
            world: HandlerWorld::SourceDimension,
        }
    }

    pub fn requires(mut self, check: PermissionCheck) -> Self {
        self.check = check;
        self
    }

    pub fn runs(mut self, branch: B) -> Self {
        self.branch = Some(branch);
        self
    }

    pub fn redirect(mut self, target: NodeId) -> Self {
        self.redirect = Some(target);
        self
    }

    pub fn modify(mut self, target: NodeId, branch: B) -> Self {
        self.redirect = Some(target);
        self.modifier = Some(Modifier {
            branch,
            mode: ForkMode::Single,
        });
        self
    }

    pub fn fork(mut self, target: NodeId, branch: B) -> Self {
        self.redirect = Some(target);
        self.modifier = Some(Modifier {
            branch,
            mode: ForkMode::Fork,
        });
        self
    }

    pub fn in_any_world(mut self) -> Self {
        self.world = HandlerWorld::Any;
        self
    }

    pub fn id(self) -> Result<P::Handle, BuildError> {
        let registrar = self.registrar;
        let builder = &mut *registrar.builder;
        let handle = self
            .placement
            .add(builder, self.parent, self.name, self.check)?;
        let node = P::node(handle);
        if let Some(branch) = self.branch {
            let handler = registrar
                .handler(branch, Table::Run, self.world)
                .ok_or(BuildError::TooManyNodes)?;
            registrar.builder.executes(node, handler)?;
        }
        if let Some(target) = self.redirect {
            let modifier = match self.modifier {
                Some(Modifier { branch, mode }) => Some((
                    registrar
                        .handler(branch, Table::Modify, self.world)
                        .ok_or(BuildError::TooManyNodes)?,
                    mode,
                )),
                None => None,
            };
            registrar.builder.redirect(node, target, modifier)?;
        }
        Ok(handle)
    }
}
