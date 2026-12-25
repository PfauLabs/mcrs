use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_resource_id::Id;

pub(crate) const LIFE_STEAL: ResourceLocation<'static> = rl!("life_steal:life_steal");
pub(crate) const THORNS: ResourceLocation<'static> = rl!("minecraft:thorns");

// The id of an enchantment is a property of the loaded registries, not a constant.
pub(crate) fn enchantment_id(
    registries: &CurrentRegistries,
    name: ResourceLocation<'static>,
) -> Option<Id<Enchantment>> {
    registries.registry::<EnchantmentFile>()?.by_name(name)
}
