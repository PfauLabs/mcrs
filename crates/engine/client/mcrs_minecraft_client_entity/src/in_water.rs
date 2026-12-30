use bevy_ecs::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::{boat_passenger_in_water, entity_in_water};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_entity_visual::HostOf;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, EntityForm, EntityFormQuery, Motion, is_boat};
use mcrs_minecraft_motion_state::{Age, Transform};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;

pub(crate) fn probe_in_water(
    blocks: Res<Blocks>,
    store: Res<ColumnStore>,
    riding: Query<&Riding>,
    vehicles: Query<(&EntityType, &Transform)>,
    mut entities: Populated<
        (
            Entity,
            Ref<Age>,
            &EntityType,
            &Transform,
            EntityFormQuery,
            Option<&HostOf>,
            &mut Motion,
        ),
        With<ClientEntity>,
    >,
) {
    let read = |pos: BlockPos| store.block(pos).ok();
    for (entity, age, &kind, transform, form, host, motion) in &mut entities {
        if !ticked(&age) {
            continue;
        }
        let position = if kind == EntityType::Item {
            transform.translation
        } else {
            motion.previous.translation
        };
        let rider = host.map_or(entity, |host| host.0);
        let boat = riding
            .get(rider)
            .and_then(|vehicle| vehicles.get(vehicle.0))
            .ok()
            .filter(|&(&vehicle, _)| is_boat(vehicle))
            .map(|(&vehicle, at)| {
                let size = EntitySize::of(vehicle);
                Aabb::of_entity(at.translation, size.width, size.height)
            });
        let in_water = EntityForm::from(form).dimensions(kind).is_some_and(|size| {
            let bounds = Aabb::of_entity(position, size.width, size.height);
            match boat {
                Some(boat) => boat_passenger_in_water(
                    &blocks,
                    (bounds.min, bounds.max),
                    (boat.min, boat.max),
                    read,
                ),
                None => entity_in_water(&blocks, bounds.min, bounds.max, read),
            }
        });
        motion
            .map_unchanged(|motion| &mut motion.in_water)
            .set_if_neq(in_water);
    }
}
