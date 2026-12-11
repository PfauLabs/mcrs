use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item::ProtoStack;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::write_wire;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::Decode;

pub(crate) fn wire_stack_of(
    stacks: &mut Stacks,
    names: &RegistryNames<'_>,
    stack: Entity,
    bytes: &mut Vec<u8>,
) -> Option<ProtoStack<Wire>> {
    stacks
        .to_value(stack)
        .and_then(|value| wire_stack(&value, names, bytes))
}

fn wire_stack(
    stack: &ItemStack,
    names: &RegistryNames<'_>,
    bytes: &mut Vec<u8>,
) -> Option<ProtoStack<Wire>> {
    bytes.clear();
    if let Err(error) = write_wire(Some(stack.as_template()), names, bytes) {
        tracing::warn!("the stack of an item entity has no wire form: {error:?}");
        return None;
    }
    ProtoStack::decode(&mut bytes.as_slice()).ok()
}
