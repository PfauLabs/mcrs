use crate::argument_handle::ArgumentHandle;
use crate::contains::Contains;
use crate::node::Node;
use crate::node_id::NodeId;
use crate::node_kind::NodeKind;
use crate::requirement::Requirement;
use crate::usage::{Presence, UsageDepth};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Graph<A, R, H> {
    pub(crate) nodes: Vec<Node<A, R, H>>,
}

impl<A, R: Default, H> Default for Graph<A, R, H> {
    fn default() -> Self {
        Self {
            nodes: vec![Node::root()],
        }
    }
}

impl<A, R, H> Graph<A, R, H> {
    pub fn node(&self, id: NodeId) -> Option<&Node<A, R, H>> {
        self.nodes.get(id.index())
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &Node<A, R, H>)> {
        self.nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (NodeId(index as u32), node))
    }

    fn usable<S>(&self, id: NodeId, source: &S) -> bool
    where
        R: Requirement<S>,
    {
        let mut cursor = Some(id);
        while let Some(current) = cursor.filter(|&id| id != NodeId::ROOT) {
            let Some(node) = self.node(current) else {
                return false;
            };
            if !node.requirement.test(source) {
                return false;
            }
            cursor = node.parent;
        }
        true
    }

    #[must_use]
    pub fn followed_redirect<S>(&self, id: NodeId, source: &S) -> Option<NodeId>
    where
        R: Requirement<S>,
    {
        self.node(id)?
            .redirect
            .filter(|&target| self.usable(target, source))
    }

    pub fn argument<T>(&self, handle: ArgumentHandle<T>) -> Option<&T>
    where
        A: Contains<T>,
    {
        self.node(handle.node())?.argument()?.get()
    }

    pub fn write_usage_text(&self, node: NodeId, out: &mut String) {
        match self.node(node).map(Node::kind) {
            Some(NodeKind::Literal(name)) => out.push_str(name),
            Some(NodeKind::Argument { name, .. }) => {
                out.push('<');
                out.push_str(name);
                out.push('>');
            }
            Some(NodeKind::Root) | None => {}
        }
    }

    pub fn short_usage<S>(
        &self,
        id: NodeId,
        source: &S,
        presence: Presence,
        depth: UsageDepth,
        out: &mut String,
    ) -> bool
    where
        R: Requirement<S>,
    {
        let Some(node) = self.node(id).filter(|node| node.requirement().test(source)) else {
            return false;
        };
        let optional = presence == Presence::Optional;
        if optional {
            out.push('[');
        }
        self.write_usage_text(id, out);
        if optional {
            out.push(']');
        }
        if depth == UsageDepth::Node {
            return true;
        }
        if let Some(target) = node.redirect() {
            out.push(' ');
            if target == NodeId::ROOT {
                out.push_str("...");
            } else {
                out.push_str("-> ");
                self.write_usage_text(target, out);
            }
            return true;
        }
        let child_optional = node.command().is_some();
        let child_presence = if child_optional {
            Presence::Optional
        } else {
            Presence::Required
        };
        let usable = |&child: &NodeId| {
            self.node(child)
                .is_some_and(|child| child.requirement().test(source))
        };
        let mut children = node.children().iter().copied().filter(usable);
        let (Some(first), second) = (children.next(), children.next()) else {
            return true;
        };
        let mark = out.len();
        out.push(' ');
        let Some(second) = second else {
            let child_depth = if child_optional {
                UsageDepth::Node
            } else {
                UsageDepth::Children
            };
            if !self.short_usage(first, source, child_presence, child_depth, out) {
                out.truncate(mark);
            }
            return true;
        };
        let first_start = out.len();
        if child_optional {
            out.push('[');
        }
        let text_start = out.len();
        self.short_usage(first, source, child_presence, UsageDepth::Node, out);
        let first_end = out.len();
        let mut same = true;
        for child in core::iter::once(second).chain(children) {
            let start = out.len();
            self.short_usage(child, source, child_presence, UsageDepth::Node, out);
            same &= out.get(start..) == out.get(text_start..first_end);
            out.truncate(start);
        }
        if same {
            if child_optional {
                out.push(']');
            }
            return true;
        }
        out.truncate(first_start);
        out.push(if child_optional { '[' } else { '(' });
        for (index, child) in node.children().iter().copied().filter(usable).enumerate() {
            if index > 0 {
                out.push('|');
            }
            self.write_usage_text(child, out);
        }
        out.push(if child_optional { ']' } else { ')' });
        true
    }
}
