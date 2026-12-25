use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{DetectChangesMut, Local, Query, Res, Single, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use mcrs_minecraft_collision_query::{NoBodies, Scratch, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_player_state::{ShiftKey, player_scale};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_player_motion_state::MoveRules;
use mcrs_minecraft_player_tick::{PoseInputs, select_pose};
use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlayerPosePlugin;

impl Plugin for PlayerPosePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            select_player_poses
                .run_if(resource_exists::<Versioned<Tables>>)
                .in_set(PoseSystems::Select),
        );
    }
}

fn select_player_poses(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<Versioned<Tables>>,
    mut players: Query<
        (
            &Transform,
            &ShiftKey,
            &PlayerFlying,
            &PlayerGameMode,
            Option<&Attributes>,
            Option<&MoveRules>,
            &mut Pose,
        ),
        With<Player>,
    >,
    mut scratch: Local<Scratch>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: &tables.value().collision,
    };
    let view = View::new(&block_world, &NoBodies, tables.value());
    for (transform, &ShiftKey(shift), &PlayerFlying(flight), mode, attributes, rules, mut pose) in
        &mut players
    {
        let inputs = PoseInputs {
            current: *pose,
            entity: QueryEntity {
                key: EntityUuid::default(),
                position: transform.translation,
                fall_distance: 0.0,
                shift,
                powder_snow_solid: false,
                walks_on_powder_snow: false,
            },
            scale: player_scale(attributes),
            sleeping: false,
            swimming: false,
            fall_flying: false,
            spin_attack: false,
            shift,
            flight,
            spectator: mode.0 == GameMode::Spectator,
            passenger: false,
        };
        let selected = match rules.and_then(|rules| rules.pose) {
            Some(forced) => forced,
            None => select_pose(view, &inputs, &mut scratch),
        };
        pose.set_if_neq(selected);
    }
}
