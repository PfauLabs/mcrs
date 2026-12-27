use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_engine_entity::{Riding, Transform as PhysicsTransform};
use mcrs_minecraft_engine_entity_visual::HostEntity;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys::REDIRECTABLE_PROJECTILE;
use mcrs_minecraft_entity_visual::{BodyTicks, ClientEntity, Equipment, Motion, SyncedData};
use mcrs_minecraft_item::PaintingVariantValue;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::block_target::{EntityBox, Reach, Target, contains, target};
use crate::online_players::OnlinePlayers;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, local_dimensions};
use mcrs_minecraft_client_session::{LocalPlayer, look_direction};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTarget(pub Option<Target>);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameTargetSystems;

type Body = (
    Entity,
    &'static ClientEntity,
    &'static Motion,
    &'static SyncedData,
    &'static BodyTicks,
);

type Pickable = (Without<LocalPlayer>, Without<HostEntity>);

#[derive(SystemParam)]
pub struct Targets<'w, 's> {
    pub bodies: Query<'w, 's, Body, Pickable>,
    player: Query<'w, 's, Entity, With<LocalPlayer>>,
    riding: Query<'w, 's, &'static Riding>,
    equipment: Query<'w, 's, &'static Equipment>,
    online: Res<'w, OnlinePlayers>,
    registries: Option<Res<'w, CurrentRegistries>>,
}

impl Targets<'_, '_> {
    fn boxes(&self, eye: DVec3) -> impl Iterator<Item = EntityBox> {
        let own_root = self
            .player
            .single()
            .ok()
            .map(|player| self.riding.root_ancestor(player));
        let redirectable = self.registries.as_ref().and_then(|registries| {
            let tags = registries.tags::<EntityType>()?;
            let tag = tags.id(REDIRECTABLE_PROJECTILE)?;
            Some((tags, tag))
        });
        let paintings = self
            .registries
            .as_ref()
            .and_then(|registries| registries.registry::<PaintingVariantValue>());
        self.bodies
            .iter()
            .filter_map(move |(entity, client, motion, data, ticks)| {
                if client.kind == EntityType::Player && self.online.is_spectator(client.uuid) {
                    return None;
                }
                let radius = client.pick_radius(data, |kind| {
                    redirectable
                        .as_ref()
                        .is_some_and(|(tags, tag)| tags.contains(*tag, kind.id()))
                })?;
                let bounds = client
                    .bounds(data, *ticks, motion.current.position, paintings)?
                    .inflate(DVec3::splat(radius));
                let is_hit = if contains(eye, bounds.min, bounds.max) {
                    !self.is_filled_cube(entity, client.kind)
                } else {
                    own_root != Some(self.riding.root_ancestor(entity))
                };
                is_hit.then_some(EntityBox {
                    entity,
                    min: bounds.min,
                    max: bounds.max,
                })
            })
    }

    fn is_filled_cube(&self, entity: Entity, kind: EntityType) -> bool {
        kind == EntityType::SulfurCube
            && self
                .equipment
                .get(entity)
                .is_ok_and(|equipment| equipment.get(EquipmentSlot::Body).is_some())
    }
}

#[must_use]
pub fn pick(
    transform: &PhysicsTransform,
    motion: Option<&LocalMotion>,
    reach: Reach,
    blocks: &BlockDefinitions,
    store: &ColumnStore,
    targets: &Targets,
) -> Option<Target> {
    let eye = local_dimensions(motion).eye(transform.translation);
    let rotation = transform.rotation;
    let direction = look_direction(rotation.yaw(), rotation.pitch())
        .as_dvec3()
        .normalize();
    target(
        eye,
        direction,
        reach,
        |pos| {
            let state = store.block_or_air(pos);
            blocks.shape(blocks.state(state).selection_shape)
        },
        targets.boxes(eye),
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
    targets: Targets,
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

    use mcrs_minecraft_block::definition::build_block_definitions;
    use mcrs_minecraft_engine_entity::Rotation;
    use mcrs_minecraft_engine_entity_visual::host_living_entity;
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_entity::attribute_bases;
    use mcrs_minecraft_entity_attribute::AttributeInstances;
    use mcrs_minecraft_entity_visual::Placement;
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
            Placement::new(DVec3::ZERO, 0.0, 0.0),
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
                    kind: EntityType::Pig,
                },
                Motion::new(
                    Placement::new(DVec3::new(0.0, 1.0, 2.0), 0.0, 0.0),
                    DVec3::ZERO,
                ),
                SyncedData::default(),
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
