use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::{BlockCommandsExt, BlockTurn, block_or_void};
use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, PacketPayload};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_falling_block::LandingEvent;
use mcrs_minecraft_falling_block::LandingOutcome;
use mcrs_minecraft_falling_block::Remains;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelEvent;
use mcrs_minecraft_simulation::CellWrite;
use mcrs_voxel::BlockPos;
use mcrs_voxel::ColumnPos;

use crate::Falling;
use crate::Landed;
use crate::decide_falls::{entity_drops, land_in};
use crate::drop_item::drop_item;
use crate::falling_block_rules::FallingBlockRules;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Kept {
    target: BlockPos,
    key: EntityUuid,
    entity: Entity,
}

pub(crate) fn apply_landings(
    mut commands: Commands,
    landed: Query<(Entity, &Landed, &EntityUuid)>,
    mut kept: Local<Vec<Kept>>,
) {
    kept.clear();
    kept.extend(landed.iter().map(|(entity, landed, key)| Kept {
        target: landed.cell.pos,
        key: *key,
        entity,
    }));
    kept.sort_unstable_by_key(|kept| (kept.target.to_array(), kept.key));
    for Kept { entity, .. } in &kept {
        commands.run_system_cached_with(land, *entity);
    }
}

fn land(
    In(entity): In<Entity>,
    mut commands: Commands,
    landed: Query<(&Landed, &Falling, &EntityUuid, &Body)>,
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    rules: Res<Baked<FallingBlockRules>>,
    definitions: Res<Blocks>,
    game_rules: Option<Res<GameRules>>,
    mut changes: MessageWriter<ColumnChange>,
) {
    let (Ok((&Landed { landing, cell }, Falling(fall), key, body)), Some(view)) =
        (landed.get(entity), world.get(*dimension))
    else {
        return;
    };
    let state_at = |pos| block_or_void(&view, &definitions, pos).ok();
    let landing = match landing.outcome {
        LandingOutcome::Place(placement) if state_at(cell.pos) != Some(placement.replaced) => {
            let entity_drops = entity_drops(game_rules.as_deref());
            land_in(state_at, &rules, &definitions, entity_drops, fall, cell)
        }
        _ => Some(landing),
    };
    let Some(landing) = landing.filter(|landing| landing.outcome != LandingOutcome::Wait) else {
        commands.entity(entity).remove::<Landed>();
        return;
    };
    let position = body.state().position;
    match landing.outcome {
        LandingOutcome::Wait | LandingOutcome::Break | LandingOutcome::Item(Remains::Nothing) => {}
        LandingOutcome::Place(placement) => {
            let states = [Some(placement.placed), placement.concrete];
            let writes = states
                .into_iter()
                .flatten()
                .map(|state| CellWrite::set(cell.pos, state));
            commands.apply_blocks(BlockTurn::Write(writes.collect()));
        }
        LandingOutcome::Item(Remains::Item) => drop_item(
            commands.reborrow(),
            &rules,
            &definitions,
            fall.carried,
            position,
            *key,
        ),
    }
    let centre =
        position + DVec3::Y * f64::from(EntitySize::of(EntityType::FallingBlock).height) / 2.0;
    for event in landing.events() {
        let (pos, data) = match event {
            LandingEvent::BlockBreak | LandingEvent::SilentBlockBreak => {
                (block_at(centre), i32::from(fall.carried.number()))
            }
            LandingEvent::AnvilLand | LandingEvent::AnvilDestroy => (cell.pos, 0),
            _ => continue,
        };
        changes.write(level_event(pos, event.id(), data));
    }
    commands.entity(entity).despawn();
}

fn level_event(pos: BlockPos, effect: i32, effect_data: i32) -> ColumnChange {
    ColumnChange {
        column: ColumnPos::from(pos),
        payload: PacketPayload::LevelEvent(ClientboundLevelEvent {
            effect,
            pos,
            effect_data,
            global: false,
        }),
        audience: ColumnAudience::Holders {
            except: None,
            near: None,
        },
    }
}
