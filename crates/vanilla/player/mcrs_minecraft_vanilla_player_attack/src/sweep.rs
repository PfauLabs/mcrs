use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{Hit, Knockback};
use mcrs_minecraft_engine_damage::{HitKey, PendingHits};
use mcrs_minecraft_engine_player_state::LastMove;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::attack_knockback::{AttackHit, AttackKnockback, AttackKnockbacks};
use crate::attack_target::{Target, Targets};
use crate::weapon_enchantments::{Swing, Victim, WeaponEnchantments};

const SWEEP_KNOCKBACK: f32 = 0.4;
const SPEED_SCALE: f32 = 2.5;
const RANGE_SQUARED: f64 = 9.0;
const GROWTH: DVec3 = DVec3::new(1.0, 0.25, 1.0);

pub(crate) struct Sweep<'a> {
    pub(crate) attacker: Entity,
    pub(crate) target: &'a Target,
    pub(crate) primary: HitKey,
    pub(crate) amount: f32,
    pub(crate) strength: f32,
    pub(crate) swing: Swing<'a>,
    pub(crate) yaw: f32,
    pub(crate) from: DVec3,
    pub(crate) pvp: bool,
}

impl Sweep<'_> {
    pub(crate) fn queue(
        &self,
        targets: &Targets,
        enchantments: &mut WeaponEnchantments,
        pending: &mut PendingHits,
        knockbacks: &mut AttackKnockbacks,
    ) {
        let mut index = 0_u64;
        targets.living_in(self.target.bounds.inflate(GROWTH), |other| {
            if !self.takes(&other) {
                return;
            }
            index = index.wrapping_add(1);
            let victim = Victim {
                kind: other.kind,
                position: other.hit.position,
                index,
            };
            let amount = enchantments.damage(self.swing, victim, self.amount) * self.strength;
            if other.kind == EntityType::Player && amount <= 0.0 {
                return;
            }
            let hit = Hit::new(amount, self.swing.source);
            if let Some(key) = pending.push_follow_up(self.primary, other.hit, hit) {
                knockbacks.0.push(AttackKnockback {
                    key,
                    knockback: Knockback {
                        strength: SWEEP_KNOCKBACK,
                        yaw: self.yaw,
                        position: self.from,
                    },
                    hit: AttackHit::Sweep,
                });
            }
        });
    }

    fn takes(&self, other: &Target) -> bool {
        other.hit.entity != self.attacker
            && other.hit.entity != self.target.hit.entity
            && other.alive
            && !other.spectator
            && (self.pvp || other.kind != EntityType::Player)
            && other.hit.position.distance_squared(self.from) < RANGE_SQUARED
    }
}

pub(crate) fn slow_enough(last_move: LastMove, attributes: &AttributeInstances) -> bool {
    let speed = attributes.value(Attribute::MovementSpeed).unwrap_or(0.0) as f32;
    let limit = f64::from(speed * SPEED_SCALE);
    last_move.horizontal_distance_sq() < limit * limit
}

pub(crate) fn sweep_amount(attributes: &AttributeInstances, base_amount: f32) -> f32 {
    let ratio = attributes
        .value(Attribute::SweepingDamageRatio)
        .unwrap_or(0.0) as f32;
    1.0 + ratio * base_amount
}
