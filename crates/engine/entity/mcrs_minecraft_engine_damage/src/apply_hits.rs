use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Has, Or, With};
use bevy_ecs::system::Commands;
use bevy_ecs::system::InMut;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};

use crate::Damaged;
use crate::Died;
use crate::PendingHits;
use crate::health::TimerWork;
use crate::health::{Dying, Health, HitRecord, HurtTimers, follow_health};
use crate::pending_hits::CommandHits;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HitOrder {
    target: EntityUuid,
    writer: WriterKey,
    tick: u64,
    sequence: u32,
    index: usize,
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        Place<'static>,
        &'static mut Health,
        &'static mut HurtTimers,
        &'static mut HitRecord,
        Option<&'static Dying>,
        Has<Player>,
        Option<&'static Defence>,
        Option<&'static PlayerGameMode>,
    ),
    Or<(With<MotionState>, (With<EntityUuid>, With<Transform>))>,
>;

#[must_use]
pub fn current_defence(defence: Option<&Defence>, mode: Option<&PlayerGameMode>) -> Defence {
    let mut current = defence.copied().unwrap_or_default();
    if let Some(mode) = mode {
        current.ability_invulnerable = Abilities::new(mode.0).invulnerable;
    }
    current
}

type Place<'a> = (Option<&'a MotionState>, Option<&'a EntityUuid>);

fn key((motion, uuid): Place) -> Option<EntityUuid> {
    motion.map(|motion| motion.0.key).or(uuid.copied())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyOrder {
    Queue,
    Target,
}

impl ApplyOrder {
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
                    let Some(target) = targets
                        .get(request.target)
                        .ok()
                        .and_then(|(place, ..)| key(place))
                    else {
                        continue;
                    };
                    order.push(HitOrder {
                        target,
                        writer: request.writer,
                        tick: request.tick,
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
            let Ok((place, mut health, mut timers, mut record, dying, player, defence, mode)) =
                targets.get_mut(request.target)
            else {
                continue;
            };
            let mut next_health = *health.state();
            let mut next_timers = *timers.state();
            let mut next_record = *record.state();
            let report = mcrs_minecraft_damage::hurt(
                &mut next_health,
                &mut next_timers,
                &mut next_record,
                &current_defence(defence, mode),
                &types,
                request.hit,
                request.tick,
            );
            health.set_if_neq(Health::new(next_health));
            timers.set_if_neq(HurtTimers::new(next_timers));
            record.set_if_neq(HitRecord::new(next_record));
            if report.outcome == HitOutcome::Rejected {
                continue;
            }
            follow_health(
                commands.reborrow(),
                Some(&mut work),
                request.target,
                player,
                &next_health,
                &next_timers,
                dying,
            );
            let source = request.hit.source;
            damaged.write(Damaged {
                target: request.target,
                source,
                report,
            });
            if report.died {
                died.write(Died {
                    target: request.target,
                    position: request.position,
                    source,
                });
                if let Some(target) = key(place) {
                    dead.push(target);
                    dead_sorted = false;
                }
            }
        }
        pending.clear();
    }
}
