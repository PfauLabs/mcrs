use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack_wire::WireStack;

pub(crate) fn wire_stack_of(
    stacks: &mut Stacks,
    names: &RegistryNames<'_>,
    stack: Entity,
    bytes: &mut Vec<u8>,
) -> Option<WireStack> {
    let value = stacks.to_value(stack)?;
    WireStack::write_into(Some(value.as_template()), names, bytes)
        .inspect_err(|error| {
            tracing::warn!("the stack of an item entity has no wire form: {error:?}");
        })
        .ok()
}
