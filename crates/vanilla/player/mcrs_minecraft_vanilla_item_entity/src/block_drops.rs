use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut};
use mcrs_minecraft_engine_block_update::BlockDropsRolled;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_minecraft_vanilla_item_launch::ReleaseDrops;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Event, Debug)]
pub struct BlockDestroyDrops {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub breaker: Option<Entity>,
    pub stacks: Vec<Entity>,
}

#[derive(Resource, Default)]
pub(crate) struct RolledDrops(MessageCursor<BlockDropsRolled>);

pub(crate) fn release_block_drops(
    rolled: Res<Messages<BlockDropsRolled>>,
    mut read: ResMut<RolledDrops>,
    mut commands: Commands,
) {
    for drops in read.0.read(&rolled) {
        let stacks = drops
            .stacks
            .iter()
            .map(|stack| commands.spawn_stack(stack.clone()).id())
            .collect();
        commands.queue(ReleaseDrops {
            event: BlockDestroyDrops {
                at: drops.at,
                state: drops.state,
                breaker: drops.breaker,
                stacks,
            },
            stacks: |drops| &drops.stacks,
            launch: Launch {
                source: BirthSource::Block(drops.at),
                form: Form::Block(drops.at.as_dvec3()),
                values: ItemEntity::with_pickup_delay(Cause::BlockDrop.pickup_delay()),
            },
        });
    }
}
