use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Local, On, Query, Res, Single, With};
use mcrs_minecraft_collision_query::{NoEntities, Scratch, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::{GameModeChanged, player_dimensions};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_value::ShiftKey;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_tick::near_ground;
use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LandedFlightPlugin;

impl Plugin for LandedFlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(stop_flight_near_ground);
    }
}

fn stop_flight_near_ground(
    change: On<GameModeChanged>,
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Option<Res<Baked<Tables>>>,
    mut players: Query<
        (
            &Transform,
            &ShiftKey,
            &Pose,
            &PlayerGameMode,
            Option<&Attributes>,
            &mut PlayerFlying,
        ),
        With<Player>,
    >,
    mut scratch: Local<Scratch>,
) {
    let Some(tables) = tables else {
        return;
    };
    let Ok((transform, &ShiftKey(shift), pose, mode, attributes, mut flying)) =
        players.get_mut(change.player)
    else {
        return;
    };
    if !flying.0 || mode.always_flies() {
        return;
    }
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: &tables.collision,
    };
    let view = View::new(&block_world, &NoEntities, &tables);
    let entity = QueryEntity {
        key: EntityUuid::default(),
        position: transform.translation,
        fall_distance: 0.0,
        shift,
        powder_snow_solid: false,
        walks_on_powder_snow: false,
    };
    let dimensions = player_dimensions(*pose, attributes);
    if near_ground(view, &entity, dimensions, &mut scratch) {
        flying.set_if_neq(PlayerFlying(false));
    }
}
