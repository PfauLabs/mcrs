use mcrs_minecraft_item::ProtoStack;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::Encode;

use mcrs_minecraft_item_registries::registry_names::RegistryNames;

pub fn read_packet_stack(
    stack: &ProtoStack<Wire>,
    names: &RegistryNames<'_>,
    bytes: &mut Vec<u8>,
) -> Result<Option<ItemStack>, WireError> {
    bytes.clear();
    stack
        .encode(&mut *bytes)
        .map_err(|_| WireError::Malformed)?;
    let template = read_wire(&mut bytes.as_slice(), names)?;
    Ok(template.map(|template| ItemStack::normalize(template, names)))
}
