use std::num::NonZeroUsize;

use crate::{
    GeneratorOrderPlugin, VanillaBlocksPlugin, VanillaFallingBlockPlugin, VanillaItemEntityPlugin,
};

use bevy_app::{App, Plugin, PluginGroup, PluginGroupBuilder};
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_datapack::REPOSITORY_PACKS;
use mcrs_minecraft_engine_brain::MobBrainPlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_generation::GenerationPlugin;
use mcrs_minecraft_engine_mob_attributes::MobAttributesPlugin;
use mcrs_minecraft_engine_player::PlayerAttributesPlugin;
use mcrs_minecraft_engine_player_vitals::PlayerVitalsPlugin;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, ServerCorePlugin, ServerNetworkPlugin};
use mcrs_minecraft_engine_shared::PersistedAppExt;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::{ChickenBrain, CowBrain, PigBrain, SheepBrain, VanillaBrain};
use mcrs_minecraft_vanilla_attributes::{CreativeRangePlugin, SprintAttributePlugin};
use mcrs_minecraft_vanilla_block_place::BlockPlacePlugin;
use mcrs_minecraft_vanilla_chat::ChatPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_death::{DeathDropsPlugin, DeathMessagesPlugin};
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_player_attack::PlayerAttackPlugin;
use mcrs_minecraft_vanilla_respawn::RespawnPlugin;
use mcrs_minecraft_vanilla_server_state::{ServerStateCommandsPlugin, ServerStatePlugin};
use mcrs_minecraft_vanilla_swing::SwingPlugin;
use mcrs_minecraft_vanilla_worldgen::{WorldGenPlugin, WorldgenRegistriesPlugin};
use mcrs_minecraft_vanilla_worldgen_flat::FlatWorldgenPlugin;
use mcrs_minecraft_vanilla_worldgen_noise::LocateCommandPlugin;

const LIGHT_SHARE_OF_BUDGET: usize = 3;
const LIGHT_STAGES_PER_DIMENSION: usize = 2;

pub struct MinecraftServerPlugins {
    pub core: ServerCorePlugin,
    pub worlds: DimensionWorldsPlugin,
    pub world_gen: WorldGenPlugin,
    pub lighting: LightingPlugin,
    pub network: ServerNetworkPlugin,
}

impl Default for MinecraftServerPlugins {
    fn default() -> Self {
        Self {
            core: ServerCorePlugin {
                builtin_assets: mcrs_minecraft_worldgen_builtin::asset,
                local_packs: REPOSITORY_PACKS.map(str::to_owned).to_vec(),
                ..Default::default()
            },
            worlds: DimensionWorldsPlugin::default(),
            world_gen: WorldGenPlugin::default(),
            lighting: LightingPlugin::default(),
            network: ServerNetworkPlugin::default(),
        }
    }
}

impl MinecraftServerPlugins {
    #[must_use]
    pub fn with_local_packs(mut self, extra: impl IntoIterator<Item = String>) -> Self {
        self.core.local_packs.extend(extra);
        self
    }

    #[must_use]
    pub fn with_thread_budget(mut self, threads: NonZeroUsize) -> Self {
        let per_stage =
            NonZeroUsize::new(threads.get() / LIGHT_SHARE_OF_BUDGET / LIGHT_STAGES_PER_DIMENSION)
                .unwrap_or(NonZeroUsize::MIN);
        let generation = threads
            .get()
            .saturating_sub(per_stage.get().saturating_mul(LIGHT_STAGES_PER_DIMENSION));
        self.world_gen.threads_per_dimension =
            NonZeroUsize::new(generation).unwrap_or(NonZeroUsize::MIN);
        self.lighting.threads_per_stage = per_stage;
        self
    }

    pub fn embedded() -> Self {
        let defaults = Self::default();
        Self {
            core: ServerCorePlugin {
                owns_task_pools: false,
                ..defaults.core
            },
            network: ServerNetworkPlugin::embedded(),
            ..defaults
        }
    }
}

impl PluginGroup for MinecraftServerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(self.core)
            .add(WorldgenRegistriesPlugin)
            .add(CommandPlugin::<VanillaCommands>::new())
            .add(VanillaCommandsPlugin)
            .add(ServerStatePlugin)
            .add(ServerStateCommandsPlugin)
            .add(LocateCommandPlugin)
            .add(self.worlds)
            .add(VanillaChatPlugin)
            .add(VanillaEntityPhysicsPlugin)
            .add(VanillaPlayerPosePlugin)
            .add(VanillaEntityAttributesPlugin)
            .add(VanillaRespawnPlugin)
            .add(VanillaDeathDropsPlugin)
            .add(VanillaDeathMessagesPlugin)
            .add(VanillaSprintAttributePlugin)
            .add(VanillaCreativeRangePlugin)
            .add(VanillaItemEntityPlugin)
            .add(VanillaFallingBlockPlugin)
            .add(VanillaBlocksPlugin::default())
            .add(VanillaMobBrainPlugin)
            .add(VanillaItemPlugin)
            .add(VanillaBlockPlacePlugin)
            .add(VanillaSwingPlugin)
            .add(VanillaPlayerAttackPlugin)
            .add(GenerationPlugin)
            .add(self.world_gen)
            .add(FlatWorldgenPlugin)
            .add(GeneratorOrderPlugin)
            .add(self.lighting)
            .add(self.network)
    }
}

pub struct VanillaEntityPhysicsPlugin;

impl Plugin for VanillaEntityPhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(crate::entity_motion::build_dimension_mobs);
    }
}

pub struct VanillaPlayerPosePlugin;

impl Plugin for VanillaPlayerPosePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(crate::player_pose::PlayerPosePlugin);
    }
}

pub struct VanillaEntityAttributesPlugin;

impl Plugin for VanillaEntityAttributesPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PlayerAttributesPlugin);
        app.add_dimension_plugin(PlayerVitalsPlugin);
        app.add_dimension_plugin(MobAttributesPlugin);
    }
}

pub struct VanillaRespawnPlugin;

impl Plugin for VanillaRespawnPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(RespawnPlugin);
    }
}

pub struct VanillaSprintAttributePlugin;

impl Plugin for VanillaSprintAttributePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(SprintAttributePlugin);
    }
}

pub struct VanillaCreativeRangePlugin;

impl Plugin for VanillaCreativeRangePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(CreativeRangePlugin);
    }
}

pub struct VanillaMobBrainPlugin;

impl Plugin for VanillaMobBrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(MobBrainPlugin::new(vanilla_brain, PANIC_CAUSES));
    }
}

pub struct VanillaItemPlugin;

impl Plugin for VanillaItemPlugin {
    fn build(&self, app: &mut App) {
        app.add_persistence_plugin(InventoryPersistencePlugin);
    }
}

pub struct VanillaBlockPlacePlugin;

impl Plugin for VanillaBlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(BlockPlacePlugin);
    }
}

pub struct VanillaPlayerAttackPlugin;

impl Plugin for VanillaPlayerAttackPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PlayerAttackPlugin);
    }
}

pub struct VanillaChatPlugin;

impl Plugin for VanillaChatPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(ChatPlugin);
        app.add_dimension_plugin(crate::operator_broadcast::OperatorBroadcastPlugin);
    }
}

pub struct VanillaDeathDropsPlugin;

impl Plugin for VanillaDeathDropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DeathDropsPlugin);
    }
}

pub struct VanillaDeathMessagesPlugin;

impl Plugin for VanillaDeathMessagesPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DeathMessagesPlugin);
    }
}

pub struct VanillaSwingPlugin;

impl Plugin for VanillaSwingPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(SwingPlugin);
    }
}

fn vanilla_brain(kind: &'static EntityTypeData) -> Option<VanillaBrain> {
    match kind.entity_type {
        EntityType::Pig => Some(VanillaBrain::Pig(PigBrain::default())),
        EntityType::Cow => Some(VanillaBrain::Cow(CowBrain::default())),
        EntityType::Sheep => Some(VanillaBrain::Sheep(SheepBrain::default())),
        EntityType::Chicken => Some(VanillaBrain::Chicken(ChickenBrain::default())),
        _ => None,
    }
}
