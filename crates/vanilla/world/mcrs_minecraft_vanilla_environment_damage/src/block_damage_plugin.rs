use bevy_app::{App, AppExit, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::{any_match_filter, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_damage::{DamagePlugin, DamageSet};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::BlockContacts;
use mcrs_minecraft_engine_player_state::AcceptedPath;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::block_hurts::{BakeError, BlockHurts};
use crate::drowning::tick_player_air;
use crate::hurt_mobs::{BurningMobs, contacts_collected, hurt_mobs};
use crate::hurt_players::{burn_players, touch_players};
use crate::rain::RainTables;

#[derive(Debug, Default)]
pub struct BlockDamagePlugin;

impl Plugin for BlockDamagePlugin {
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.share::<Baked<BlockHurts>>();
        builders.share::<Baked<RainTables>>();
        app.add_dimension_plugin(BlockDamageDimensionPlugin);
    }

    fn finish(&self, app: &mut App) {
        if let Err(error) = bake_tables(app.world_mut()) {
            tracing::error!("the damage of the blocks cannot be baked: {error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn bake_tables(world: &mut World) -> Result<(), BakeError> {
    let blocks = world
        .get_resource::<Blocks>()
        .ok_or(BakeError::Missing("Blocks"))?;
    let registries = world
        .get_resource::<CurrentRegistries>()
        .ok_or(BakeError::Missing("CurrentRegistries"))?;
    let hurts = BlockHurts::bake(blocks, registries)?;
    let rain = RainTables::bake(blocks, registries)?;
    world.insert_resource(Baked::new(hurts));
    world.insert_resource(Baked::new(rain));
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct BlockDamageDimensionPlugin;

impl Plugin for BlockDamageDimensionPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        if let Err(error) = app.try_register_required_components::<Player, AcceptedPath>() {
            tracing::error!("a player does not require its accepted path: {error}");
        }
        app.init_resource::<BlockContacts>()
            .init_resource::<BirthClock>()
            .add_systems(
                FixedUpdate,
                (
                    hurt_mobs
                        .run_if(contacts_collected.or_else(any_match_filter::<BurningMobs>))
                        .in_set(DamageSet::Collect)
                        .before(DamageSet::CollectCrowds),
                    burn_players
                        .in_set(DamageSet::PlayerCollect)
                        .before(tick_player_air),
                    touch_players
                        .in_set(DamageSet::PlayerCollect)
                        .after(burn_players)
                        .after(tick_player_air),
                )
                    .run_if(
                        resource_exists::<Baked<BlockHurts>>
                            .and_then(resource_exists::<Baked<RainTables>>),
                    ),
            );
    }
}
