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
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::DamageTags;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_damage::HitGate;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_damage::HitResult;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;

use crate::Damaged;
use crate::Died;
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
            Option<&'static FireImmune>,
            Option<&'static ActiveEffects>,
        ),
    >,
}

impl Defences<'_, '_> {
    #[must_use]
    pub fn of(&self, target: Entity) -> TargetDefences<'_> {
        let Ok((entity_type, mode, attributes, fire_immune, effects)) = self.targets.get(target)
        else {
            return TargetDefences {
                gate: HitGate::default(),
                attributes: None,
            };
        };
        let mut immune = match (&self.immunity, entity_type) {
            (Some(table), Some(&entity_type)) => table.immune(entity_type),
            _ => DamageTags::empty(),
        };
        let fire_immune = fire_immune
            .copied()
            .or_else(|| entity_type.map(|&entity_type| FireImmune::of(entity_type)));
        if fire_immune == Some(FireImmune(true)) || effects.is_some_and(ActiveEffects::resists_fire)
        {
            immune = immune.union(DamageTags::IS_FIRE);
        }
        if entity_type == Some(&EntityType::Player)
            && let Some(rules) = &self.rules
        {
            immune = immune.union(switched_off(rules));
        }
        let mut gate = HitGate::new(immune);
        gate.ability_invulnerable = mode.is_some_and(|mode| Abilities::new(mode.0).invulnerable);
        TargetDefences { gate, attributes }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TargetDefences<'a> {
    pub gate: HitGate,
    attributes: Option<&'a Attributes>,
}

impl TargetDefences<'_> {
    #[must_use]
    pub fn defence(&self) -> Defence {
        let value = |attribute| {
            self.attributes
                .and_then(|attributes| attributes.instances().value(attribute))
                .unwrap_or(0.0) as f32
        };
        Defence::new(
            value(Attribute::Armor),
            value(Attribute::ArmorToughness),
            None,
        )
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
        let ApplyScratch { order, dead } = &mut *scratch;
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
            let HealthSnapshot {
                health: mut next_health,
                timers: mut next_timers,
                record: mut next_record,
            } = parts.load();
            let target_defences = defences.of(target);
            let result = mcrs_minecraft_damage::hurt(
                &mut next_health,
                &mut next_timers,
                target_defences.gate,
                || target_defences.defence(),
                &types,
                request.hit,
            );
            let report = result.report();
            if let HitResult::Struck(_) = result {
                next_record.strike();
                if report.outcome != HitOutcome::Rejected {
                    next_record.accept(tick, request.hit.source.damage_type);
                }
            }
            parts.store(&HealthSnapshot {
                health: next_health,
                timers: next_timers,
                record: next_record,
            });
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
                &next_health,
                &next_timers,
                parts.dying,
            );
            let source = request.hit.source;
            damaged.write(Damaged {
                target: request.target.entity,
                hit: request.key,
                source,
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
