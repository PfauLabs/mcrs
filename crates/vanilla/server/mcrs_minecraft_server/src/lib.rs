mod entity_motion;
#[cfg(feature = "gameplay")]
mod falling_blocks;
#[cfg(feature = "gameplay")]
mod gameplay_plugins;
#[cfg(feature = "worldgen")]
mod generator_order;
mod item_entities;
mod landed_flight;
mod minecraft_server_plugins;
#[cfg(feature = "commands")]
mod operator_broadcast;
mod peaceful_despawn;
mod player_pose;
#[cfg(feature = "gameplay")]
mod vanilla_blocks;
#[cfg(feature = "gameplay")]
mod vanilla_mobs_plugins;

#[cfg(feature = "gameplay")]
pub use falling_blocks::VanillaFallingBlockPlugin;
#[cfg(feature = "gameplay")]
pub use gameplay_plugins::{
    VanillaBlockPlacePlugin, VanillaDeathDropsPlugin, VanillaDeathMessagesPlugin,
    VanillaEnvironmentDamagePlugin, VanillaMobLootPlugin, VanillaPlayerAttackPlugin,
};
#[cfg(feature = "worldgen")]
pub use generator_order::GeneratorOrderPlugin;
pub use item_entities::VanillaItemEntityPlugin;
pub use minecraft_server_plugins::{
    MinecraftServerPlugins, VanillaChatPlugin, VanillaCreativeRangePlugin,
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaLandedFlightPlugin,
    VanillaPlayerPosePlugin, VanillaSprintAttributePlugin, VanillaSwingPlugin,
};
#[cfg(feature = "gameplay")]
pub use vanilla_blocks::VanillaBlocksPlugin;
#[cfg(feature = "gameplay")]
pub use vanilla_mobs_plugins::VanillaMobsPlugins;
