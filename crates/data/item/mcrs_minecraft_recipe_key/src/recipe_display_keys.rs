use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum RecipeDisplayType;
    CraftingShapeless = "minecraft:crafting_shapeless",
    CraftingShaped = "minecraft:crafting_shaped",
    Furnace = "minecraft:furnace",
    Stonecutter = "minecraft:stonecutter",
    Smithing = "minecraft:smithing",
}

impl Registered for RecipeDisplayType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:recipe_display"));
}
