use bevy_ecs::{
    change_detection::DetectChanges, change_detection::DetectChangesMut, change_detection::Ref,
    entity::Entity, message::MessageWriter, observer::On, query::AnyOf, query::Has,
    query::QueryData, query::With, system::Query, system::Res, system::ResMut,
};
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_damage::{DamageSource, Hit, Vitals};
use mcrs_minecraft_engine_block::eye_position;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::{DamageRequest, PendingHits};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::{Transform, Velocity};
use mcrs_minecraft_engine_entity_motion_replication::{Appearance, NetworkIds};
use mcrs_minecraft_engine_entity_motion_state::{MotionKind, MotionState};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{
    ClientOnGround, PlayerBody, PlayerFileState, PlayerSprinting, PlayerSwimming, UnloadedClient,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_data_key::{damage_type_keys::PLAYER_ATTACK, registry_keys::DAMAGE_TYPE};
use mcrs_minecraft_entity_key::{Cause, EntityUuid, WriterKey};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundAttack;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::Text;

use crate::attack_knockback::{AttackKnockback, AttackKnockbacks};
use crate::attack_particles::PlayerFallState;
use crate::birth_tick::birth_tick;
use crate::ignores_attacks::ignores_attacks;
use crate::{attack_amount, in_attack_reach};

const FULL_STRENGTH: f32 = 0.9;
const HALF_TICK: f32 = 0.5;
const SPRINT_KNOCKBACK: f32 = 0.5;
const CRITICAL_MULTIPLIER: f32 = 1.5;

#[derive(QueryData)]
pub(crate) struct AttackerMotion {
    on_ground: Option<&'static ClientOnGround>,
    velocity: Option<&'static Velocity>,
    file_state: Option<&'static PlayerFileState>,
    swimming: Option<&'static PlayerSwimming>,
    fall: Option<&'static PlayerFallState>,
}

type Attackers<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Owner,
        &'static PlayerGameMode,
        &'static AttributeInstances,
        &'static mut AttackCounter,
        &'static Transform,
        PlayerBody,
        Ref<'static, PlayerSprinting>,
        AttackerMotion,
        Option<&'static Vitals>,
        Has<UnloadedClient>,
    ),
>;

type PlayerTargets<'w, 's> =
    Query<'w, 's, (&'static Transform, PlayerBody, Option<&'static Vitals>), With<Owner>>;

type OtherTargets<'w, 's> = Query<
    'w,
    's,
    (
        AnyOf<(&'static Appearance, &'static Mob)>,
        &'static MotionState,
        &'static MotionKind,
        Option<&'static Vitals>,
    ),
>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetClass {
    Invalid,
    Ignored,
    Attackable,
}

#[derive(Clone, Copy, Debug)]
struct Target {
    entity: Entity,
    kind: EntityType,
    alive: bool,
    living: bool,
    bounds: Aabb,
}

fn target_class(kind: EntityType) -> TargetClass {
    match kind {
        EntityType::Item
        | EntityType::ExperienceOrb
        | EntityType::Arrow
        | EntityType::SpectralArrow
        | EntityType::Trident => TargetClass::Invalid,
        EntityType::FallingBlock | EntityType::FireworkRocket | EntityType::EyeOfEnder => {
            TargetClass::Ignored
        }
        _ => TargetClass::Attackable,
    }
}

fn is_alive(vitals: Option<&Vitals>) -> bool {
    vitals.is_none_or(Vitals::is_alive)
}

fn find_target(
    id: i32,
    ids: &NetworkIds,
    players: &PlayerTargets,
    others: &OtherTargets,
) -> Option<Target> {
    let entity = ids.get(id)?;
    if let Ok((transform, body, vitals)) = players.get(entity) {
        let dimensions = body.dimensions();
        return Some(Target {
            entity,
            kind: EntityType::Player,
            alive: is_alive(vitals),
            living: vitals.is_some(),
            bounds: Aabb::of_body(transform.translation, dimensions.width, dimensions.height),
        });
    }
    let ((appearance, mob), MotionState(state), MotionKind(row), vitals) =
        others.get(entity).ok()?;
    let kind = mob
        .map(|mob| mob.kind)
        .or(appearance.map(|appearance| appearance.kind))?;
    Some(Target {
        entity,
        kind: kind.entity_type,
        alive: is_alive(vitals),
        living: vitals.is_some(),
        bounds: Aabb::of_body(
            state.body.position,
            row.dimensions.width,
            row.dimensions.height,
        ),
    })
}

#[derive(Clone, Copy, Debug)]
struct HitKind {
    amount: f32,
    critical: bool,
    sweep: bool,
}

fn classify_hit(
    strength: f32,
    base_amount: f32,
    sprinting: bool,
    motion: &AttackerMotionItem<'_, '_>,
    attributes: &AttributeInstances,
    target_living: bool,
) -> HitKind {
    let grounded = motion.on_ground.is_some_and(|ground| ground.0);
    let falling = motion.fall.is_some_and(|state| state.distance > 0.0)
        || motion
            .file_state
            .is_some_and(|state| state.fall_distance > 0.0)
        || motion.velocity.is_some_and(|vel| vel.0.y < -0.01);
    let critical = strength > FULL_STRENGTH
        && falling
        && !grounded
        && !motion.swimming.is_some_and(|swim| swim.0)
        && !sprinting
        && target_living;
    let sweep = strength > FULL_STRENGTH
        && !critical
        && !sprinting
        && grounded
        && attributes
            .value(Attribute::SweepingDamageRatio)
            .is_some_and(|ratio| ratio > 0.0);
    let amount = if critical {
        base_amount * CRITICAL_MULTIPLIER
    } else {
        base_amount
    };
    HitKind {
        amount,
        critical,
        sweep,
    }
}

fn bounds_midpoint(bounds: Aabb) -> glam::DVec3 {
    glam::DVec3::new(
        (bounds.min.x + bounds.max.x) * 0.5,
        (bounds.min.y + bounds.max.y) * 0.5,
        (bounds.min.z + bounds.max.z) * 0.5,
    )
}

fn queue_hit(
    attacker: Entity,
    uuid: EntityUuid,
    mode: GameMode,
    attributes: &AttributeInstances,
    transform: &Transform,
    body_height: f32,
    sprinting: Ref<'_, PlayerSprinting>,
    strength: f32,
    hit: HitKind,
    target: Target,
    damage_type: u32,
    now: u64,
    pending: &mut PendingHits,
    knockbacks: &mut AttackKnockbacks,
) {
    let mut source = DamageSource::of(damage_type);
    source.cause = Cause {
        causing: Some(uuid),
        direct: Some(uuid),
    };
    source.by_creative_player = mode == GameMode::Creative;
    let sequence = u32::try_from(pending.len()).unwrap_or(u32::MAX);
    pending.push(DamageRequest::new(
        target.entity,
        Hit::new(hit.amount, source),
        WriterKey::Entity { key: uuid },
        now,
        sequence,
    ));
    let mut knockback = attributes.value(Attribute::AttackKnockback).unwrap_or(0.0) as f32 / 2.0;
    if sprinting.0 && strength > FULL_STRENGTH {
        knockback += SPRINT_KNOCKBACK;
    }
    knockbacks.0.push(AttackKnockback {
        attacker,
        attacker_uuid: uuid,
        target: target.entity,
        strength: knockback,
        yaw: transform.rotation.yaw(),
        position: transform.translation,
        sprint_changed: sprinting.last_changed(),
        critical: hit.critical,
        sweep: hit.sweep,
        target_midpoint: bounds_midpoint(target.bounds),
        attacker_height: f64::from(body_height),
    });
}

pub(crate) fn on_attack(
    received: On<Received<ServerboundAttack>>,
    mut attackers: Attackers,
    players: PlayerTargets,
    others: OtherTargets,
    ids: Option<Res<NetworkIds>>,
    rules: Option<Res<GameRules>>,
    registries: Option<Res<CurrentRegistries>>,
    clock: Option<Res<BirthClock>>,
    mut pending: ResMut<PendingHits>,
    mut knockbacks: ResMut<AttackKnockbacks>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let attacker = received.entity;
    let Ok((
        uuid,
        owner,
        mode,
        attributes,
        mut counter,
        transform,
        body,
        sprinting,
        motion,
        vitals,
        unloaded,
    )) = attackers.get_mut(attacker)
    else {
        return;
    };
    if ignores_attacks(unloaded, mode, vitals) {
        return;
    }
    let Some(target) = ids
        .as_deref()
        .and_then(|ids| find_target(packet.entity_id.0, ids, &players, &others))
    else {
        return;
    };
    let eye = eye_position(transform.translation, body.dimensions());
    let range = attributes.value(Attribute::EntityInteractionRange);
    if !range.is_some_and(|range| in_attack_reach(eye, target.bounds, range)) {
        return;
    }
    let class = target_class(target.kind);
    if target.entity == attacker || class == TargetClass::Invalid {
        packets.write(to(
            owner.0,
            PacketPayload::Disconnect(Text::translate(
                "multiplayer.disconnect.invalid_entity_attacked",
                Vec::new(),
            )),
        ));
        return;
    }
    if class == TargetClass::Ignored || !target.alive {
        return;
    }
    let now = birth_tick(clock.as_deref());
    let previous = *counter;
    counter.set_if_neq(AttackCounter { reset_at: now });
    let pvp = rules
        .as_deref()
        .is_none_or(|rules| rules.is_on(GameRule::Pvp));
    if target.kind == EntityType::Player && !pvp {
        return;
    }
    let Some((speed, damage)) = attributes
        .value(Attribute::AttackSpeed)
        .zip(attributes.value(Attribute::AttackDamage))
    else {
        return;
    };
    let strength = previous.strength(now, speed, HALF_TICK);
    let Some(base_amount) = attack_amount(damage, strength) else {
        return;
    };
    let hit = classify_hit(
        strength,
        base_amount,
        sprinting.0,
        &motion,
        attributes,
        target.living,
    );
    let Some(damage_type) = registries
        .and_then(|registries| registries.id_of(DAMAGE_TYPE.location(), PLAYER_ATTACK.location()))
        .map(u32::from)
    else {
        return;
    };
    queue_hit(
        attacker,
        *uuid,
        mode.0,
        attributes,
        transform,
        body.dimensions().height,
        sprinting,
        strength,
        hit,
        target,
        damage_type,
        now,
        &mut pending,
        &mut knockbacks,
    );
}
