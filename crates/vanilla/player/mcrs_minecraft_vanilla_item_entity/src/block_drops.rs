use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_block_update::BlockDropsRolled;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_vanilla_item_launch::DropStacks;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_minecraft_vanilla_item_launch::ReleaseDrops;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Event, Debug)]
pub struct BlockDestroyDrops {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub breaker: Option<Entity>,
    pub stacks: DropStacks,
}

pub(crate) fn release_block_drops(
    mut rolled: MessageReader<BlockDropsRolled>,
    mut commands: Commands,
) {
    for drops in rolled.read() {
        let mut stacks = DropStacks::default();
        for stack in &drops.stacks {
            stacks.push(commands.spawn_stack(stack.clone()).id());
        }
        commands.queue(ReleaseDrops {
            event: BlockDestroyDrops {
                at: drops.at,
                state: drops.state,
                breaker: drops.breaker,
                stacks,
            },
            stacks: |drops| &mut drops.stacks,
            launch: Launch {
                source: BirthSource::Block(drops.at),
                form: Form::Block(drops.at.as_dvec3()),
                values: ItemEntity::with_pickup_delay(Cause::BlockDrop.pickup_delay()),
            },
        });
    }
}
