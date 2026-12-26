use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::senses::Sensed;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Discard;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_mob_view::DamageRecord;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;

pub(crate) struct Observed {
    pub(crate) view: MobView,
    pub(crate) step: AiStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AiStep {
    Run { tick_count: u64 },
    Skip,
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct AiMemory {
    idle_time: u32,
    seen: HitRecordState,
    panic: Panic,
    order: Option<OrderId>,
}

impl AiMemory {
    pub(crate) fn observe<A>(
        &mut self,
        panic_causes: &AiPanicCauses<A>,
        players: &AiPlayers<'_, '_, '_>,
        rules: &AiRules,
        step: AiStep,
        navigation: &Navigation,
        sensed: &Sensed<'_>,
    ) -> Observed {
        let position = sensed.body.position;
        let hits = sensed.hits.copied().unwrap_or_default();
        let struck_now = hits.strikes() != self.seen.strikes();
        self.seen = hits;
        let damage = hits.last().map(|hit| DamageRecord {
            tick: hit.tick,
            cause: if panic_causes.contains(u32::from(hit.damage_type)) {
                DamageCause::Panic
            } else {
                DamageCause::Other
            },
        });
        self.idle_time = if struck_now || players.qualified_within(position, rules.idle_reset_range)
        {
            0
        } else if step == AiStep::Skip {
            self.idle_time
        } else {
            self.idle_time.saturating_add(1)
        };
        let marks = [
            (sensed.alive, MobFlags::ALIVE),
            (sensed.body.flags.on_ground, MobFlags::ON_GROUND),
            (self.panic == Panic::Panicking, MobFlags::IN_PANIC),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(MobFlags::NONE, |flags, (_, flag)| flags.union(flag));
        Observed {
            view: MobView {
                mob: sensed.id,
                key: sensed.key,
                position,
                eye_height: sensed.eye_height,
                flags,
                idle_time: self.idle_time,
                damage,
                disabled: ControlFlags::NONE,
                path: self
                    .order
                    .map_or(Progress::Idle, |id| navigation.progress(id)),
            },
            step,
        }
    }

    pub(crate) fn give_order(&mut self, intent: PathIntent, navigation: &mut Navigation) {
        match intent {
            PathIntent::Go(order) => self.order = Some(navigation.go(order)),
            PathIntent::Stop => {
                if let Some(id) = self.order {
                    navigation.end(id);
                }
            }
        }
    }

    pub(crate) const fn order(&self) -> Option<OrderId> {
        self.order
    }

    pub(crate) fn set_panic(&mut self, panic: Panic) {
        self.panic = panic;
    }
}

pub(crate) fn forget_orders(
    discard: On<Discard<Navigation>>,
    mut mobs: Query<(Option<&mut AiMemory>, Option<&mut MobGoals>)>,
) {
    let Ok((memory, goals)) = mobs.get_mut(discard.event().entity) else {
        return;
    };
    if let Some(memory) = memory {
        memory
            .map_unchanged(|memory| &mut memory.order)
            .set_if_neq(None);
    }
    if let Some(mut goals) = goals {
        goals.forget_orders();
    }
}
