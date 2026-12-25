use bevy_ecs::{
    entity::Entity,
    system::{Local, Res, SystemParam},
};
use glam::DVec3;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{EnchantedHit, EnchantmentEffects, attack_damage};
use mcrs_minecraft_engine_damage::HitOrigin;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;

const ATTACK_DRAW: u64 = 3 << 32;

#[derive(SystemParam)]
pub(crate) struct WeaponEnchantments<'w, 's> {
    effects: Option<Res<'w, Baked<EnchantmentEffects>>>,
    loot: Option<Res<'w, Baked<BakedLoot>>>,
    scratch: Local<'s, PredicateScratch>,
    draws: Local<'s, u64>,
}

#[derive(Clone, Copy)]
pub(crate) struct Swing<'a> {
    pub(crate) stacks: Option<&'a Stacks<'a, 'a>>,
    pub(crate) weapon: Option<Entity>,
    pub(crate) attacker: EntityUuid,
    pub(crate) source: DamageSource,
    pub(crate) tick: u64,
}

impl Swing<'_> {
    pub(crate) fn origin(&self, attacker: Entity) -> HitOrigin {
        HitOrigin::Attack {
            attacker,
            weapon: self.weapon,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Victim {
    pub(crate) kind: EntityType,
    pub(crate) position: DVec3,
}

impl WeaponEnchantments<'_, '_> {
    pub(crate) fn damage(&mut self, swing: Swing<'_>, victim: Victim, value: f32) -> f32 {
        self.changed(swing, victim, value).unwrap_or(value)
    }

    fn changed(&mut self, swing: Swing<'_>, victim: Victim, value: f32) -> Option<f32> {
        let effects = self.effects.as_deref()?;
        let loot = self.loot.as_deref()?;
        let view = swing.stacks?.view(swing.weapon?)?;
        let weapon: Enchantments<'_> = view.get()?;
        let damage_type = Id::checked(u16::try_from(swing.source.damage_type).ok()?, usize::MAX)?;
        *self.draws = self.draws.wrapping_add(1);
        let seed = KeyedStream::new(&swing.attacker, swing.tick)
            .seed(ATTACK_DRAW.wrapping_add(*self.draws));
        Some(attack_damage(
            effects,
            &loot.named,
            &weapon,
            EnchantedHit {
                victim: victim.kind,
                victim_position: victim.position,
                damage_type,
                attacker: Some(EntityType::Player),
                direct_attacker: Some(EntityType::Player),
                is_direct: true,
            },
            value,
            &mut XoroshiroRandom::new(seed),
            &mut self.scratch,
        ))
    }
}
