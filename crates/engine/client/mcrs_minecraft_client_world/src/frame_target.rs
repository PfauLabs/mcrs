use bevy::prelude::*;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity_visual::HostEntity;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_kind::has_kind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_entity_visual::{ClientEntity, EntityFormQuery, entity_size};
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;

use crate::block_target::{EntityBox, Reach, Target, target};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, local_dimensions};
use mcrs_minecraft_client_session::{LocalPlayer, look_direction};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTarget(pub Option<Target>);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameTargetSystems;

pub type Targets = (
    Entity,
    &'static ClientEntity,
    &'static PhysicsTransform,
    Option<&'static ShownHealth>,
    EntityFormQuery,
    &'static EntityType,
);

const fn is_aimable(kind: EntityType) -> bool {
    has_kind(kind)
        && !matches!(
            kind,
            EntityType::Item
                | EntityType::ExperienceOrb
                | EntityType::TextDisplay
                | EntityType::BlockDisplay
                | EntityType::ItemDisplay
                | EntityType::ItemFrame
                | EntityType::GlowItemFrame
        )
}

pub type Pickable = (Without<LocalPlayer>, Without<HostEntity>);

#[must_use]
pub fn pick(
    transform: &PhysicsTransform,
    motion: Option<&LocalMotion>,
    reach: Reach,
    blocks: &BlockDefinitions,
    store: &ColumnStore,
    targets: &Query<Targets, Pickable>,
) -> Option<Target> {
    let eye = local_dimensions(motion).eye(transform.translation);
    let rotation = transform.rotation;
    let direction = look_direction(rotation.yaw(), rotation.pitch())
        .as_dvec3()
        .normalize();
    let boxes = targets
        .iter()
        .filter_map(|(entity, _, transform, health, form, &kind)| {
            if !is_aimable(kind) || health.is_some_and(|health| health.is_dying()) {
                return None;
            }
            let size = entity_size(kind, form.into());
            let aabb = Aabb::of_entity(transform.translation, size.width, size.height);
            Some(EntityBox {
                entity,
                min: aabb.min,
                max: aabb.max,
            })
        });
    target(
        eye,
        direction,
        reach,
        |pos| {
            let state = store.block_or_air(pos);
            blocks.shape(blocks.state(state).selection_shape)
        },
        boxes,
    )
}

pub(crate) fn aim_frame(
    player: Single<
        (
            &PhysicsTransform,
            Option<&LocalMotion>,
            Option<&Attributes>,
            &mut FrameTarget,
        ),
        With<LocalPlayer>,
    >,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
    targets: Query<Targets, Pickable>,
) {
    let (transform, motion, attributes, mut frame) = player.into_inner();
    let reach = attributes
        .map(Attributes::instances)
        .and_then(Reach::from_instances);
    let target = match (reach, blocks, store) {
        (Some(reach), Some(blocks), Some(store)) => {
            pick(transform, motion, reach, &blocks.0, &store, &targets)
        }
        _ => None,
    };
    frame.set_if_neq(FrameTarget(target));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy::math::DVec3;
    use mcrs_minecraft_block::definition::build_block_definitions;
    use mcrs_minecraft_engine_entity_visual::host_living_entity;
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_entity::attribute_bases;
    use mcrs_minecraft_entity_attribute::AttributeInstances;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_entity_visual::{ClientEntity, Motion};
    use mcrs_minecraft_motion_state::Rotation;
    use mcrs_minecraft_protocol::uuid::Uuid;

    use super::*;
    use crate::block_target::EntityHit;
    use crate::client_world_plugin::ClientWorldPlugin;

    #[test]
    fn a_host_entity_at_the_eye_is_never_the_target() {
        let (definitions, _) = build_block_definitions::<&str>(&[], Vec::new()).unwrap();
        let mut app = App::new();
        app.add_plugins(ClientWorldPlugin)
            .insert_resource(Blocks(Arc::new(definitions)))
            .init_resource::<ColumnStore>();
        let player = app
            .world_mut()
            .spawn((LocalPlayer, PhysicsTransform::from_translation(DVec3::ZERO)))
            .id();
        spawn_attributes(
            app.world_mut().commands().entity(player),
            AttributeInstances::new(attribute_bases(EntityType::Player).unwrap()),
        );
        app.world_mut().flush();
        let host = host_living_entity(
            EntityType::Player,
            Uuid::from_u128(2),
            PhysicsTransform::default(),
        )
        .unwrap();
        app.world_mut().spawn(host);
        app.update();
        assert_eq!(app.world().get::<FrameTarget>(player).unwrap().0, None);
    }

    #[test]
    fn chr_show_001_the_frame_target_follows_the_view_in_each_frame() {
        let (definitions, _) = build_block_definitions::<&str>(&[], Vec::new()).unwrap();
        let mut app = App::new();
        app.add_plugins(ClientWorldPlugin)
            .insert_resource(Blocks(Arc::new(definitions)))
            .init_resource::<ColumnStore>();
        let player = app
            .world_mut()
            .spawn((LocalPlayer, PhysicsTransform::from_translation(DVec3::ZERO)))
            .id();
        spawn_attributes(
            app.world_mut().commands().entity(player),
            AttributeInstances::new(attribute_bases(EntityType::Player).unwrap()),
        );
        app.world_mut().flush();
        let pig = app
            .world_mut()
            .spawn((
                ClientEntity {
                    network_id: 1,
                    uuid: Uuid::from_u128(1),
                },
                EntityType::Pig,
                PhysicsTransform::from_translation(DVec3::new(0.0, 1.0, 2.0)),
                Motion::new(PhysicsTransform::default(), DVec3::ZERO),
            ))
            .id();
        let target = |app: &mut App| {
            app.update();
            app.world().get::<FrameTarget>(player).unwrap().0
        };
        assert!(matches!(
            target(&mut app),
            Some(Target::Entity(EntityHit { entity, .. })) if entity == pig
        ));
        app.world_mut()
            .get_mut::<PhysicsTransform>(player)
            .unwrap()
            .rotation = Rotation::new(180.0, 0.0);
        assert_eq!(target(&mut app), None);
    }
}
