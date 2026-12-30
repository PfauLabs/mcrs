use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity_data::insert_kind;
use mcrs_minecraft_engine_entity_motion::insert_missing_motion;
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_replication::SpawnLook;
use mcrs_voxel::BlockPos;

use crate::Falling;

pub(crate) fn complete_falling_block(
    add: On<Add<Falling>>,
    falls: Query<(&Falling, &Transform)>,
    mut commands: Commands,
) {
    let entity = add.event().entity;
    let Ok((Falling { fall, .. }, transform)) = falls.get(entity) else {
        return;
    };
    let mut falling_block = commands.entity(entity);
    falling_block.insert_if_new(Appearance {
        look: SpawnLook::FallingBlock {
            state: fall.carried,
            start: BlockPos::from(fall.start),
        },
    });
    insert_missing_motion(
        falling_block.reborrow(),
        EntityType::FallingBlock,
        transform,
    );
    insert_kind(falling_block, EntityType::FallingBlock);
}
