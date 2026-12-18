use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum RecipeBookCategory;
    CraftingBuildingBlocks = "minecraft:crafting_building_blocks",
    CraftingRedstone = "minecraft:crafting_redstone",
    CraftingEquipment = "minecraft:crafting_equipment",
    CraftingMisc = "minecraft:crafting_misc",
    FurnaceFood = "minecraft:furnace_food",
    FurnaceBlocks = "minecraft:furnace_blocks",
    FurnaceMisc = "minecraft:furnace_misc",
    BlastFurnaceBlocks = "minecraft:blast_furnace_blocks",
    BlastFurnaceMisc = "minecraft:blast_furnace_misc",
    SmokerFood = "minecraft:smoker_food",
    Stonecutter = "minecraft:stonecutter",
    Smithing = "minecraft:smithing",
    Campfire = "minecraft:campfire",
}

impl Registered for RecipeBookCategory {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:recipe_book_category"));
}
