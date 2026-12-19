use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_block::eye_position;
use mcrs_minecraft_engine_block::in_reach;
use mcrs_minecraft_engine_block::reach;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PickBlockRequest;
use mcrs_minecraft_player_holders::PlayerInventoryAction;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::BlockVolume;

use crate::BlockPickItems;
use crate::adventure_rules::AdventureRules;
use crate::pick_components::{DataCopy, PickNames, needs_block_entity};

type PickerItem<'a> = (
    &'a PlayerGameMode,
    PlayerBody,
    &'a InDimension,
    &'a Transform,
);

pub(crate) fn pick_blocks(
    mut requests: MessageReader<PickBlockRequest>,
    pickers: Query<PickerItem>,
    world: WorldView,
    blocks: Option<Res<Blocks>>,
    items: Option<Res<Items>>,
    table_of_items: Option<Res<ItemTable>>,
    registries: Option<Res<CurrentRegistries>>,
    block_entities: AdventureRules,
    mut table: Local<Option<BlockPickItems>>,
    mut commands: Commands,
) {
    let (Some(blocks), Some(items), Some(item_table), Some(registries)) =
        (blocks, items, table_of_items, registries)
    else {
        requests.clear();
        return;
    };
    let table = table.get_or_insert_with(|| BlockPickItems::new(&blocks, &items));
    for request in requests.read() {
        let Ok((mode, body, dimension, transform)) = pickers.get(request.player) else {
            continue;
        };
        if mode.0 == GameMode::Spectator {
            continue;
        }
        let eye = eye_position(transform.translation, body.dimensions());
        if !reach(body.attributes.map(Attributes::instances))
            .is_some_and(|limit| in_reach(eye, request.pos, limit))
        {
            continue;
        }
        let Some(state) = world
            .get(dimension.0)
            .and_then(|view| view.block(request.pos).ok())
        else {
            continue;
        };
        let Some(item) = table.item_of(&blocks, state) else {
            continue;
        };
        let copy = if request.include_data && mode.0 == GameMode::Creative {
            DataCopy::With
        } else {
            DataCopy::Without
        };
        let entity = blocks
            .owner(state)
            .filter(|block| {
                needs_block_entity(
                    block.identifier.as_str().trim_start_matches("minecraft:"),
                    copy,
                )
            })
            .and_then(|_| block_entities.saved_block_entity(dimension.0, request.pos));
        let names = PickNames {
            blocks: &blocks,
            items: &items,
            table: &item_table,
            registries: &registries,
        };
        let stack = match names.stack(item, state, entity.as_ref(), copy) {
            Ok(stack) => stack,
            Err(error) => {
                tracing::warn!("a picked block did not make an item stack: {error}");
                continue;
            }
        };
        let action = PlayerInventoryAction {
            player: request.player,
            kind: InventoryActionKind::PickItem(stack),
        };
        commands.write_message(action.clone());
        commands.trigger(action);
    }
}
