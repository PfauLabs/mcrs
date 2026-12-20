use bevy_ecs::change_detection::DetectChangesMut;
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
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};

use crate::Damaged;
use crate::Died;
use crate::PendingHits;
use crate::bake_damage_types::ImmunityTable;
use crate::health::{Dying, Health, HitRecord, HurtTimers, follow_health};
use crate::health::{TimerList, TimerWork};
use crate::pending_hits::CommandHits;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HitOrder {
    target: EntityUuid,
    writer: WriterKey,
    sequence: u32,
    index: usize,
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Health,
        &'static mut HurtTimers,
        &'static mut HitRecord,
        Option<&'static Dying>,
        Option<&'static Player>,
    ),
    Or<(With<StepOutcome>, With<Transform>)>,
>;

#[derive(SystemParam)]
pub struct Defences<'w, 's> {
    immunity: Option<Res<'w, ImmunityTable>>,
    targets: Query<
        'w,
        's,
        (
            Option<&'static EntityType>,
            Option<&'static PlayerGameMode>,
            Option<&'static Attributes>,
        ),
    >,
}

impl Defences<'_, '_> {
    #[must_use]
    pub fn of(&self, target: Entity) -> TargetDefences<'_> {
        let Ok((entity_type, mode, attributes)) = self.targets.get(target) else {
            return TargetDefences {
                gate: HitGate::default(),
                attributes: None,
            };
        };
        let immune = match (&self.immunity, entity_type) {
            (Some(table), Some(&entity_type)) => table.immune(entity_type),
            _ => DamageTags::empty(),
        };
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

    fn fill(
        self,
        pending: &PendingHits,
        targets: &Targets,
        order: &mut Vec<HitOrder>,
        indices: &mut Vec<usize>,
    ) {
        order.clear();
        indices.clear();
        match self {
            Self::Queue => indices.extend(0..pending.requests().len()),
            Self::Target => {
                for (index, request) in pending.requests().iter().enumerate() {
                    if !targets.contains(request.target.entity) {
                        continue;
                    }
                    order.push(HitOrder {
                        target: request.target.key,
                        writer: request.writer,
                        sequence: request.sequence,
                        index,
                    });
                }
                order.sort_unstable();
                indices.extend(order.iter().map(|order| order.index));
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct ApplyScratch {
    order: Vec<HitOrder>,
    indices: Vec<usize>,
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
        let ApplyScratch {
            order,
            indices,
            dead,
        } = &mut *scratch;
        dead.clear();
        let mut dead_sorted = true;
        let tick = apply_order.hit_tick(*time, tick_state.as_deref());
        apply_order.fill(pending, &targets, order, indices);
        for &index in indices.iter() {
            let Some(request) = pending.requests().get(index) else {
                continue;
            };
            if request.crowd.is_some() && !dead_sorted {
                dead.sort_unstable();
                dead_sorted = true;
            }
            if pending.spared_by_crowd(request, dead) {
                continue;
            }
            let target = request.target.entity;
            let Ok((mut health, mut timers, mut record, dying, player)) = targets.get_mut(target)
            else {
                continue;
            };
            let mut next_health = *health.state();
            let mut next_timers = *timers.state();
            let mut next_record = *record.state();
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
            health.set_if_neq(Health::new(next_health));
            timers.set_if_neq(HurtTimers::new(next_timers));
            record.set_if_neq(HitRecord::new(next_record));
            if report.outcome == HitOutcome::Rejected {
                continue;
            }
            follow_health(
                commands.reborrow(),
                &mut work,
                request.target.entity,
                TimerList::of(player),
                &next_health,
                &next_timers,
                dying,
            );
            let source = request.hit.source;
            damaged.write(Damaged {
                target: request.target.entity,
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
