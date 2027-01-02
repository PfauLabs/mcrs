use mcrs_minecraft_attribute_key::{AttributeModifier, ModifierOperation};
use mcrs_minecraft_client_ticks::Attribute;
use mcrs_minecraft_resource::ResourceLocation;

pub fn parsed_modifiers(
    attribute: &Attribute,
) -> impl Iterator<Item = AttributeModifier<'_>> + Clone {
    attribute.modifiers.iter().filter_map(|modifier| {
        Some(AttributeModifier {
            id: ResourceLocation::read(&modifier.id).ok()?,
            amount: modifier.amount,
            operation: ModifierOperation::try_from(modifier.operation).ok()?,
        })
    })
}
