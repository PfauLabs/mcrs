use bevy_ecs::prelude::Resource;
use mcrs_minecraft_loot_table::BakedLoot;

#[derive(Resource, Clone, Debug)]
pub struct CommandLoot(pub BakedLoot);
