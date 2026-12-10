use crate::PathScratch;
use crate::open_set::OpenSet;
use crate::targets::Targets;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::NodeId;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashMap;

pub struct SearchScratch<S> {
    pub(crate) nodes: Vec<Node>,
    pub(crate) positions: FxHashMap<BlockPos, NodeId>,
    pub(crate) paths: PathScratch<S>,
    pub(crate) collisions: FxHashMap<[u64; 6], bool>,
    pub(crate) entities: Vec<EntityCollider>,
    pub(crate) open: OpenSet,
    pub(crate) targets: Targets,
}
impl<S> Default for SearchScratch<S> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            positions: FxHashMap::default(),
            paths: PathScratch::default(),
            collisions: FxHashMap::default(),
            entities: Vec::new(),
            open: OpenSet::default(),
            targets: Targets::default(),
        }
    }
}
impl<S> SearchScratch<S> {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.positions.clear();
        self.paths.clear();
        self.collisions.clear();
        self.entities.clear();
        self.open.clear();
        self.targets.clear();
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
    pub(crate) fn at(&mut self, position: BlockPos) -> NodeId {
        *self.positions.entry(position).or_insert_with(|| {
            let id = NodeId::new(self.nodes.len());
            self.nodes.push(Node::new(position));
            id
        })
    }
}
