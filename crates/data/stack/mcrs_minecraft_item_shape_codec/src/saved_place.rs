use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedPlace {
    Lock,
    Predicate,
}

impl SavedPlace {
    #[must_use]
    pub fn of(input: ShapeTable<'_>, walk: ShapeTable<'_>, node: NodeId) -> Option<(Self, NodeId)> {
        if input.root_node(ITEM_PREDICATE_ROOT) == Some(node) {
            return Some((Self::Lock, walk.root_node(ITEM_PREDICATE_ROOT)?));
        }
        let count = u16::try_from(input.predicate_count()).ok()?;
        let predicate = (0..count).find(|at| input.predicate_root(*at) == Some(node))?;
        Some((Self::Predicate, walk.predicate_root(predicate)?))
    }
}
