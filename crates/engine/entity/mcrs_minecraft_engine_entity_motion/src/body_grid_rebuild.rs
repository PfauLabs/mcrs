use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::ParallelSliceMut;
use bevy_tasks::TaskPool;
use bevy_utils::Parallel;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::BodyIds;
use mcrs_minecraft_body_grid::TileRows;
use mcrs_minecraft_body_grid::grid_row;
use mcrs_minecraft_collision_query::{GridFlags, GridRow, PushTargets, TeamSlot};
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_entity_motion_state::StrayedBodies;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::{PlayerBody, player_network_id};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

use crate::Body;
use crate::Gait;
use crate::living_flags::{liveness, living_flags};
use crate::motion_row::motion_row;

const BATCHES_PER_THREAD: usize = 4;

type Movers = (With<Body>, With<Gait>, With<EntityType>, With<MotionId>);

type GridPlayers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static EntityUuid,
        &'static Owner,
        &'static Transform,
        &'static PlayerGameMode,
        PlayerBody,
        Option<&'static Dying>,
    ),
    With<Player>,
>;

#[derive(Resource, Default)]
pub(crate) struct RebuildParts {
    gathered: Parallel<TileRows>,
    parts: Vec<TileRows>,
}

pub(crate) fn bodies_move(movers: Query<(), Movers>) -> bool {
    !movers.is_empty()
}

pub(crate) fn grid_held(grid: Res<BodyGrid>, strayed: Res<StrayedBodies>) -> bool {
    !grid.is_empty() || !strayed.is_empty()
}

pub(crate) fn release_body_grid(
    mut grid: ResMut<BodyGrid>,
    mut strayed: ResMut<StrayedBodies>,
    mut buffers: ResMut<RebuildParts>,
) {
    grid.set_if_neq(BodyGrid::default());
    strayed.clear();
    *buffers = RebuildParts::default();
}

pub(crate) fn rebuild_body_grid(
    mut grid: ResMut<BodyGrid>,
    mut strayed: ResMut<StrayedBodies>,
    bodies: Query<
        (
            Entity,
            &EntityUuid,
            &Body,
            &StepOutcome,
            &EntityType,
            &MotionId,
            &Attributes,
            Option<&Dying>,
        ),
        With<Gait>,
    >,
    players: GridPlayers,
    mut buffers: ResMut<RebuildParts>,
) {
    strayed.clear();
    let RebuildParts { gathered, parts } = &mut *buffers;
    let located = &*grid;
    let gathering = &*gathered;
    bodies.par_iter().for_each_init(
        || gathering.borrow_local_mut(),
        |part, (entity, key, body, outcome, &entity_type, id, attributes, dying)| {
            let Some(motion) = motion_row(entity_type) else {
                return;
            };
            let scale = attributes.instances().value_or_default(Attribute::Scale);
            let flags = living_flags(liveness(dying));
            let row = grid_row(
                BodyIds {
                    key: *key,
                    id: id.0,
                    host: entity.to_bits(),
                },
                body.state(),
                outcome.path,
                &motion,
                scale,
                flags,
            );
            located.stage(part, row);
        },
    );
    players.par_iter().for_each_init(
        || gathering.borrow_local_mut(),
        |part, (entity, key, &Owner(session), transform, mode, body, dying)| {
            if dying.is_some_and(|dying| dying.state().corpse_removed()) {
                return;
            }
            let mode = if mode.0 == GameMode::Spectator {
                GridFlags::SPECTATOR | GridFlags::NO_PHYSICS
            } else {
                GridFlags::empty()
            };
            let push_targets = match liveness(dying) {
                Liveness::Alive => PushTargets::Each,
                Liveness::Dying => PushTargets::None,
            };
            let id = EntityId(player_network_id(session).cast_unsigned());
            let dimensions = body.dimensions();
            let row = GridRow {
                position: transform.translation,
                previous: transform.translation,
                half_width: dimensions.width / 2.0,
                height: dimensions.height,
                key: *key,
                id,
                host: entity.to_bits(),
                root_vehicle: id,
                team: TeamSlot::default(),
                flags: GridFlags::PLAYER | mode | living_flags(liveness(dying)),
                push_targets,
            };
            located.stage(part, row);
        },
    );
    for (slot, local) in gathered.iter_mut().enumerate() {
        if parts.len() == slot {
            parts.push(TileRows::default());
        }
        if let Some(part) = parts.get_mut(slot) {
            core::mem::swap(part, local);
        }
    }
    let pool = ComputeTaskPool::get_or_init(TaskPool::default);
    let batches = pool.thread_num().saturating_mul(BATCHES_PER_THREAD);
    let batch = |len: usize| {
        len.checked_div(batches)
            .unwrap_or_default()
            .saturating_add(1)
    };
    grid.rebuild(
        parts,
        |mut parts| {
            let chunk = batch(parts.len());
            parts.par_chunk_map_mut(pool, chunk, |_, parts| {
                parts.iter_mut().for_each(TileRows::sort);
            });
        },
        |mut tiles, parts| {
            let chunk = batch(tiles.len());
            tiles.par_chunk_map_mut(pool, chunk, |_, tiles| {
                tiles.iter_mut().for_each(|tile| tile.fill(parts));
            });
        },
    );
}
