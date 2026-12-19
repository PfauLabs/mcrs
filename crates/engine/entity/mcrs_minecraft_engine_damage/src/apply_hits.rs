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

use crate::Damaged;
use crate::Died;
use crate::PendingHits;
use crate::crowd_count::CrowdMember;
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
        &'static mut Health,
        &'static mut HurtTimers,
        &'static mut HitRecord,
        Option<&'static Dying>,
        Has<Player>,
        Option<&'static Defence>,
    ),
    Or<(With<MotionState>, With<Transform>)>,
>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyOrder {
    Queue,
    Target,
}

#[derive(Default)]
pub(crate) struct ApplyScratch {
    order: Vec<HitOrder>,
    dead: Vec<EntityUuid>,
}

pub(crate) struct Reports<'a, 'd, 'e, 'c, 's> {
    damaged: MessageWriter<'d, Damaged>,
    died: MessageWriter<'e, Died>,
    work: &'a mut TimerWork,
    commands: Commands<'c, 's>,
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
            damaged,
            died,
            mut work,
            mut scratch,
            commands,
        } = self;
        let ApplyScratch { order, dead } = &mut *scratch;
        order.clear();
        dead.clear();
        for (index, request) in pending.requests().iter().enumerate() {
            if !targets.contains(request.target.entity) {
                continue;
            }
            order.push(HitOrder {
                target: request.target.key,
                writer: request.writer,
                tick: request.tick,
                sequence: request.sequence,
                index,
            });
        }
        if apply_order == ApplyOrder::Target {
            order.sort_unstable();
        }
        let mut reports = Reports {
            damaged,
            died,
            work: &mut work,
            commands,
        };
        for group in order.chunk_by(|left, right| left.target == right.target) {
            apply_group(
                group,
                pending,
                &types,
                targets.reborrow(),
                dead,
                &mut reports,
            );
        }
        pending.clear();
    }
}

fn apply_group(
    group: &[HitOrder],
    pending: &PendingHits,
    types: &DamageTypeRules,
    mut targets: Targets<'_, '_>,
    dead: &mut Vec<EntityUuid>,
    reports: &mut Reports<'_, '_, '_, '_, '_>,
) {
    for order in group {
        let Some(request) = pending.requests().get(order.index) else {
            continue;
        };
        let members: &[CrowdMember] = &pending.members;
        if request
            .crowd
            .is_some_and(|crowd| !crowd.overcrowded(members, dead))
        {
            continue;
        }
        let Ok((mut health, mut timers, mut record, dying, player, defence)) =
            targets.get_mut(request.target.entity)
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
            &defence.copied().unwrap_or_default(),
            types,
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
            reports.commands.reborrow(),
            Some(reports.work),
            request.target.entity,
            player,
            &next_health,
            &next_timers,
            dying,
        );
        let source = request.hit.source;
        reports.damaged.write(Damaged {
            target: request.target.entity,
            source,
            report,
        });
        if report.died {
            reports.died.write(Died {
                target: request.target.entity,
                position: request.target.position,
                source,
            });
            dead.push(order.target);
        }
    }
}
