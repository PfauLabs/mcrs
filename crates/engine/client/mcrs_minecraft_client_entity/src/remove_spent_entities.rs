use bevy_ecs::prelude::*;
use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_motion_state::Age;
use mcrs_voxel::{BlockStateId, SectionPos};

use crate::add_entity_data::AddEntityData;
use crate::fuse::Fuse;
use crate::item_entity_stack::ItemEntityStack;
use crate::network_entities::NetworkEntities;

const BELOW_WORLD: f64 = 64.0;

pub(crate) fn remove_spent_entities(
    mut commands: Commands,
    mut network: ResMut<NetworkEntities>,
    tables: Option<Res<ClientPhysicsTables>>,
    columns: Option<Res<ColumnStore>>,
    entities: Query<(
        Entity,
        &ClientEntity,
        Ref<Age>,
        &StepOutcome,
        Option<&AddEntityData>,
        Option<&Fuse>,
        Option<&ItemEntityStack>,
    )>,
) {
    let (Some(tables), Some(columns)) = (tables, columns) else {
        return;
    };
    let lowest = columns
        .extent()
        .map(|extent| f64::from(extent.min_section_y()) * SectionPos::SIZE as f64 - BELOW_WORLD);
    let below_world = |outcome: &StepOutcome| lowest.is_some_and(|lowest| outcome.start.y < lowest);
    for (entity, client, age, outcome, data, fuse, stack) in &entities {
        if !ticked(&age) {
            continue;
        }
        let spent = match client.kind {
            EntityType::Item => {
                stack.is_none_or(|stack| {
                    (stack.0.kind()).is_none_or(|kind| kind.0 == Item::Air.id().number())
                }) || below_world(outcome)
            }
            EntityType::FallingBlock => {
                let state = data
                    .and_then(|data| u16::try_from(data.0).ok())
                    .and_then(|number| {
                        BlockStateId::checked(number, tables.tables().collision.len())
                    });
                state.is_none_or(|state| state == BlockStateId::AIR)
            }
            EntityType::Tnt => fuse.is_some_and(|fuse| fuse.0 <= 0),
            EntityType::ExperienceOrb => below_world(outcome),
            _ => false,
        };
        if !spent {
            continue;
        }
        if network.get(client.network_id) == Some(entity) {
            network.remove(client.network_id);
        }
        commands.entity(entity).despawn();
    }
}
