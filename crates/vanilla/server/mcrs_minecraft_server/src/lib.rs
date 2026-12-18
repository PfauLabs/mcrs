mod drowning;
mod entity_motion;
mod experience;
mod falling_blocks;
mod generator_order;
mod item_entities;
mod minecraft_server_plugins;
mod operator_broadcast;
mod player_pose;
mod vanilla_blocks;

pub use drowning::DrowningPlugin;
pub use experience::ExperienceAwardsPlugin;
pub use falling_blocks::VanillaFallingBlockPlugin;
pub use generator_order::GeneratorOrderPlugin;
pub use item_entities::VanillaItemEntityPlugin;
pub use minecraft_server_plugins::{
    MinecraftServerPlugins, VanillaBlockPlacePlugin, VanillaChatPlugin, VanillaCreativeRangePlugin,
    VanillaDeathDropsPlugin, VanillaDeathMessagesPlugin, VanillaEntityAttributesPlugin,
    VanillaEntityPhysicsPlugin, VanillaEquipmentAttributesPlugin, VanillaItemPlugin,
    VanillaPlayerAttackPlugin, VanillaPlayerPosePlugin, VanillaRespawnPlugin,
    VanillaSprintAttributePlugin, VanillaSwingPlugin,
};
pub use vanilla_blocks::VanillaBlocksPlugin;
