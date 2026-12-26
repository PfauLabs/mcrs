use crate::PathScratch;
use crate::open_set::OpenSet;
use crate::targets::Targets;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::NodeId;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashMap;

#[derive(Default)]
pub struct SearchScratch {
    pub(crate) nodes: Vec<Node>,
    pub(crate) positions: FxHashMap<BlockPos, NodeId>,
    pub(crate) paths: PathScratch,
    pub(crate) collisions: FxHashMap<[u64; 6], bool>,
    pub(crate) entities: Vec<EntityCollider>,
    pub(crate) open: OpenSet,
    pub(crate) targets: Targets,
    pub(crate) start: Option<NodeId>,
    pub(crate) reached: Option<NodeId>,
}
impl SearchScratch {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.positions.clear();
        self.paths.clear();
        self.collisions.clear();
        self.entities.clear();
        self.open.clear();
        self.targets.clear();
        self.start = None;
        self.reached = None;
    }
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id.index())
    }
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn open_nodes(&self) -> impl Iterator<Item = &Node> {
        self.open.ids().iter().filter_map(|&id| self.node(id))
    }
    pub fn expanded_nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().enumerate().filter_map(|(index, node)| {
            let id = Some(NodeId::new(index));
            let is_popped = node.closed
                && node.heap_index.is_none()
                && (node.previous.is_some() || id == self.start);
            (is_popped && id != self.reached).then_some(node)
        })
    }
    pub(crate) fn at(&mut self, position: BlockPos) -> NodeId {
        *self.positions.entry(position).or_insert_with(|| {
            let id = NodeId::new(self.nodes.len());
            self.nodes.push(Node::new(position));
            id
        })
    }
}
