use bevy_ecs::prelude::*;
use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_engine_entity_motion::OrbTarget;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_motion_state::Age;
use mcrs_voxel::{BlockStateId, SectionPos};

use crate::add_entity_data::AddEntityData;
use crate::fuse::Fuse;
use crate::item_entity_stack::ItemEntityStack;
use crate::network_entities::NetworkEntities;

const BELOW_WORLD: f64 = 64.0;

type Stepped<'w, 's, D, F = ()> =
    Query<'w, 's, (Entity, &'static ClientEntity, Ref<'static, Age>, D), (With<StepOutcome>, F)>;

pub(crate) fn remove_spent_entities(
    mut commands: Commands,
    mut network: ResMut<NetworkEntities>,
    If(tables): If<Res<ClientPhysicsTables>>,
    If(columns): If<Res<ColumnStore>>,
    items: Stepped<(&'static ItemEntityStack, &'static StepOutcome)>,
    falling_blocks: Stepped<&'static AddEntityData>,
    primed: Stepped<&'static Fuse>,
    orbs: Stepped<&'static StepOutcome, With<OrbTarget>>,
) {
    let lowest = columns
        .extent()
        .map(|extent| f64::from(extent.min_section_y()) * SectionPos::SIZE as f64 - BELOW_WORLD);
    let below_world = |outcome: &StepOutcome| lowest.is_some_and(|lowest| outcome.start.y < lowest);
    let states = tables.tables().collision.len();

    let spent_items = items
        .iter()
        .filter_map(|(entity, client, age, (stack, outcome))| {
            let spent = holds_nothing(stack) || below_world(outcome);
            (ticked(&age) && spent).then_some((entity, client))
        });
    let spent_blocks = falling_blocks
        .iter()
        .filter_map(|(entity, client, age, data)| {
            (ticked(&age) && is_air(*data, states)).then_some((entity, client))
        });
    let burnt = primed.iter().filter_map(|(entity, client, age, fuse)| {
        (ticked(&age) && fuse.0 <= 0).then_some((entity, client))
    });
    let lost_orbs = orbs.iter().filter_map(|(entity, client, age, outcome)| {
        (ticked(&age) && below_world(outcome)).then_some((entity, client))
    });
    for (entity, client) in spent_items
        .chain(spent_blocks)
        .chain(burnt)
        .chain(lost_orbs)
    {
        if network.get(client.network_id) == Some(entity) {
            network.remove(client.network_id);
        }
        commands.entity(entity).despawn();
    }
}

fn holds_nothing(stack: &ItemEntityStack) -> bool {
    (stack.0.kind()).is_none_or(|kind| kind.0 == Item::Air.id().number())
}

fn is_air(data: AddEntityData, states: usize) -> bool {
    u16::try_from(data.0)
        .ok()
        .and_then(|number| BlockStateId::checked(number, states))
        .is_none_or(|state| state == BlockStateId::AIR)
}
