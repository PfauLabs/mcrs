use std::mem;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_engine_cell::CellId;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_column_lifecycle::ColumnTraceSender;
use mcrs_minecraft_engine_dimension::DimDespawnQueue;
use mcrs_minecraft_resource::ResourceKeyBuf;
use tracing::{debug, warn};

use crate::dim_cells::{DimCells, DimTicked};
use crate::dim_tick::DimOutput;
use crate::entity_id_ranges::EntityIdRanges;
use crate::roster::PlayerRoster;
use mcrs_minecraft_engine_channel::{DimClosed, DimDelivered, RoutedDeparture, ShutdownRequest};
use mcrs_minecraft_engine_dimension::RunningDimensions;

#[must_use = "the edits of the dimensions are applied after their packets are delivered"]
pub fn take_dim_outputs(world: &mut World) -> DimOutput {
    let taken = world
        .get_resource_mut::<DimCells>()
        .map(|mut cells| cells.take_outputs())
        .unwrap_or_default();
    let mut merged: Vec<DimMerged> = Vec::new();
    for DimTicked {
        label,
        cell,
        mut output,
    } in taken
    {
        if !output.traces.is_empty()
            && let Some(sink) = world.get_resource::<ColumnTraceSender>()
            && let Some(dimension) = world.get::<ResourceKeyBuf<DimensionKey>>(label)
        {
            sink.send(dimension.as_str(), mem::take(&mut output.traces));
        }
        if output.wants_entity_ids
            && let Some(mut ranges) = world.get_resource_mut::<EntityIdRanges>()
        {
            ranges.answer(cell);
        }
        if let Some(mut roster) = world.get_resource_mut::<PlayerRoster>() {
            roster.report(cell, mem::take(&mut output.roster));
        }
        match merged.iter_mut().find(|dim| dim.label == label) {
            Some(dim) => dim.output.merge(output),
            None => merged.push(DimMerged { label, output }),
        }
    }
    let mut rest = DimOutput::default();
    for DimMerged { label, mut output } in merged {
        output.client.tiles.coalesce();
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
    rest
}

pub fn apply_dim_edits(world: &mut World, output: DimOutput) {
    world.write_message_batch(output.prepared);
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
    if !output.command_completions.is_empty() {
        world.write_message_batch(output.command_completions);
    }
    if let Some(request) = output.shutdown
        && let Some(mut requests) = world.get_resource_mut::<Messages<ShutdownRequest>>()
    {
        requests.write(request);
    }
}

struct DimMerged {
    label: Entity,
    output: DimOutput,
}

#[derive(bevy_ecs::component::Component)]
pub struct DimSubAppHandle;

pub fn drain_dim_despawn_queue(app: &mut App) {
    let Some(mut queue) = app.world_mut().get_resource_mut::<DimDespawnQueue>() else {
        return;
    };
    let entities: Vec<Entity> = std::mem::take(&mut queue.0);
    for entity in entities {
        let world = app.world_mut();
        let cells: Vec<CellId> = world
            .get_resource::<DimCells>()
            .map(|dim_cells| dim_cells.cells_of(entity).collect())
            .unwrap_or_default();
        let removed = world
            .get_resource_mut::<DimCells>()
            .is_some_and(|mut dim_cells| dim_cells.remove(entity));
        if !removed {
            warn!(?entity, "DimDespawnQueue entry names no dimension world");
        }
        world.write_message(DimClosed { dim: entity });
        if let Some(mut roster) = world.get_resource_mut::<PlayerRoster>() {
            for cell in cells {
                roster.forget(cell);
            }
        }
        if let Some(mut running) = world.get_resource_mut::<RunningDimensions>() {
            running.remove(entity);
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
}
