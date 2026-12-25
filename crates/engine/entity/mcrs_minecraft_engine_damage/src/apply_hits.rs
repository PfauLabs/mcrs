use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Or, With};
use bevy_ecs::system::Commands;
use bevy_ecs::system::InMut;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemParam;
use core::fmt;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::DamageTags;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitGate;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_damage::HitReport;
use mcrs_minecraft_damage::HitResult;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{EnchantedHit, EnchantmentEffects, damage_protection};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};
use mcrs_minecraft_inventory_menu::inventory_index;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;

use crate::DamageRequest;
use crate::Damaged;
use crate::Died;
use crate::HitTarget;
use crate::PendingHits;
use crate::bake_damage_types::{ImmunityTable, switched_off};
use crate::health::{HealthParts, HealthSnapshot, follow_health};
use crate::health::{TimerList, TimerWork};
use crate::pending_hits::CommandHits;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HitOrder {
    in_pass: Option<(EntityUuid, WriterKey)>,
    primary: u64,
    follow_up: Option<EntityUuid>,
    sequence: u64,
    index: usize,
}

const PROTECTION_DRAW: u64 = 2 << 32;

type Targets<'w, 's> = Query<'w, 's, HealthParts, Or<(With<StepOutcome>, With<Transform>)>>;

#[derive(SystemParam)]
pub struct Defences<'w, 's> {
    immunity: Option<Res<'w, ImmunityTable>>,
    rules: Option<Res<'w, GameRules>>,
    targets: Query<
        'w,
        's,
        (
            Option<&'static EntityType>,
            Option<&'static PlayerGameMode>,
            Option<&'static Attributes>,
            Option<&'static Slots>,
            Option<&'static Selected>,
        ),
    >,
    stacks: Option<Stacks<'w, 's>>,
    effects: Option<Res<'w, Baked<EnchantmentEffects>>>,
    loot: Option<Res<'w, Baked<BakedLoot>>>,
}

impl Defences<'_, '_> {
    #[must_use]
    pub fn of(&self, target: Entity) -> TargetDefences<'_> {
        let Ok((entity_type, mode, attributes, slots, selected)) = self.targets.get(target) else {
            return TargetDefences {
                gate: HitGate::default(),
                attributes: None,
                wearer: None,
                defences: self,
            };
        };
        let mut immune = match (&self.immunity, entity_type) {
            (Some(table), Some(&entity_type)) => table.immune(entity_type),
            _ => DamageTags::empty(),
        };
        if entity_type == Some(&EntityType::Player)
            && let Some(rules) = &self.rules
        {
            immune = immune.union(switched_off(rules));
        }
        let mut gate = HitGate::new(immune);
        gate.ability_invulnerable = mode.is_some_and(|mode| Abilities::new(mode.0).invulnerable);
        let wearer = entity_type.zip(slots).map(|(&kind, slots)| Wearer {
            kind,
            slots,
            selected: selected.map_or(0, |selected| selected.0),
        });
        TargetDefences {
            gate,
            attributes,
            wearer,
            defences: self,
        }
    }
}

#[derive(Clone, Copy)]
struct Wearer<'a> {
    kind: EntityType,
    slots: &'a Slots,
    selected: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct DefendedHit {
    pub target: HitTarget,
    pub source: DamageSource,
    pub tick: u64,
    pub sequence: u64,
}

impl DefendedHit {
    fn of(request: &DamageRequest, tick: u64) -> Self {
        Self {
            target: request.target,
            source: request.hit.source,
            tick,
            sequence: request.key.sequence,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TargetDefences<'a> {
    pub gate: HitGate,
    attributes: Option<&'a Attributes>,
    wearer: Option<Wearer<'a>>,
    defences: &'a Defences<'a, 'a>,
}

impl fmt::Debug for TargetDefences<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TargetDefences")
            .field("gate", &self.gate)
            .finish_non_exhaustive()
    }
}

impl TargetDefences<'_> {
    #[must_use]
    pub fn defence(&self, hit: DefendedHit, scratch: &mut PredicateScratch) -> Defence {
        let value = |attribute| {
            self.attributes
                .and_then(|attributes| attributes.instances().value(attribute))
                .unwrap_or(0.0) as f32
        };
        let mut defence = Defence::new(
            value(Attribute::Armor),
            value(Attribute::ArmorToughness),
            None,
        );
        defence.enchantment_protection = self.protection(hit, scratch).unwrap_or(0.0);
        defence
    }

    fn protection(&self, hit: DefendedHit, scratch: &mut PredicateScratch) -> Option<f32> {
        let wearer = self.wearer?;
        let effects = self.defences.effects.as_deref()?;
        let loot = self.defences.loot.as_deref()?;
        let stacks = self.defences.stacks.as_ref()?;
        let damage_type = Id::checked(u16::try_from(hit.source.damage_type).ok()?, usize::MAX)?;
        let views = EquipmentSlot::ALL.map(|slot| {
            inventory_index(slot, wearer.selected)
                .and_then(|index| wearer.slots.get(usize::from(index)))
                .and_then(|stack| stacks.view(stack))
        });
        let equipment = EquipmentSlot::ALL
            .into_iter()
            .zip(&views)
            .filter_map(|(slot, view)| {
                let held: Enchantments<'_> = view.as_ref()?.get()?;
                Some((slot, held))
            });
        let seed = KeyedStream::new(&hit.target.key, hit.tick)
            .seed(PROTECTION_DRAW.wrapping_add(hit.sequence));
        Some(damage_protection(
            effects,
            &loot.named,
            equipment,
            EnchantedHit {
                victim: wearer.kind,
                victim_position: hit.target.position,
                damage_type,
                attacker: None,
                direct_attacker: None,
                is_direct: hit.source.cause.causing == hit.source.cause.direct,
            },
            &mut XoroshiroRandom::new(seed),
            scratch,
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyOrder {
    Queue,
    Target,
}

impl ApplyOrder {
    fn hit_tick(self, time: GameTime, state: Option<&TickState>) -> u64 {
        let now = u64::try_from(time.0).unwrap_or_default();
        match self {
            Self::Target => now,
            Self::Queue if state.is_none_or(|state| state.runs_normally()) => now.saturating_sub(1),
            Self::Queue => now,
        }
    }

    fn fill(self, pending: &PendingHits, targets: &Targets, order: &mut Vec<HitOrder>) {
        order.clear();
        for (index, request) in pending.requests().iter().enumerate() {
            if !targets.contains(request.target.entity) {
                continue;
            }
            let Some(primary) = pending.primary_of(request) else {
                continue;
            };
            order.push(HitOrder {
                in_pass: match self {
                    Self::Queue => None,
                    Self::Target => Some((primary.target.key, primary.key.writer)),
                },
                primary: primary.key.sequence,
                follow_up: request.follows.map(|_| request.target.key),
                sequence: request.key.sequence,
                index,
            });
        }
        order.sort_unstable();
    }
}

#[derive(Default)]
pub(crate) struct ApplyScratch {
    order: Vec<HitOrder>,
    dead: Vec<EntityUuid>,
    predicate: PredicateScratch,
}

#[derive(SystemParam)]
pub(crate) struct HitApply<'w, 's> {
    types: Res<'w, DamageTypeRules>,
    time: Res<'w, GameTime>,
    tick_state: Option<Res<'w, TickState>>,
    defences: Defences<'w, 's>,
    targets: Targets<'w, 's>,
    damaged: MessageWriter<'w, Damaged>,
    died: MessageWriter<'w, Died>,
    work: ResMut<'w, TimerWork>,
    scratch: Local<'s, ApplyScratch>,
    commands: Commands<'w, 's>,
}

pub(crate) fn apply_hits(
    InMut(apply_order): InMut<ApplyOrder>,
    mut pending: ResMut<PendingHits>,
    apply: HitApply,
) {
    apply.apply(&mut pending, *apply_order);
}

pub(crate) fn apply_command_hits(mut hits: ResMut<CommandHits>, apply: HitApply) {
    apply.apply(&mut hits.0, ApplyOrder::Queue);
}

fn strike(
    next: &mut HealthSnapshot,
    gate: HitGate,
    defence: impl FnOnce() -> Defence,
    types: &DamageTypeRules,
    hit: Hit,
    tick: u64,
) -> HitReport {
    let result = mcrs_minecraft_damage::hurt(
        &mut next.health,
        &mut next.timers,
        gate,
        defence,
        types,
        hit,
    );
    let report = result.report();
    if let HitResult::Struck(_) = result {
        next.record.strike();
        if report.outcome != HitOutcome::Rejected {
            next.record.accept(tick, hit.source.damage_type);
        }
    }
    report
}

impl HitApply<'_, '_> {
    fn apply(self, pending: &mut PendingHits, apply_order: ApplyOrder) {
        let HitApply {
            types,
            time,
            tick_state,
            defences,
            mut targets,
            mut damaged,
            mut died,
            mut work,
            mut scratch,
            mut commands,
        } = self;
        let ApplyScratch {
            order,
            dead,
            predicate,
        } = &mut *scratch;
        dead.clear();
        let mut dead_sorted = true;
        let tick = apply_order.hit_tick(*time, tick_state.as_deref());
        apply_order.fill(pending, &targets, order);
        let mut accepted = None;
        for &HitOrder { index, .. } in order.iter() {
            let Some(request) = pending.requests().get(index) else {
                continue;
            };
            if request.follows.is_some() && request.follows != accepted {
                continue;
            }
            if request.crowd.is_some() && !dead_sorted {
                dead.sort_unstable();
                dead_sorted = true;
            }
            if pending.spared_by_crowd(request, dead) {
                continue;
            }
            let target = request.target.entity;
            let Ok(mut parts) = targets.get_mut(target) else {
                continue;
            };
            let mut next = parts.load();
            let target_defences = defences.of(target);
            let report = strike(
                &mut next,
                target_defences.gate,
                || target_defences.defence(DefendedHit::of(request, tick), predicate),
                &types,
                request.hit,
                tick,
            );
            parts.store(&next);
            if report.outcome == HitOutcome::Rejected {
                continue;
            }
            if request.follows.is_none() {
                accepted = Some(request.key);
            }
            follow_health(
                commands.reborrow(),
                &mut work,
                request.target.entity,
                TimerList::of(parts.player),
                &next.health,
                &next.timers,
                parts.dying,
            );
            let source = request.hit.source;
            damaged.write(Damaged {
                target: request.target.entity,
                hit: request.key,
                source,
                origin: request.origin,
                report,
            });
            if report.died {
                died.write(Died {
                    target: request.target.entity,
                    position: request.target.position,
                    source,
                });
                dead.push(request.target.key);
                dead_sorted = false;
            }
        }
        pending.clear();
    }
}
