use std::mem;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_column_lifecycle::ColumnTraceSender;
use mcrs_minecraft_engine_dimension::{DimDespawnQueue, DimDespawnRequest};
use mcrs_minecraft_resource::ResourceKeyBuf;
use tracing::{debug, warn};

use crate::dim_cells::{DimCells, DimTicked};
use crate::dim_opening::{Openings, dimension_pool};
use crate::dim_tick::DimOutput;
use crate::dimension_orders::hold_orders;
use crate::dimension_stats::DimensionStats;
use crate::folder_claims::FolderClaims;
use crate::roster::{CellPlayers, PlayerRoster};
use mcrs_minecraft_engine_channel::{DimClosed, DimDelivered, RoutedDeparture};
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
    for DimMerged { label, mut output } in merged {
        output.client.tiles.coalesce();
        hold_orders(world, label, mem::take(&mut output.dimension_orders));
        let running = world.get_resource::<RunningDimensions>();
        let departures: Vec<RoutedDeparture> = mem::take(&mut output.departures)
            .into_iter()
            .map(|departure| RoutedDeparture {
                destination: running.and_then(|running| {
                    running
                        .iter()
                        .find(|found| found.key == departure.to && found.label != label)
                        .map(|found| found.label)
                }),
                departure,
            })
            .collect();
        world.write_message(DimDelivered {
            dim: label,
            client: mem::take(&mut output.client),
            departures,
        });
        rest.merge(output);
    }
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
pub fn drain_dim_despawn_queue(app: &mut App) -> Vec<Entity> {
    let Some(mut queue) = app.world_mut().get_resource_mut::<DimDespawnQueue>() else {
        return Vec::new();
    };
    let requests = mem::take(&mut queue.0);
    let closing: Vec<Entity> = requests
        .into_iter()
        .filter_map(|request| label_to_close(app.world_mut(), request))
        .collect();
    for &entity in &closing {
        let world = app.world_mut();
        let removed = world
            .get_resource_mut::<DimCells>()
            .is_some_and(|mut dim_cells| dim_cells.remove(entity));
        if !removed {
            warn!(?entity, "DimDespawnQueue entry names no dimension world");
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
                "DimDespawnQueue entity already absent from host world (expected on the OnRemove observer path)"
            );
        }
    }
    closing
}

fn label_to_close(host: &mut World, request: DimDespawnRequest) -> Option<Entity> {
    let key = match request {
        DimDespawnRequest::Label(label) => return Some(label),
        DimDespawnRequest::Key(key) => key,
    };
    let running = host
        .get_resource::<RunningDimensions>()
        .and_then(|running| {
            let found = running.iter().find(|dimension| dimension.key == key)?;
            Some(found.label)
        });
    if running.is_some() {
        return running;
    }
    let cancelled = host
        .get_resource_mut::<Openings>()
        .is_some_and(|mut openings| openings.cancel(&key));
    if !cancelled {
        warn!(dimension = %key, "a request closes a dimension that is not open");
    }
    None
}
