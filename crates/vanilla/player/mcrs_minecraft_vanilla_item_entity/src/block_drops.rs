use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::MessageMutator;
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
    mut rolled: MessageMutator<BlockDropsRolled>,
    mut commands: Commands,
) {
    for drops in rolled.read() {
        let &mut BlockDropsRolled {
            at, state, breaker, ..
        } = drops;
        let stacks = drops
            .stacks
            .drain(..)
            .map(|stack| commands.spawn_stack(stack).id())
            .collect();
        commands.queue(ReleaseDrops {
            stacks,
            event: move |stacks| BlockDestroyDrops {
                at,
                state,
                breaker,
                stacks,
            },
            held: |drops: &mut BlockDestroyDrops| &mut drops.stacks,
            launch: Launch {
                source: BirthSource::Block(at),
                form: Form::Block(at.as_dvec3()),
                values: ItemEntity::with_pickup_delay(Cause::BlockDrop.pickup_delay()),
            },
        });
    }
}
