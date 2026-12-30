use crate::node_id::NodeId;
use crate::node_kind::NodeKind;
use crate::suggests::Suggests;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Node<A, R, H> {
    pub(crate) kind: NodeKind<A>,
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) requirement: R,
    pub(crate) suggests: Suggests<H>,
    pub(crate) command: Option<H>,
    pub(crate) redirect: Option<NodeId>,
    pub(crate) modifier: Option<H>,
    pub(crate) forks: bool,
}

impl<A, R, H> Node<A, R, H> {
    pub fn kind(&self) -> &NodeKind<A> {
        &self.kind
    }

    pub fn argument(&self) -> Option<&A> {
        match &self.kind {
            NodeKind::Argument { argument, .. } => Some(argument),
            _ => None,
        }
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    pub fn requirement(&self) -> &R {
        &self.requirement
    }

    pub fn suggests(&self) -> &Suggests<H> {
        &self.suggests
    }

    pub fn command(&self) -> Option<&H> {
        self.command.as_ref()
    }

    pub fn redirect(&self) -> Option<NodeId> {
        self.redirect
    }

    pub fn modifier(&self) -> Option<&H> {
        self.modifier.as_ref()
    }

    pub fn forks(&self) -> bool {
        self.forks
    }
}

impl<A, R: Default, H> Node<A, R, H> {
    pub(crate) fn root() -> Self {
        Node {
            kind: NodeKind::Root,
            parent: None,
            children: Vec::new(),
            requirement: R::default(),
            suggests: Suggests::Type,
            command: None,
            redirect: None,
            modifier: None,
            forks: false,
        }
    }
}
