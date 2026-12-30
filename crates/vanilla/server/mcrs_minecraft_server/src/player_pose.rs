use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Local, ParallelCommands, Query, Res, Single, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::{NoEntities, Scratch, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_player_state::player_scale;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_value::ShiftKey;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_motion_state::MoveRules;
use mcrs_minecraft_player_tick::{PoseInputs, select_pose};
use mcrs_minecraft_pose::Pose;

const MIN_PLAYERS_PER_BATCH: usize = 64;
const BATCHES_PER_THREAD: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlayerPosePlugin;

impl Plugin for PlayerPosePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            select_player_poses
                .run_if(resource_exists::<Baked<Tables>>)
                .in_set(PoseSystems::Select),
        );
    }
}

fn select_player_poses(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<Baked<Tables>>,
    players: Query<
        (
            Entity,
            &Transform,
            &ShiftKey,
            &PlayerFlying,
            &PlayerGameMode,
            Option<&Attributes>,
            Option<&MoveRules>,
            &Pose,
        ),
        With<Player>,
    >,
    scratches: Local<Parallel<Scratch>>,
    commands: ParallelCommands,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: &tables.collision,
    };
    let view = View::new(&block_world, &NoEntities, &tables);
    let scratches = &*scratches;
    let batching = BatchingStrategy::new()
        .batches_per_thread(BATCHES_PER_THREAD)
        .min_batch_size(MIN_PLAYERS_PER_BATCH);
    players
        .par_iter()
        .batching_strategy(batching)
        .for_each_init(
            || scratches.borrow_local_mut(),
            |scratch,
             (
                player,
                transform,
                &ShiftKey(shift),
                &PlayerFlying(flight),
                mode,
                attributes,
                rules,
                &pose,
            )| {
                let inputs = PoseInputs {
                    current: pose,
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
                    None => select_pose(view, &inputs, scratch),
                };
                if selected != pose {
                    commands.command_scope(|mut commands| {
                        commands.entity(player).try_insert(selected);
                    });
                }
            },
        );
}
