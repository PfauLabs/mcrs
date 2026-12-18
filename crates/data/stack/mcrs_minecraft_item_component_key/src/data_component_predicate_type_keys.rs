use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum DataComponentPredicateType;
    Damage = "minecraft:damage",
    Enchantments = "minecraft:enchantments",
    StoredEnchantments = "minecraft:stored_enchantments",
    PotionContents = "minecraft:potion_contents",
    CustomData = "minecraft:custom_data",
    Container = "minecraft:container",
    BundleContents = "minecraft:bundle_contents",
    FireworkExplosion = "minecraft:firework_explosion",
    Fireworks = "minecraft:fireworks",
    WritableBookContent = "minecraft:writable_book_content",
    WrittenBookContent = "minecraft:written_book_content",
    AttributeModifiers = "minecraft:attribute_modifiers",
    Trim = "minecraft:trim",
    JukeboxPlayable = "minecraft:jukebox_playable",
    VillagerVariant = "minecraft:villager/variant",
}

impl Registered for DataComponentPredicateType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:data_component_predicate_type"));
}
