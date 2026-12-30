use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;

#[must_use]
pub fn saved_root(input: ShapeTable<'_>, walk: ShapeTable<'_>, node: NodeId) -> Option<NodeId> {
    if input.root_node(ITEM_PREDICATE_ROOT) == Some(node) {
        return walk.root_node(ITEM_PREDICATE_ROOT);
    }
    let count = u16::try_from(input.predicate_count()).ok()?;
    let predicate = (0..count).find(|at| input.predicate_root(*at) == Some(node))?;
    walk.predicate_root(predicate)
}
