use bevy_ecs::entity::Entity;
use bevy_ecs::system::Commands;
use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_minecraft_vanilla_item_launch::ReleaseDrops;
use mcrs_voxel::BlockStateId;

use crate::FallingBlockDrops;
use crate::falling_block_rules::FallingBlockRules;

pub(crate) fn drop_item(
    mut commands: Commands<'_, '_>,
    rules: &FallingBlockRules,
    definitions: &BlockDefinitions,
    entity: Entity,
    carried: BlockStateId,
    position: DVec3,
    key: EntityUuid,
) {
    let stacks = rules
        .item_of(definitions, carried)
        .zip(Count::new(1))
        .into_iter()
        .map(|(kind, count)| commands.spawn_stack(ItemStack::new(kind, count)).id())
        .collect();
    commands.queue(ReleaseDrops {
        stacks,
        event: move |stacks| FallingBlockDrops {
            entity,
            state: carried,
            position,
            stacks,
        },
        held: |drops: &mut FallingBlockDrops| &mut drops.stacks,
        launch: Launch {
            source: BirthSource::Entity(key),
            form: Form::Default(position),
            values: ItemEntity::with_pickup_delay(Cause::BlockDrop.pickup_delay()),
        },
    });
}
