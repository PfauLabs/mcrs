#[cfg(feature = "worldgen")]
use crate::GeneratorOrderPlugin;
use crate::VanillaItemEntityPlugin;
#[cfg(feature = "gameplay")]
use crate::{
    VanillaBlockPlacePlugin, VanillaBlocksPlugin, VanillaDeathDropsPlugin,
    VanillaDeathMessagesPlugin, VanillaEnvironmentDamagePlugin, VanillaFallingBlockPlugin,
    VanillaMobLootPlugin, VanillaPlayerAttackPlugin,
};

use bevy_app::{App, AppExit, Plugin, PluginGroup, PluginGroupBuilder};
#[cfg(feature = "commands")]
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_block::BlockBreakPlugin;
#[cfg(not(feature = "gameplay"))]
use mcrs_minecraft_engine_block::BlockTablesPlugin;
use mcrs_minecraft_engine_column_streams::LiveColumnsPlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_generation::GenerationPlugin;
use mcrs_minecraft_engine_mob_effect::MobEffectPlugin;
use mcrs_minecraft_engine_player::PlayerSwingBroadcastPlugin;
use mcrs_minecraft_engine_player_death::PlayerDeathPlugin;
use mcrs_minecraft_engine_server::{
    DimensionAssetsPlugin, DimensionWorldsPlugin, ServerCorePlugin, ServerNetworkPlugin,
};
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_vanilla_attributes::{CreativeRangePlugin, SprintAttributePlugin};
#[cfg(feature = "commands")]
use mcrs_minecraft_vanilla_chat::ChatCommandsPlugin;
use mcrs_minecraft_vanilla_chat::{ChatPlugin, JoinAnnouncerPlugin, LeaveAnnouncerPlugin};
#[cfg(feature = "commands")]
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
#[cfg(feature = "commands")]
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_light::LightingPlugin;
#[cfg(feature = "gameplay")]
use mcrs_minecraft_vanilla_mob_ai::VanillaMobAiPlugin;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
#[cfg(feature = "commands")]
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;
use mcrs_minecraft_vanilla_server_state::{ServerStatePlugin, VanillaDifficultyRequestsPlugin};
use mcrs_minecraft_vanilla_swing::SwingPlugin;
#[cfg(feature = "worldgen")]
use mcrs_minecraft_vanilla_worldgen::{StructuresPlugin, WorldGenPlugin, WorldgenRegistriesPlugin};
#[cfg(feature = "worldgen")]
use mcrs_minecraft_vanilla_worldgen_flat::FlatWorldgenPlugin;
#[cfg(feature = "worldgen")]
use mcrs_minecraft_vanilla_worldgen_noise::LocateCommandPlugin;

pub struct MinecraftServerPlugins {
    pub core: ServerCorePlugin,
    pub worlds: DimensionWorldsPlugin,
    #[cfg(feature = "worldgen")]
    pub world_gen: WorldGenPlugin,
    pub lighting: LightingPlugin,
    pub respawn: VanillaRespawnPlugin,
    pub network: ServerNetworkPlugin,
}

impl Default for MinecraftServerPlugins {
    fn default() -> Self {
        Self {
            core: ServerCorePlugin {
                #[cfg(feature = "worldgen")]
                builtin_assets: mcrs_minecraft_worldgen_builtin::asset,
                ..Default::default()
            },
            worlds: DimensionWorldsPlugin::default(),
            #[cfg(feature = "worldgen")]
            world_gen: WorldGenPlugin::default(),
            lighting: LightingPlugin,
            respawn: VanillaRespawnPlugin::default(),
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
        let group = PluginGroupBuilder::start::<Self>()
            .add(self.core)
            .add(DimensionAssetsPlugin);
        #[cfg(feature = "commands")]
        let group = group
            .add(CommandPlugin::<VanillaCommands>::new())
            .add(VanillaCommandsPlugin)
            .add(ServerStateCommandsPlugin)
            .add(ChatCommandsPlugin);
        #[cfg(feature = "worldgen")]
        let group = group.add(WorldgenRegistriesPlugin).add(LocateCommandPlugin);
        let group = group
            .add(ServerStatePlugin)
            .add(VanillaDifficultyRequestsPlugin)
            .add(JoinAnnouncerPlugin)
            .add(LeaveAnnouncerPlugin)
            .add(self.worlds)
            .add(LiveColumnsPlugin)
            .add(BlockBreakPlugin)
            .add(VanillaChatPlugin)
            .add(VanillaEntityPhysicsPlugin)
            .add(VanillaPlayerPosePlugin)
            .add(VanillaLandedFlightPlugin)
            .add(VanillaEntityAttributesPlugin)
            .add(self.respawn);
        #[cfg(feature = "gameplay")]
        let group = group
            .add(VanillaDeathDropsPlugin)
            .add(VanillaMobLootPlugin)
            .add(VanillaDeathMessagesPlugin)
            .add(VanillaEnvironmentDamagePlugin);
        let group = group
            .add(VanillaSprintAttributePlugin)
            .add(VanillaCreativeRangePlugin)
            .add(VanillaItemEntityPlugin);
        #[cfg(feature = "gameplay")]
        let group = group
            .add(VanillaFallingBlockPlugin)
            .add(VanillaBlocksPlugin::default())
            .add(VanillaMobAiPlugin);
        #[cfg(not(feature = "gameplay"))]
        let group = group.add(BlockTablesPlugin::INERT);
        let group = group.add(InventoryPersistencePlugin);
        #[cfg(feature = "gameplay")]
        let group = group.add(VanillaBlockPlacePlugin);
        let group = group
            .add(PlayerSwingBroadcastPlugin)
            .add(VanillaSwingPlugin);
        #[cfg(feature = "gameplay")]
        let group = group.add(VanillaPlayerAttackPlugin);
        let group = group.add(GenerationPlugin);
        #[cfg(feature = "worldgen")]
        let group = group
            .add(self.world_gen)
            .add(StructuresPlugin)
            .add(FlatWorldgenPlugin)
            .add(GeneratorOrderPlugin);
        group.add(self.lighting).add(self.network)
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

pub struct VanillaLandedFlightPlugin;

impl Plugin for VanillaLandedFlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(crate::landed_flight::LandedFlightPlugin);
    }
}

pub struct VanillaEntityAttributesPlugin;

impl Plugin for VanillaEntityAttributesPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PlayerDeathPlugin);
        app.add_dimension_plugin(MobEffectPlugin);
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

pub struct VanillaChatPlugin;

impl Plugin for VanillaChatPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ChatPlugin);
        #[cfg(feature = "commands")]
        app.add_dimension_plugin(crate::operator_broadcast::OperatorBroadcastPlugin);
    }
}

pub struct VanillaSwingPlugin;

impl Plugin for VanillaSwingPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(SwingPlugin);
    }

    fn finish(&self, app: &mut App) {
        if !app.is_plugin_added::<PlayerSwingBroadcastPlugin>() {
            tracing::error!(
                "VanillaSwingPlugin starts swings that PlayerSwingBroadcastPlugin keeps and sends, \
                 and that plugin is missing; add it, or leave out VanillaSwingPlugin"
            );
            app.world_mut().write_message(AppExit::error());
        }
    }
}
