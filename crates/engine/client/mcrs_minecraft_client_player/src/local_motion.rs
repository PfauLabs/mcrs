use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{AttributeModifier, HomeSlot, Modifier, fold};
use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_engine_entity_data::{ReceivedData, ReceivedEntity, ReceivedTarget};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{AttributeInstances, Instance, InstanceModifier};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::{MotionAttributes, OrientationState};
use mcrs_minecraft_player_motion_state::{
    PlayerState, SneakingSpeed, SprintSpeed, Teleport, WalkingSpeed, apply_teleport,
};
use mcrs_minecraft_pose::{Dimensions, Pose};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_minecraft_resource::ResourceLocation;

use crate::apply_entity_data::apply_entity_data;
use crate::local_player::{LastSentInput, Sprint};
use mcrs_minecraft_client_session::{
    AcceptedEntityData, JoinedGame, LocalPlayer, LocalPlayerSpawned, initial_entity_data,
};

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct LocalMotion(pub PlayerState);

#[must_use]
pub fn local_dimensions(motion: Option<&LocalMotion>) -> Dimensions {
    motion.map_or(Pose::Standing.player_dimensions(), |motion| {
        motion.0.attributes.player_dimensions(motion.0.pose)
    })
}

pub fn teleport_local_player(
    teleport: &Teleport,
    mut motion: Mut<LocalMotion>,
    mut transform: Mut<PhysicsTransform>,
    mut velocity: Mut<Velocity>,
) {
    let mut state = motion.0;
    let mut rotation =
        OrientationState::facing(transform.rotation.yaw(), transform.rotation.pitch());
    apply_teleport(&mut state.body, &mut rotation, teleport);
    transform.set_if_neq(PhysicsTransform {
        translation: state.body.position,
        rotation: Rotation::new(rotation.yaw, rotation.pitch),
    });
    if velocity.0 != state.body.velocity {
        velocity.0 = state.body.velocity;
    }
    motion.set_if_neq(LocalMotion(state));
}

pub(crate) fn on_set_entity_data(
    event: On<AcceptedEntityData>,
    connections: Query<&JoinedGame>,
    received: Res<ReceivedData>,
    mut player: Query<(Entity, &mut LocalMotion, &mut SyncedData), With<LocalPlayer>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let own = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0);
    if !own {
        return;
    }
    let Ok((id, motion, mut held)) = player.single_mut() else {
        return;
    };
    let entries = &packet.metadata.0;
    let mut synced = *held;
    apply_entity_data(&mut synced, EntityType::Player, entries);
    held.set_if_neq(synced);
    received.receive(
        EntityType::Player,
        entries,
        &mut ReceivedEntity::new(ReceivedTarget::Own, commands.entity(id)),
    );
    let sends_pose = entries
        .iter()
        .any(|entry| entry.index == POSE && matches!(entry.value, MetaDataValue::Pose(_)));
    if sends_pose {
        motion
            .map_unchanged(|motion| &mut motion.0.pose)
            .set_if_neq(synced.pose);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Speeds {
    walking: f64,
    sprint: f64,
}

pub(crate) fn on_local_player_spawned(
    event: On<LocalPlayerSpawned>,
    player: Query<(&PlayerGameMode, &PhysicsTransform)>,
    mut commands: Commands,
) {
    if let Ok((mode, transform)) = player.get(event.entity) {
        let mut player = commands.entity(event.entity);
        player.insert((
            LocalMotion::spawned(mode.0, transform.translation),
            LastSentInput::default(),
        ));
        if !event.spawn.kept().entity_data() {
            player.insert((SyncedData::default(), initial_entity_data()));
        }
    }
}

impl LocalMotion {
    pub(crate) fn spawned(mode: GameMode, position: DVec3) -> Self {
        Self(PlayerState {
            flight0: mode.always_flies(),
            ..PlayerState::new(position)
        })
    }
}

pub fn write_motion_inputs(
    mut players: Populated<
        (
            &mut LocalMotion,
            &Attributes,
            &Sprint,
            &Abilities,
            &AbilitySpeeds,
        ),
        (
            With<LocalPlayer>,
            Or<(
                Changed<Attributes>,
                Changed<Sprint>,
                Changed<Abilities>,
                Changed<AbilitySpeeds>,
                Added<LocalMotion>,
            )>,
        ),
    >,
) {
    for (mut motion, attributes, sprint, abilities, ability_speeds) in &mut players {
        let instances = attributes.instances();
        let mut next = motion.0;
        let speeds = speeds(instances, *sprint).unwrap_or(Speeds {
            walking: next.walking_speed.0,
            sprint: next.sprint_speed.0,
        });
        next.attributes = MotionAttributes::of(instances);
        next.walking_speed = WalkingSpeed(speeds.walking);
        next.sneaking_speed = SneakingSpeed(
            instances
                .value(Attribute::SneakingSpeed)
                .unwrap_or(next.sneaking_speed.0),
        );
        next.sprint_speed = SprintSpeed(speeds.sprint);
        next.may_fly = abilities.may_fly;
        next.flight_speed = ability_speeds.flying;
        motion.set_if_neq(LocalMotion(next));
    }
}

fn speeds(instances: &AttributeInstances, sprint: Sprint) -> Option<Speeds> {
    let current = instances.value(Attribute::MovementSpeed)?;
    let speeds = if sprint.active {
        Speeds {
            walking: value_replacing(
                instances,
                Attribute::MovementSpeed,
                SPRINT_MODIFIER.id,
                None,
            )?,
            sprint: current,
        }
    } else {
        Speeds {
            walking: current,
            sprint: value_replacing(
                instances,
                Attribute::MovementSpeed,
                SPRINT_MODIFIER.id,
                Some(SPRINT_MODIFIER),
            )?,
        }
    };
    Some(speeds)
}

fn value_replacing(
    instances: &AttributeInstances,
    attribute: Attribute,
    id: ResourceLocation<'_>,
    replacement: Option<AttributeModifier<'static>>,
) -> Option<f64> {
    let base = instances.base(attribute)?;
    let modifiers: &[InstanceModifier] = instances
        .set()
        .instance(attribute)
        .map_or(&[], Instance::modifiers);
    let appended = replacement.map(Modifier::from);
    let kept = modifiers
        .iter()
        .filter(move |kept| kept.id() != id)
        .map(|kept| Modifier {
            operation: kept.operation(),
            amount: kept.amount(),
            slot: HomeSlot::from(kept.id()),
        });
    let value = fold(base, kept.chain(appended));
    Some(attribute.definition().range.clamp(value))
}
