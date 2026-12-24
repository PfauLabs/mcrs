use crate::argument_handle::ArgumentHandle;
use crate::build_error::BuildError;
use crate::graph::Graph;
use crate::node::Node;
use crate::node_id::NodeId;
use crate::node_kind::NodeKind;
use crate::suggests::Suggests;
use alloc::vec;
use alloc::vec::Vec;
use core::marker::PhantomData;

#[derive(Clone, Debug)]
pub struct GraphBuilder<A, R, H> {
    nodes: Vec<Node<A, R, H>>,
}

impl<A: PartialEq, R: PartialEq + Default, H> Default for GraphBuilder<A, R, H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: PartialEq, R: PartialEq + Default, H> GraphBuilder<A, R, H> {
    pub fn new() -> Self {
        Self {
            nodes: vec![Node::root()],
        }
    }

    pub fn literal(
        &mut self,
        parent: NodeId,
        name: &str,
        requirement: R,
    ) -> Result<NodeId, BuildError> {
        self.add(parent, NodeKind::Literal(name.into()), requirement)
    }

    pub fn argument<T>(
        &mut self,
        parent: NodeId,
        name: &str,
        argument: T,
        requirement: R,
    ) -> Result<ArgumentHandle<T>, BuildError>
    where
        T: Into<A>,
    {
        let node = self.add(
            parent,
            NodeKind::Argument {
                name: name.into(),
                argument: argument.into(),
            },
            requirement,
        )?;
        Ok(ArgumentHandle {
            node,
            argument: PhantomData,
        })
    }

    pub fn executes(&mut self, node: NodeId, command: H) -> Result<(), BuildError> {
        let entry = self.node_mut(node)?;
        if entry.command.is_some() {
            return Err(BuildError::CommandConflict(node));
        }
        entry.command = Some(command);
        Ok(())
    }

    pub fn suggests(&mut self, node: NodeId, suggests: Suggests<H>) -> Result<(), BuildError> {
        let entry = self.node_mut(node)?;
        if !matches!(entry.suggests, Suggests::Type) {
            return Err(BuildError::SuggestionConflict(node));
        }
        entry.suggests = suggests;
        Ok(())
    }

    pub fn update_handlers(
        &mut self,
        node: NodeId,
        update: impl FnMut(&mut H),
    ) -> Result<(), BuildError> {
        let entry = self.node_mut(node)?;
        entry
            .command
            .iter_mut()
            .chain(&mut entry.modifier)
            .for_each(update);
        Ok(())
    }

    pub fn node(&self, id: NodeId) -> Option<&Node<A, R, H>> {
        self.nodes.get(id.index())
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn require(&mut self, node: NodeId, requirement: R) -> Result<(), BuildError> {
        let entry = self.node_mut(node)?;
        if entry.requirement == R::default() {
            entry.requirement = requirement;
        } else if entry.requirement != requirement {
            let parent = entry.parent.unwrap_or(NodeId::ROOT);
            return Err(BuildError::Conflict {
                parent,
                existing: node,
            });
        }
        Ok(())
    }

    pub fn check_lines(&self, reads_rest: impl Fn(&A) -> bool) -> Vec<BuildError> {
        let mut errors = Vec::new();
        for (id, node) in self.entries() {
            match &node.kind {
                NodeKind::Literal(name) if name.is_empty() || name.contains(' ') => {
                    errors.push(BuildError::InvalidLiteral(id));
                }
                NodeKind::Argument { argument, .. }
                    if !node.children.is_empty() && reads_rest(argument) =>
                {
                    errors.push(BuildError::ChildOfGreedy(id));
                }
                _ => {}
            }
            let above = node.redirect.into_iter().flat_map(|to| self.path_up(to));
            let skipped = above.filter(|&above| {
                self.node(above).and_then(Node::argument).is_some()
                    && !self.path_up(id).any(|own| own == above)
            });
            errors
                .extend(skipped.map(|argument| BuildError::SkippedArgument { node: id, argument }));
        }
        errors
    }

    pub fn check_redirects(&self) -> Vec<BuildError> {
        self.entries()
            .flat_map(|(id, node)| {
                let line = self.check_redirect_line(id).err();
                let siblings = self.has_redirect_sibling(node);
                line.into_iter()
                    .chain(siblings.then_some(BuildError::RedirectSibling(id)))
            })
            .collect()
    }

    fn check_redirect_line(&self, id: NodeId) -> Result<(), BuildError> {
        let mut cursor = id;
        for _ in 0..=self.nodes.len() {
            let node = self.node(cursor).ok_or(BuildError::UnknownNode(cursor))?;
            match node.redirect {
                Some(target) => cursor = target,
                None => return Ok(()),
            }
        }
        Err(BuildError::RedirectCycle(id))
    }

    fn has_redirect_sibling(&self, node: &Node<A, R, H>) -> bool {
        let arguments = || {
            let children = node.children.iter().filter_map(|&child| self.node(child));
            children.filter(|child| child.argument().is_some())
        };
        arguments().count() > 1 && arguments().any(|child| child.redirect.is_some())
    }

    fn entries(&self) -> impl Iterator<Item = (NodeId, &Node<A, R, H>)> {
        (0..).map(NodeId).zip(&self.nodes)
    }

    pub fn check_reached(&self, argument: NodeId, node: NodeId) -> Result<(), BuildError> {
        let mut open = vec![argument];
        let mut seen = vec![false; self.nodes.len()];
        while let Some(id) = open.pop() {
            if id == node {
                return Ok(());
            }
            let Some(seen) = seen.get_mut(id.index()) else {
                continue;
            };
            if id == NodeId::ROOT || core::mem::replace(seen, true) {
                continue;
            }
            if let Some(entry) = self.node(id) {
                open.extend(&entry.children);
                open.extend(entry.redirect);
            }
        }
        Err(BuildError::UnreachedArgument { node, argument })
    }

    fn path_up(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        core::iter::successors(Some(node), |&id| self.node(id)?.parent)
    }

    pub fn redirect(
        &mut self,
        node: NodeId,
        target: NodeId,
        modifier: Option<(H, ForkMode)>,
    ) -> Result<(), BuildError> {
        if self.nodes.get(target.index()).is_none() {
            return Err(BuildError::UnknownNode(target));
        }
        let entry = self.node_mut(node)?;
        if !entry.children.is_empty() {
            return Err(BuildError::RedirectWithChildren(node));
        }
        if entry.redirect.is_some_and(|existing| {
            existing != target || entry.modifier.is_some() || modifier.is_some()
        }) {
            return Err(BuildError::RedirectConflict(node));
        }
        entry.redirect = Some(target);
        if let Some((modifier, mode)) = modifier {
            entry.modifier = Some(modifier);
            entry.forks = mode == ForkMode::Fork;
        }
        Ok(())
    }

    pub fn freeze(mut self, root_order: &[&str]) -> Result<Graph<A, R, H>, BuildError> {
        self.order_root(root_order)?;
        if let Some(&error) = self.check_redirects().first() {
            return Err(error);
        }
        Ok(Graph { nodes: self.nodes })
    }

    pub fn link(&mut self, parent: NodeId, child: NodeId) -> Result<(), BuildError> {
        let child_node = self
            .nodes
            .get(child.index())
            .ok_or(BuildError::UnknownNode(child))?;
        if let Some((existing, _)) = self.child_named(parent, child_node.kind.name())? {
            return if existing == child {
                Ok(())
            } else {
                Err(BuildError::Conflict { parent, existing })
            };
        }
        self.node_mut(parent)?.children.push(child);
        Ok(())
    }

    fn child_named(
        &self,
        parent: NodeId,
        name: &str,
    ) -> Result<Option<(NodeId, &Node<A, R, H>)>, BuildError> {
        let parent_node = self
            .nodes
            .get(parent.index())
            .ok_or(BuildError::UnknownNode(parent))?;
        if parent_node.redirect.is_some() {
            return Err(BuildError::RedirectWithChildren(parent));
        }
        Ok(parent_node.children.iter().find_map(|&child| {
            let node = self.nodes.get(child.index())?;
            (node.kind.name() == name).then_some((child, node))
        }))
    }

    fn order_root(&mut self, names: &[&str]) -> Result<(), BuildError> {
        let mut children = core::mem::take(&mut self.node_mut(NodeId::ROOT)?.children);
        children.sort_by_key(|child| {
            self.nodes
                .get(child.index())
                .and_then(|child| names.iter().position(|&name| name == child.kind.name()))
                .unwrap_or(names.len())
        });
        self.node_mut(NodeId::ROOT)?.children = children;
        Ok(())
    }

    fn node_mut(&mut self, node: NodeId) -> Result<&mut Node<A, R, H>, BuildError> {
        self.nodes
            .get_mut(node.index())
            .ok_or(BuildError::UnknownNode(node))
    }

    fn add(
        &mut self,
        parent: NodeId,
        kind: NodeKind<A>,
        requirement: R,
    ) -> Result<NodeId, BuildError> {
        let existing = self.child_named(parent, kind.name())?;
        if let Some((existing, node)) = existing {
            return if node.kind == kind && node.requirement == requirement {
                Ok(existing)
            } else {
                Err(BuildError::Conflict { parent, existing })
            };
        }
        let id = NodeId(u32::try_from(self.nodes.len()).map_err(|_| BuildError::TooManyNodes)?);
        self.nodes.push(Node {
            kind,
            parent: Some(parent),
            children: Vec::new(),
            requirement,
            suggests: Suggests::Type,
            command: None,
            redirect: None,
            modifier: None,
            forks: false,
        });
        self.node_mut(parent)?.children.push(id);
        Ok(id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForkMode {
    #[default]
    Single,
    Fork,
}
