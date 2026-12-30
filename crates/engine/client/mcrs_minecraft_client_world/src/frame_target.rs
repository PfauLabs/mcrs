use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_section::{LargestEntity, SectionSearch};
use mcrs_minecraft_entity::is_aimable;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys;
use mcrs_minecraft_entity_visual::{
    ClientEntity, EntityForm, EntityFormQuery, Equipment, KindData, KindTicks, entity_box,
};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::block_target::{EntityBox, Reach, Target, target};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, local_dimensions};
use mcrs_minecraft_client_session::{LocalPlayer, look_direction};

const DEFLECT_PICK_RADIUS: f64 = 1.0;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTarget(pub Option<Target>);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameTargetSystems;

pub type Targets = (
    Entity,
    &'static ClientEntity,
    &'static PhysicsTransform,
    Option<&'static Equipment>,
    (EntityFormQuery, &'static KindTicks),
    &'static EntityType,
);

pub type Pickable = Without<LocalPlayer>;

#[derive(SystemParam)]
pub struct AimTargets<'w, 's> {
    pub entities: Query<'w, 's, Targets, Pickable>,
    riding: Query<'w, 's, &'static Riding>,
    registries: Option<Res<'w, CurrentRegistries>>,
    search: SectionSearch<'w, 's>,
    largest: Res<'w, LargestEntity>,
    boxes: Local<'s, Vec<EntityBox>>,
}

impl AimTargets<'_, '_> {
    #[must_use]
    pub fn pick(
        &mut self,
        player: Entity,
        transform: &PhysicsTransform,
        motion: Option<&LocalMotion>,
        attributes: Option<&Attributes>,
        reach: Reach,
        blocks: &BlockDefinitions,
        store: &ColumnStore,
    ) -> Option<Target> {
        let eye = local_dimensions(motion, attributes).eye(transform.translation);
        let rotation = transform.rotation;
        let direction = look_direction(rotation.yaw(), rotation.pitch())
            .as_dvec3()
            .normalize();
        let Self {
            entities,
            riding,
            registries,
            search,
            largest,
            boxes,
        } = self;
        let margin = DVec3::splat(DEFLECT_PICK_RADIUS);
        let end = eye + direction * reach.ray_length();
        let (low, high) = largest.positions_touching(eye.min(end) - margin, eye.max(end) + margin);
        let root = riding.root_ancestor(player);
        let tags = registries
            .as_ref()
            .and_then(|registries| registries.tags::<EntityType>());
        let redirectable = tags
            .as_ref()
            .and_then(|tags| tags.id(entity_type_tag_keys::REDIRECTABLE_PROJECTILE));
        search.entities_of_sections_in(low, high, |found| {
            let Ok((entity, _, transform, equipment, (form, ticks), &kind)) = entities.get(found)
            else {
                return;
            };
            let is_redirectable = tags
                .as_ref()
                .zip(redirectable)
                .is_some_and(|(tags, tag)| tags.contains(tag, kind.into()));
            let form = EntityForm::from(form);
            if form.kind_data == Some(KindData::Marker(true))
                || !(is_aimable(kind) || is_redirectable)
            {
                return;
            }
            let radius = if is_redirectable || kind == EntityType::ShulkerBullet {
                DEFLECT_PICK_RADIUS
            } else {
                0.0
            };
            let Aabb { min, max } =
                entity_box(kind, form, ticks, transform.translation).inflate(DVec3::splat(radius));
            let is_hit = if eye.cmpge(min).all() && eye.cmple(max).all() {
                kind != EntityType::SulfurCube
                    || equipment.is_none_or(|worn| worn.get(EquipmentSlot::Body).is_none())
            } else {
                riding.root_ancestor(entity) != root
            };
            if is_hit {
                boxes.push(EntityBox { entity, min, max });
            }
        });
        target(
            eye,
            direction,
            reach,
            |pos| {
                let state = store.block_or_air(pos);
                blocks.shape(blocks.state(state).selection_shape)
            },
            boxes.drain(..),
        )
    }
}

pub(crate) fn aim_frame(
    player: Single<
        (
            Entity,
            &PhysicsTransform,
            Option<&LocalMotion>,
            Option<&Attributes>,
            &mut FrameTarget,
        ),
        With<LocalPlayer>,
    >,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
    mut targets: AimTargets,
) {
    let (entity, transform, motion, attributes, mut frame) = player.into_inner();
    let reach = attributes
        .map(Attributes::instances)
        .and_then(Reach::from_instances);
    let target = match (reach, blocks, store) {
        (Some(reach), Some(blocks), Some(store)) => targets.pick(
            entity, transform, motion, attributes, reach, &blocks.0, &store,
        ),
        _ => None,
    };
    frame.set_if_neq(FrameTarget(target));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mcrs_minecraft_block::definition::build_block_definitions;
    use mcrs_minecraft_engine_entity_visual::host_living_entity;
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_entity::attribute_bases;
    use mcrs_minecraft_entity_attribute::AttributeInstances;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_entity_value::ShownHealth;
    use mcrs_minecraft_entity_visual::Motion;
    use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
    use mcrs_minecraft_motion_state::Rotation;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_registry_fixtures::test_registries;

    use super::*;
    use crate::block_target::EntityHit;
    use crate::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_client_column::Column;
    use mcrs_minecraft_client_column_cache::ColumnChange;
    use mcrs_minecraft_client_session_fixtures::air_section;
    use mcrs_voxel::ColumnPos;

    fn aiming_player() -> (App, Entity) {
        let (definitions, _) = build_block_definitions::<&str>(&[], Vec::new()).unwrap();
        let mut app = App::new();
        app.add_plugins(ClientWorldPlugin)
            .insert_resource(Blocks(Arc::new(definitions)))
            .init_resource::<ColumnStore>();
        app.world_mut().write_message(ColumnChange::Arrived(
            ColumnPos::new(0, 0),
            Arc::new(Column::unlit(0, vec![air_section(0)])),
        ));
        app.world_mut().run_schedule(FixedUpdate);
        let player = app
            .world_mut()
            .spawn((LocalPlayer, PhysicsTransform::from_translation(DVec3::ZERO)))
            .id();
        spawn_attributes(
            app.world_mut().commands().entity(player),
            AttributeInstances::new(attribute_bases(EntityType::Player).unwrap()),
        );
        app.world_mut().flush();
        (app, player)
    }

    #[derive(Clone, Copy, Debug)]
    enum State {
        Plain,
        Dying,
        Kind(KindData),
        Worn,
        Vehicle,
        FellowRider,
    }

    #[test]
    fn cbk_tgt_009_the_candidates_are_the_aimable_entities() {
        const AT_EYE: f64 = 0.0;
        const AHEAD: f64 = 2.0;
        for (kind, state, z, is_target) in [
            (EntityType::Zombie, State::Plain, AHEAD, true),
            (EntityType::Zombie, State::Dying, AHEAD, true),
            (EntityType::EnderDragon, State::Plain, AHEAD, false),
            (EntityType::OakBoat, State::Plain, AHEAD, true),
            (EntityType::Minecart, State::Plain, AHEAD, true),
            (EntityType::EndCrystal, State::Plain, AHEAD, true),
            (EntityType::Item, State::Plain, AHEAD, false),
            (EntityType::Arrow, State::Plain, AHEAD, false),
            (EntityType::TextDisplay, State::Plain, AHEAD, false),
            (EntityType::ItemFrame, State::Plain, AHEAD, false),
            (EntityType::ArmorStand, State::Plain, AHEAD, true),
            (
                EntityType::ArmorStand,
                State::Kind(KindData::Marker(true)),
                AHEAD,
                false,
            ),
            (EntityType::Fireball, State::Plain, 3.9, true),
            (EntityType::ShulkerBullet, State::Plain, 3.9, true),
            (EntityType::EndCrystal, State::Plain, 4.1, false),
            (EntityType::Horse, State::Vehicle, AHEAD, false),
            (EntityType::Horse, State::Vehicle, AT_EYE, true),
            (EntityType::Pig, State::FellowRider, AHEAD, false),
            (EntityType::SulfurCube, State::Plain, AT_EYE, true),
            (EntityType::SulfurCube, State::Worn, AT_EYE, false),
            (EntityType::SulfurCube, State::Worn, AHEAD, true),
        ] {
            let (mut app, player) = aiming_player();
            app.insert_resource(CurrentRegistries::new(test_registries().clone()));
            let world = app.world_mut();
            let at = PhysicsTransform::from_translation(DVec3::new(0.0, 1.3, z));
            let candidate = world
                .spawn((
                    ClientEntity {
                        network_id: 1,
                        uuid: Uuid::from_u128(1),
                    },
                    kind,
                    at,
                    Motion::new(at, DVec3::ZERO),
                ))
                .id();
            match state {
                State::Plain => {}
                State::Dying => {
                    world.entity_mut(candidate).insert(ShownHealth(0.0));
                }
                State::Kind(data) => {
                    world.entity_mut(candidate).insert(data);
                }
                State::Worn => {
                    let mut worn = Equipment::default();
                    worn.set(
                        EquipmentSlot::Body,
                        Some(ItemTemplate::new(Kind(1), Count::ONE)),
                    );
                    world.entity_mut(candidate).insert(worn);
                }
                State::Vehicle => {
                    world.entity_mut(player).insert(Riding(candidate));
                }
                State::FellowRider => {
                    let vehicle = world.spawn_empty().id();
                    world.entity_mut(player).insert(Riding(vehicle));
                    world.entity_mut(candidate).insert(Riding(vehicle));
                }
            }
            app.update();
            let hit = match app.world().get::<FrameTarget>(player).unwrap().0 {
                Some(Target::Entity(hit)) => Some(hit.entity),
                _ => None,
            };
            assert_eq!(
                hit,
                is_target.then_some(candidate),
                "{kind:?} {state:?} at {z}"
            );
        }
    }

    #[test]
    fn a_host_entity_at_the_eye_is_never_the_target() {
        let (mut app, player) = aiming_player();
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
        let (mut app, player) = aiming_player();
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
