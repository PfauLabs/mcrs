use std::mem;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_column_lifecycle::ColumnTraceSender;
use mcrs_minecraft_resource::ResourceKeyBuf;
use tracing::{debug, warn};

use crate::dim_cells::{ClosingDimensions, DimCells, DimTicked};
use crate::dim_opening::{choose_first_spawn, dimension_pool};
use crate::dim_tick::DimOutput;
use crate::dimension_door::route;
use crate::dimension_orders::call_orders;
use crate::dimension_stats::DimensionStats;
use crate::folder_claims::FolderClaims;
use crate::roster::{CellPlayers, PlayerRoster};
use mcrs_minecraft_engine_channel::{DimClosed, DimDelivered, RoutedDeparture, SpawnChosen};
use mcrs_minecraft_engine_dimension::RunningDimensions;

#[must_use = "the edits of the dimensions are applied after their packets are delivered"]
pub fn take_dim_outputs(world: &mut World) -> DimOutput {
    let taken = world
        .get_resource_mut::<DimCells>()
        .map(|mut cells| cells.take_outputs())
        .unwrap_or_default();
    let mut merged: Vec<DimMerged> = Vec::new();
    for DimTicked { label, mut output } in taken {
        if !output.traces.is_empty()
            && let Some(sink) = world.get_resource::<ColumnTraceSender>()
            && let Some(dimension) = world.get::<ResourceKeyBuf<DimensionKey>>(label)
        {
            sink.send(dimension.as_str(), mem::take(&mut output.traces));
        }
        if let Some(sample) = output.sample.take()
            && let Some(mut stats) = world.get_resource_mut::<DimensionStats>()
        {
            stats.record(label, sample);
        }
        if let Some(mut roster) = world.get_resource_mut::<PlayerRoster>() {
            let players = CellPlayers {
                rows: mem::take(&mut output.roster),
                wants_others: output.wants_players,
            };
            roster.report(label, players);
        }
        match merged.iter_mut().find(|dim| dim.label == label) {
            Some(dim) => dim.output.merge(output),
            None => merged.push(DimMerged { label, output }),
        }
    }
    let mut rest = DimOutput::default();
    let mut called = Vec::new();
    for DimMerged { label, mut output } in merged {
        output.client.tiles.coalesce();
        let orders = mem::take(&mut output.dimension_orders);
        if !orders.is_empty() {
            called.push((label, orders));
        }
        let departures: Vec<RoutedDeparture> = mem::take(&mut output.departures)
            .into_iter()
            .map(|departure| route(world, label, departure))
            .collect();
        world.write_message(DimDelivered {
            dim: label,
            client: mem::take(&mut output.client),
            departures,
            unobserved: output.unobserved,
        });
        rest.merge(output);
    }
    call_orders(world, called);
    let pool = dimension_pool(world);
    let retired = world
        .get_resource_mut::<DimCells>()
        .map(|mut cells| cells.retire_saved(pool))
        .unwrap_or_default();
    if world
        .get_resource::<FolderClaims>()
        .is_some_and(FolderClaims::any_closing)
    {
        world.resource_scope(|world, mut claims: Mut<FolderClaims>| {
            claims.release_closed(world.get_resource::<DimCells>());
        });
    }
    for label in retired {
        if let Some(mut roster) = world.get_resource_mut::<PlayerRoster>() {
            roster.forget(label);
        }
        if let Some(mut stats) = world.get_resource_mut::<DimensionStats>() {
            stats.forget(label);
        }
        world.write_message(DimClosed { dim: label });
    }
    rest
}

pub fn apply_dim_edits(world: &mut World, output: DimOutput) {
    world.write_message_batch(output.prepared);
    for SpawnChosen { pos } in output.spawn_chosen {
        choose_first_spawn(world, pos);
    }
    world.write_message_batch(output.shutdown_requests);
    for edit in output.clock_edits {
        world.trigger(edit);
    }
    for edit in output.whitelist_edits {
        world.trigger(edit);
    }
    for edit in output.ban_edits {
        world.trigger(edit);
    }
    for edit in output.ops_edits {
        world.trigger(edit);
    }
    for edit in output.server_edits {
        world.trigger(edit);
    }
}

struct DimMerged {
    label: Entity,
    output: DimOutput,
}

#[derive(bevy_ecs::component::Component)]
pub struct DimSubAppHandle;

#[must_use = "the players of the dimensions that close are still connected"]
pub fn close_dimensions(app: &mut App) -> Vec<Entity> {
    let Some(mut queue) = app.world_mut().get_resource_mut::<ClosingDimensions>() else {
        return Vec::new();
    };
    let closing = mem::take(&mut queue.0);
    for &entity in &closing {
        let world = app.world_mut();
        let removed = world
            .get_resource_mut::<DimCells>()
            .is_some_and(|mut dim_cells| dim_cells.remove(entity));
        if !removed && world.get_entity(entity).is_ok() {
            warn!(?entity, "an entity that closes names no dimension world");
        }
        if let Some(mut running) = world.get_resource_mut::<RunningDimensions>() {
            running.remove(entity);
        }
        if let Some(mut claims) = world.get_resource_mut::<FolderClaims>() {
            claims.close(entity);
        }

        if let Ok(entity_mut) = world.get_entity_mut(entity) {
            entity_mut.despawn();
        } else {
            debug!(
                ?entity,
                "the entity of a dimension that closes is already despawned"
            );
        }
    }
    closing
}
