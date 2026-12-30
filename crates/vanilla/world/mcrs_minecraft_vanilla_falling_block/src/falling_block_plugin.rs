use bevy_app::App;
use bevy_app::AppExit;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block::DimensionBlockRules;
use mcrs_minecraft_engine_block::FallStartSet;
use mcrs_minecraft_engine_block_update::FallRequest;
use mcrs_minecraft_engine_bus::ColumnChange;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob::MobPlugin;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_falling_block::PackConcretePairs;
use mcrs_minecraft_falling_block::Settings;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::Falling;
use crate::FallingBlockSpawnRequest;
use crate::Landed;
use crate::PendingFall;
use crate::apply_landings::apply_landings;
use crate::begin_falls::begin_falls;
use crate::begin_ticks::begin_ticks;
use crate::decide_falls::decide_falls;
use crate::fall_request::propose_falls;
use crate::falling_block_rules::FallingBlockBakeError;
use crate::falling_block_rules::FallingBlockRules;
use crate::falling_block_rules::bake_rules;
use crate::spawn_requested::spawn_requested;

#[derive(Clone, Copy)]
pub(crate) struct FallingBlockDimensionPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FallingBlockSet {
    StartReview,
    LandingReview,
}

#[derive(Debug, Default)]
pub struct FallingBlockPlugin {
    pub settings: Settings,
    pub concrete_pairs: Vec<PackConcretePairs>,
}

impl Plugin for FallingBlockPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<FallingBlockRules>>();
        app.add_dimension_plugin(FallingBlockDimensionPlugin);
    }

    fn finish(&self, app: &mut App) {
        DimensionBlockRules::require(app, "FallingBlockPlugin");
        if let Err(error) = self.bake_tables(app.world_mut()) {
            tracing::error!("the falling block rules cannot be baked: {error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

impl FallingBlockPlugin {
    fn bake_tables(&self, world: &mut World) -> Result<(), FallingBlockBakeError> {
        let blocks = world
            .get_resource::<Blocks>()
            .ok_or(FallingBlockBakeError::Missing("Blocks"))?;
        let items = world
            .get_resource::<Items>()
            .ok_or(FallingBlockBakeError::Missing("Items"))?;
        let registries = world
            .get_resource::<CurrentRegistries>()
            .ok_or(FallingBlockBakeError::Missing("CurrentRegistries"))?;
        let rules = bake_rules(
            self.settings,
            &self.concrete_pairs,
            blocks,
            items,
            registries,
        )?;
        world.insert_resource(Baked::new(rules));
        Ok(())
    }
}

impl Plugin for FallingBlockDimensionPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MobPlugin>() {
            app.add_plugins(MobPlugin);
        }
        app.init_resource::<GameRules>();
        app.add_message::<FallRequest>()
            .add_message::<ColumnChange>()
            .add_message::<FallingBlockSpawnRequest>()
            .configure_sets(
                FixedUpdate,
                (
                    FallingBlockSet::StartReview
                        .in_set(TickSet::WorldWrite)
                        .after_ignore_deferred(BlockSimulationSet),
                    FallingBlockSet::LandingReview
                        .in_set(TickSet::Simulate)
                        .after(MotionPass),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    propose_falls
                        .before(FallingBlockSet::StartReview)
                        .run_if(on_message::<FallRequest>),
                    begin_falls
                        .in_set(FallStartSet)
                        .after(FallingBlockSet::StartReview)
                        .run_if(any_with_component::<PendingFall>),
                    spawn_requested
                        .in_set(FallStartSet)
                        .run_if(on_message::<FallingBlockSpawnRequest>),
                )
                    .chain()
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(BlockSimulationSet)
                    .run_if(resource_exists::<Baked<FallingBlockRules>>),
            )
            .add_systems(
                FixedUpdate,
                spawn_requested
                    .in_set(TickSet::Decide)
                    .run_if(on_message::<FallingBlockSpawnRequest>)
                    .run_if(resource_exists::<Baked<FallingBlockRules>>),
            )
            .add_systems(
                FixedUpdate,
                begin_ticks
                    .in_set(TickSet::Simulate)
                    .before(MotionPass)
                    .run_if(any_with_component::<Falling>)
                    .run_if(resource_exists::<Baked<FallingBlockRules>>),
            )
            .add_systems(
                FixedUpdate,
                (
                    decide_falls
                        .before(FallingBlockSet::LandingReview)
                        .run_if(any_with_component::<Falling>),
                    apply_landings
                        .after(FallingBlockSet::LandingReview)
                        .run_if(any_with_component::<Landed>),
                )
                    .in_set(TickSet::Simulate)
                    .after(MotionPass)
                    .run_if(resource_exists::<Baked<FallingBlockRules>>),
            );
    }
}
