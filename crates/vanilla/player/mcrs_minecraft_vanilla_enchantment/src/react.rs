use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::{Local, Query, Res, ResMut, SystemParam};
use glam::DVec3;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{
    EnchantedHit, EnchantmentEffects, PostAttackHolder, PostAttackStack, post_attack,
};
use mcrs_minecraft_enchantment_file::EffectSide;
use mcrs_minecraft_engine_damage::{Damaged, HitOrigin};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_inventory_menu::inventory_index;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;

use crate::pending_actions::{EnchantmentAction, PendingActions};

const REACT_DRAW: u64 = 4 << 32;

#[derive(SystemParam)]
pub(crate) struct Combatants<'w, 's> {
    entities: Query<
        'w,
        's,
        (
            &'static EntityType,
            &'static EntityUuid,
            Option<&'static Transform>,
            Option<&'static Body>,
            Option<&'static Slots>,
            Option<&'static Selected>,
        ),
    >,
}

struct Combatant<'a> {
    kind: EntityType,
    uuid: EntityUuid,
    position: DVec3,
    slots: Option<&'a Slots>,
    selected: u8,
}

impl Combatants<'_, '_> {
    fn get(&self, entity: Entity) -> Option<Combatant<'_>> {
        let (&kind, &uuid, transform, body, slots, selected) = self.entities.get(entity).ok()?;
        let position = transform
            .map(|transform| transform.translation)
            .or_else(|| body.map(|body| body.state().position))?;
        Some(Combatant {
            kind,
            uuid,
            position,
            slots,
            selected: selected.map_or(0, |selected| selected.0),
        })
    }
}

pub(crate) fn react(
    mut hits: MessageReader<Damaged>,
    combatants: Combatants,
    stacks: Stacks,
    effects: Res<Baked<EnchantmentEffects>>,
    loot: Option<Res<Baked<BakedLoot>>>,
    rules: Option<Res<GameRules>>,
    clock: Res<BirthClock>,
    mut pending: ResMut<PendingActions>,
    mut scratch: Local<PredicateScratch>,
    mut draws: Local<u64>,
) {
    let Some(loot) = loot else {
        hits.clear();
        return;
    };
    let keep = rules.is_some_and(|rules| rules.is_on(GameRule::KeepInventory));
    for hit in hits.read() {
        let HitOrigin::Attack { attacker, weapon } = hit.origin else {
            continue;
        };
        let Some(victim) = combatants.get(hit.target) else {
            continue;
        };
        let Some(damage_type) = u16::try_from(hit.source.damage_type)
            .ok()
            .and_then(|raw| Id::checked(raw, usize::MAX))
        else {
            continue;
        };
        let attacking = combatants.get(attacker);
        let attacker_kind = attacking.as_ref().map(|attacker| attacker.kind);
        let enchanted = EnchantedHit {
            victim: victim.kind,
            victim_position: victim.position,
            damage_type,
            attacker: attacker_kind,
            direct_attacker: attacker_kind,
            is_direct: hit.source.cause.causing == hit.source.cause.direct,
        };
        *draws = draws.wrapping_add(1);
        let seed = KeyedStream::new(&victim.uuid, clock.0).seed(REACT_DRAW.wrapping_add(*draws));
        let mut random = XoroshiroRandom::new(seed);
        let target_of = |affected| match affected {
            EffectSide::Victim => Some(hit.target),
            EffectSide::Attacker | EffectSide::DamagingEntity => {
                attacking.as_ref().map(|_| attacker)
            }
        };
        let mut queue =
            |owner: Entity, stack: Entity, slot: EquipmentSlot, holder: PostAttackHolder| {
                let Some(view) = stacks.view(stack) else {
                    return;
                };
                let Some(held): Option<Enchantments<'_>> = view.get() else {
                    return;
                };
                post_attack(
                    &effects,
                    &loot.named,
                    PostAttackStack {
                        enchantments: &held,
                        slot,
                        holder,
                    },
                    enchanted,
                    &mut random,
                    &mut scratch,
                    |enchantment, affected, action| {
                        if let Some(target) = target_of(affected) {
                            pending.push(EnchantmentAction {
                                enchantment,
                                owner,
                                stack,
                                slot,
                                target,
                                hit: hit.hit,
                                action,
                            });
                        }
                    },
                );
            };
        let dropped = hit.report.died && victim.kind == EntityType::Player && !keep;
        if let Some(slots) = victim.slots.filter(|_| !dropped) {
            for slot in EquipmentSlot::ALL {
                if let Some(stack) = inventory_index(slot, victim.selected)
                    .and_then(|index| slots.get(usize::from(index)))
                {
                    queue(hit.target, stack, slot, PostAttackHolder::Victim);
                }
            }
        }
        if let Some(weapon) = weapon.filter(|_| attacking.is_some()) {
            queue(
                attacker,
                weapon,
                EquipmentSlot::MainHand,
                PostAttackHolder::Attacker,
            );
        }
    }
}
