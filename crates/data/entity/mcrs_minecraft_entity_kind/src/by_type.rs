use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

pub(crate) const fn by_type<T: Copy>(column: &[T], entity_type: EntityType) -> Option<T> {
    match column.split_at_checked(entity_type.id().number() as usize) {
        Some((_, [value, ..])) => Some(*value),
        _ => None,
    }
}
