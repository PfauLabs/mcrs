use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{AttributeModifier, HomeSlot, Modifier, fold};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity::{EntityTypeData, SPRINT_MODIFIER};
use mcrs_minecraft_entity_attribute::{AttributeInstances, Instance, InstanceModifier};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::{Abilities, GameMode};
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_player_motion_state::{PlayerState, SprintSpeed};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLogin, ClientboundRespawn, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_minecraft_resource::ResourceLocation;

use crate::apply_entity_data::apply_entity_data;
use crate::local_player::{LastSentInput, Sprint};
use mcrs_minecraft_client_session::{JoinedGame, Player};

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct LocalMotion(pub PlayerState);

#[must_use]
pub fn eye_height(motion: Option<&LocalMotion>) -> f32 {
    motion.map_or(Pose::Standing.player_dimensions().eye_height, |motion| {
        let scale = motion.0.attributes.scale as f32;
        motion.0.pose.player_dimensions().scaled(scale).eye_height
    })
}

pub(crate) fn on_set_entity_data(
    event: On<Received<ClientboundSetEntityData<'static>>>,
    connections: Query<&JoinedGame>,
    mut player: Query<(&mut LocalMotion, &mut SyncedData), With<Player>>,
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
    let Ok((motion, mut synced)) = player.single_mut() else {
        return;
    };
    apply_entity_data(
        &mut synced,
        EntityTypeData::of(EntityType::Player),
        &packet.metadata.0,
    );
    let sends_pose = packet
        .metadata
        .0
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

pub(crate) fn on_login(
    event: On<Received<ClientboundLogin>>,
    player: Query<(Entity, &PhysicsTransform), With<Player>>,
    commands: Commands,
) {
    if let Some(login) = event.packet() {
        spawned(login.player_spawn_info.game_mode, player, commands);
    }
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    player: Query<(Entity, &PhysicsTransform), With<Player>>,
    commands: Commands,
) {
    if let Some(respawn) = event.packet() {
        spawned(respawn.player_spawn_info.game_mode, player, commands);
    }
}

fn spawned(
    mode: GameMode,
    player: Query<(Entity, &PhysicsTransform), With<Player>>,
    mut commands: Commands,
) {
    if let Ok((player, transform)) = player.single() {
        commands.entity(player).insert((
            LocalMotion::spawned(mode, transform.translation),
            SyncedData::default(),
            LastSentInput::default(),
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flight {
    Grounded,
    Flying,
}

#[must_use]
pub(crate) fn flight_after_change(mode: GameMode, flight: Flight) -> bool {
    match mode {
        GameMode::Survival | GameMode::Adventure => false,
        GameMode::Creative => flight == Flight::Flying,
        GameMode::Spectator => true,
    }
}

impl LocalMotion {
    pub(crate) fn spawned(mode: GameMode, position: DVec3) -> Self {
        Self(PlayerState {
            flight0: flight_after_change(mode, Flight::Grounded),
            ..PlayerState::new(position)
        })
    }
}

pub fn write_motion_inputs(
    mut players: Populated<
        (&mut LocalMotion, &AttributeInstances, &Sprint, &Abilities),
        (
            With<Player>,
            Or<(
                Changed<AttributeInstances>,
                Changed<Sprint>,
                Changed<Abilities>,
                Added<LocalMotion>,
            )>,
        ),
    >,
) {
    for (mut motion, instances, sprint, abilities) in &mut players {
        let mut next = motion.0;
        let speeds = speeds(instances, *sprint).unwrap_or(Speeds {
            walking: next.attributes.movement_speed,
            sprint: next.sprint_speed.0,
        });
        next.attributes = motion_attributes(instances, speeds.walking, next.attributes);
        next.sprint_speed = SprintSpeed(speeds.sprint);
        next.may_fly = abilities.may_fly;
        next.flight_speed = abilities.flying_speed;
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

fn motion_attributes(
    instances: &AttributeInstances,
    movement_speed: f64,
    current: MotionAttributes,
) -> MotionAttributes {
    let value = |attribute: Attribute, current: f64| instances.value(attribute).unwrap_or(current);
    MotionAttributes {
        gravity: value(Attribute::Gravity, current.gravity),
        step_height: value(Attribute::StepHeight, current.step_height),
        movement_speed,
        jump_strength: value(Attribute::JumpStrength, current.jump_strength),
        scale: value(Attribute::Scale, current.scale),
        sneaking_speed: value(Attribute::SneakingSpeed, current.sneaking_speed),
        movement_efficiency: value(Attribute::MovementEfficiency, current.movement_efficiency),
        water_movement_efficiency: value(
            Attribute::WaterMovementEfficiency,
            current.water_movement_efficiency,
        ),
        bounciness: value(Attribute::Bounciness, current.bounciness),
        friction_modifier: value(Attribute::FrictionModifier, current.friction_modifier),
        air_drag_modifier: value(Attribute::AirDragModifier, current.air_drag_modifier),
    }
}
