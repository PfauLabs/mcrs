use bevy_ecs::{
    change_detection::DetectChanges, change_detection::DetectChangesMut, change_detection::Ref,
    entity::Entity, message::MessageWriter, observer::On, query::AnyOf, query::Has, query::With,
    system::Query, system::Res, system::ResMut,
};
use glam::DVec3;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_damage::{DamageSource, Hit, Knockback};
use mcrs_minecraft_engine_block::eye_position;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::{Dying, HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_replication::{Appearance, NetworkIds};
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{PlayerBody, PlayerSprinting, UnloadedClient};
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
use crate::birth_tick::birth_tick;
use crate::ignores_attacks::ignores_attacks;
use crate::{attack_amount, in_attack_reach};

const FULL_STRENGTH: f32 = 0.9;
const HALF_TICK: f32 = 0.5;
const SPRINT_KNOCKBACK: f32 = 0.5;

type Attackers<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Owner,
        &'static PlayerGameMode,
        &'static Attributes,
        &'static mut AttackCounter,
        &'static Transform,
        PlayerBody,
        Ref<'static, PlayerSprinting>,
        Has<Dying>,
        Has<UnloadedClient>,
    ),
>;

type PlayerTargets<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Transform,
        PlayerBody,
        Has<Dying>,
    ),
    With<Owner>,
>;

type OtherTargets<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        AnyOf<(&'static Appearance, &'static Mob)>,
        &'static Body,
        &'static MotionKind,
        Has<Dying>,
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
    key: EntityUuid,
    kind: EntityType,
    alive: bool,
    position: DVec3,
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

fn find_target(
    id: i32,
    ids: &NetworkIds,
    players: &PlayerTargets,
    others: &OtherTargets,
) -> Option<Target> {
    let entity = ids.get(id)?;
    if let Ok((&key, transform, body, dying)) = players.get(entity) {
        let dimensions = body.dimensions();
        return Some(Target {
            entity,
            key,
            kind: EntityType::Player,
            alive: !dying,
            position: transform.translation,
            bounds: Aabb::of_body(transform.translation, dimensions.width, dimensions.height),
        });
    }
    let (&key, (appearance, mob), body, MotionKind(row), dying) = others.get(entity).ok()?;
    let kind = mob
        .map(|mob| mob.kind)
        .or(appearance.map(|appearance| appearance.kind))?;
    Some(Target {
        entity,
        key,
        kind: kind.entity_type,
        alive: !dying,
        position: body.state().position,
        bounds: Aabb::of_body(
            body.state().position,
            row.dimensions.width,
            row.dimensions.height,
        ),
    })
}

fn attack_knockback(attributes: &AttributeInstances, sprint: bool) -> f32 {
    let base = attributes.value(Attribute::AttackKnockback).unwrap_or(0.0) as f32 / 2.0;
    if sprint {
        base + SPRINT_KNOCKBACK
    } else {
        base
    }
}

fn attack_source(
    registries: Option<&CurrentRegistries>,
    attacker: EntityUuid,
    mode: GameMode,
) -> Option<DamageSource> {
    let damage_type = registries?.id_of(DAMAGE_TYPE.location(), PLAYER_ATTACK.location())?;
    let mut source = DamageSource::of(u32::from(damage_type));
    source.cause = Cause {
        causing: Some(attacker),
        direct: Some(attacker),
    };
    source.by_creative_player = mode == GameMode::Creative;
    Some(source)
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
        dying,
        unloaded,
    )) = attackers.get_mut(attacker)
    else {
        return;
    };
    if ignores_attacks(unloaded, mode, dying) {
        return;
    }
    let Some(target) = ids
        .as_deref()
        .and_then(|ids| find_target(packet.entity_id.0, ids, &players, &others))
    else {
        return;
    };
    let attributes = attributes.instances();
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
    let Some(amount) = attack_amount(damage, strength) else {
        return;
    };
    let Some(source) = attack_source(registries.as_deref(), *uuid, mode.0) else {
        return;
    };
    let hit_target = HitTarget {
        entity: target.entity,
        key: target.key,
        position: target.position,
    };
    pending.push(
        hit_target,
        WriterKey::Entity { key: *uuid },
        now,
        Hit::new(amount, source),
        None,
    );
    knockbacks.0.push(AttackKnockback {
        attacker,
        attacker_uuid: *uuid,
        target: target.entity,
        knockback: Knockback {
            strength: attack_knockback(
                attributes,
                sprinting.is_sprinting() && strength > FULL_STRENGTH,
            ),
            yaw: transform.rotation.yaw(),
            position: transform.translation,
        },
        sprint_changed: sprinting.last_changed(),
    });
}
