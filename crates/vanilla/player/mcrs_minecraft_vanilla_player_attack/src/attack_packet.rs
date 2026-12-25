use bevy_ecs::{
    change_detection::{DetectChanges, DetectChangesMut, Ref},
    message::MessageWriter,
    observer::On,
    query::{Has, QueryData},
    system::{Query, Res, ResMut},
};
use glam::DVec3;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_damage::{DamageSource, Hit, Knockback};
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, disconnect};
use mcrs_minecraft_engine_damage::{Dying, HitOrigin, PendingHits, damage_type_id};
use mcrs_minecraft_engine_dimension::{GameRules, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{
    ClientOnGround, LastMove, PlayerBody, PlayerFileState, PlayerSprinting, UnloadedClient,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_data_key::damage_type_keys::PLAYER_ATTACK;
use mcrs_minecraft_entity_key::{Cause, EntityUuid, WriterKey};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundAttack;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::Text;

use crate::attack_knockback::{AttackHit, AttackKnockback, AttackKnockbacks};
use crate::attack_target::{Target, TargetClass, Targets};
use crate::held_kind::{HeldStack, is_sword};
use crate::ignores_attacks::ignores_attacks;
use crate::surroundings::Surroundings;
use crate::sweep::{Sweep, slow_enough, sweep_amount};
use crate::weapon_enchantments::{Swing, WeaponEnchantments};
use crate::{attack_amount, in_attack_reach};

const FULL_STRENGTH: f32 = 0.9;
const HALF_TICK: f32 = 0.5;
const SPRINT_KNOCKBACK: f32 = 0.5;
const CRITICAL_MULTIPLIER: f32 = 1.5;
const ATTACK_EXHAUSTION: f32 = 0.1;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Attacker {
    uuid: &'static EntityUuid,
    owner: &'static Owner,
    mode: &'static PlayerGameMode,
    attributes: &'static Attributes,
    counter: &'static mut AttackCounter,
    transform: &'static Transform,
    body: PlayerBody,
    sprinting: Ref<'static, PlayerSprinting>,
    motion: Motion,
    held: HeldStack,
    dying: Has<Dying>,
    unloaded: Has<UnloadedClient>,
}

impl AttackerItem<'_, '_> {
    fn reaches(&self, target: &Target) -> bool {
        let eye = self.body.dimensions().eye(self.transform.translation);
        self.attributes
            .instances()
            .value(Attribute::EntityInteractionRange)
            .is_some_and(|range| in_attack_reach(eye, target.bounds, range))
    }

    fn knockback(&self, kind: AttackKind) -> Knockback {
        Knockback {
            strength: attack_knockback(self.attributes.instances(), kind == AttackKind::Sprint),
            yaw: self.transform.rotation.yaw(),
            position: self.transform.translation,
        }
    }
}

#[derive(QueryData)]
pub(crate) struct Motion {
    on_ground: &'static ClientOnGround,
    last_move: &'static LastMove,
    file_state: Option<&'static PlayerFileState>,
    dimension: &'static InDimension,
    effects: Option<&'static ActiveEffects>,
}

impl MotionItem<'_, '_> {
    fn falls(&self) -> bool {
        !self.on_ground.0
            && self
                .file_state
                .is_some_and(|state| state.fall_distance > 0.0)
    }

    fn allows_critical(
        &self,
        surroundings: &Surroundings,
        position: DVec3,
        dimensions: Dimensions,
    ) -> bool {
        let blinded = self
            .effects
            .is_some_and(|effects| effects.contains(MobEffect::Blindness));
        let bounds = Aabb::of_body(position, dimensions.width, dimensions.height);
        self.falls() && !blinded && !surroundings.hold(self.dimension.0, position, bounds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttackKind {
    Plain,
    Sprint,
    Critical,
    Sweep,
}

impl AttackKind {
    const fn multiplier(self) -> f32 {
        match self {
            Self::Critical => CRITICAL_MULTIPLIER,
            Self::Plain | Self::Sprint | Self::Sweep => 1.0,
        }
    }
}

fn attack_kind(
    full_strength: bool,
    sprinting: bool,
    motion: &MotionItem<'_, '_>,
    attributes: &AttributeInstances,
    falls_on_target: impl FnOnce() -> bool,
    holds_sword: impl FnOnce() -> bool,
) -> AttackKind {
    if !full_strength {
        AttackKind::Plain
    } else if sprinting {
        AttackKind::Sprint
    } else if falls_on_target() {
        AttackKind::Critical
    } else if motion.on_ground.0 && slow_enough(*motion.last_move, attributes) && holds_sword() {
        AttackKind::Sweep
    } else {
        AttackKind::Plain
    }
}

fn attack_knockback(attributes: &AttributeInstances, sprint: bool) -> f32 {
    let base = attributes.value(Attribute::AttackKnockback).unwrap_or(0.0) as f32 / 2.0;
    if sprint {
        base + SPRINT_KNOCKBACK
    } else {
        base
    }
}

fn attack_exhaustion(mode: GameMode) -> f32 {
    if Abilities::new(mode).invulnerable {
        0.0
    } else {
        ATTACK_EXHAUSTION
    }
}

fn attack_source(
    registries: Option<&CurrentRegistries>,
    attacker: EntityUuid,
    mode: GameMode,
) -> Option<DamageSource> {
    let mut source = DamageSource::of(damage_type_id(registries?, PLAYER_ATTACK)?);
    source.cause = Cause {
        causing: Some(attacker),
        direct: Some(attacker),
    };
    source.by_creative_player = mode == GameMode::Creative;
    Some(source)
}

struct Charge {
    strength: f32,
    attack_damage: f32,
    base_amount: f32,
}

impl Charge {
    fn amount(&self, kind: AttackKind, enchanted: f32, victim: EntityType) -> Option<f32> {
        let bonus = self.strength * (enchanted - self.attack_damage);
        let amount = self.base_amount * kind.multiplier() + bonus;
        let spent = self.base_amount <= 0.0 && bonus <= 0.0;
        let harmless = victim == EntityType::Player && amount <= 0.0;
        (!spent && !harmless).then_some(amount)
    }
}

fn charge(attributes: &AttributeInstances, counter: AttackCounter, now: u64) -> Option<Charge> {
    let speed = attributes.value(Attribute::AttackSpeed)?;
    let damage = attributes.value(Attribute::AttackDamage)?;
    let strength = counter.strength(now, speed, HALF_TICK);
    Some(Charge {
        strength,
        attack_damage: damage as f32,
        base_amount: attack_amount(damage, strength),
    })
}

fn invalid_target(attacker: &Owner) -> OutboundPlayerPacket {
    disconnect(
        attacker.0,
        DisconnectCause::InvalidAttack,
        Text::translate("multiplayer.disconnect.invalid_entity_attacked", Vec::new()),
    )
}

pub(crate) fn on_attack(
    received: On<Received<ServerboundAttack>>,
    mut attackers: Query<Attacker>,
    targets: Targets,
    stacks: Option<Stacks>,
    surroundings: Surroundings,
    rules: Option<Res<GameRules>>,
    registries: Option<Res<CurrentRegistries>>,
    clock: Res<BirthClock>,
    mut enchantments: WeaponEnchantments,
    mut pending: ResMut<PendingHits>,
    mut knockbacks: ResMut<AttackKnockbacks>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let attacker = received.entity;
    let Some(target) = targets.with_id(packet.entity_id.0) else {
        return;
    };
    let Ok(mut player) = attackers.get_mut(attacker) else {
        return;
    };
    if ignores_attacks(player.unloaded, player.mode, player.dying) {
        return;
    }
    if !player.reaches(&target) || player.held.is_piercing(stacks.as_ref()) {
        return;
    }
    let class = target.class();
    if target.hit.entity == attacker || class == TargetClass::Invalid {
        packets.write(invalid_target(player.owner));
        return;
    }
    if class == TargetClass::Ignored || !target.alive {
        return;
    }
    let now = clock.0;
    let previous = *player.counter;
    player.counter.set_if_neq(AttackCounter { reset_at: now });
    let pvp = rules
        .as_deref()
        .is_none_or(|rules| rules.is_on(GameRule::Pvp));
    if target.kind == EntityType::Player && !pvp {
        return;
    }
    let attributes = player.attributes.instances();
    let Some(charge) = charge(attributes, previous, now) else {
        return;
    };
    let registries = registries.as_deref();
    let Some(source) = attack_source(registries, *player.uuid, player.mode.0) else {
        return;
    };
    let kind = attack_kind(
        charge.strength > FULL_STRENGTH,
        player.sprinting.is_sprinting(),
        &player.motion,
        attributes,
        || {
            target.living
                && player.motion.allows_critical(
                    &surroundings,
                    player.transform.translation,
                    player.body.dimensions(),
                )
        },
        || is_sword(registries, player.held.kind(stacks.as_ref())),
    );
    let swing = Swing {
        stacks: stacks.as_ref(),
        weapon: player.held.stack(),
        attacker: *player.uuid,
        source,
        tick: now,
    };
    let enchanted = enchantments.damage(swing, target.victim(), charge.attack_damage);
    let Some(amount) = charge.amount(kind, enchanted, target.kind) else {
        return;
    };
    let primary = pending.push(
        target.hit,
        WriterKey::Entity { key: *player.uuid },
        Hit::new(amount, source),
        HitOrigin::Attack {
            attacker,
            weapon: held.stack(),
        },
        None,
    );
    knockbacks.0.push(AttackKnockback {
        key: primary,
        knockback: player.knockback(kind),
        hit: AttackHit::Primary {
            attacker,
            sprint_changed: player.sprinting.last_changed(),
            exhaustion: attack_exhaustion(player.mode.0),
        },
    });
    if kind != AttackKind::Sweep {
        return;
    }
    Sweep {
        attacker,
        target: &target,
        primary,
        amount: sweep_amount(attributes, charge.base_amount),
        strength: charge.strength,
        swing,
        yaw: player.transform.rotation.yaw(),
        from: player.transform.translation,
        pvp,
    }
    .queue(&targets, &mut enchantments, &mut pending, &mut knockbacks);
}
