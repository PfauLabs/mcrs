use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_block_update::ItemDropped;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::ItemEntity;

use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Launch;

pub(crate) fn launch_block_drops(mut dropped: MessageReader<ItemDropped>, mut commands: Commands) {
    for drop in dropped.read() {
        commands.spawn_stack(drop.stack.clone()).launch(Launch {
            source: BirthSource::Block(drop.at),
            form: Form::Block(drop.at.as_dvec3()),
            values: ItemEntity {
                pickup_delay: Cause::BlockDrop.pickup_delay(),
                ..ItemEntity::default()
            },
            owner: None,
        });
    }
}
