use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::senses::Sensed;
use crate::target_outbox::plugin_release;
use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Discard;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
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
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::Progress;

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
}

impl AiMemory {
    pub(crate) fn observe<A>(
        &mut self,
        panic_causes: &AiPanicCauses<A>,
        players: &AiPlayers<'_, '_, '_>,
        rules: &AiRules,
        step: AiStep,
        path: Progress,
        sensed: &Sensed<'_>,
    ) -> MobView {
        let position = sensed.position;
        let hits = sensed.hits.copied().unwrap_or_default();
        let struck_now = hits.strikes() != self.seen.strikes();
        self.seen = hits;
        let damage = hits.last().map(|hit| DamageRecord {
            tick: hit.tick,
            cause: if panic_causes.contains(hit.damage_type) {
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
            (sensed.on_ground, MobFlags::ON_GROUND),
            (sensed.fluid.in_water(), MobFlags::IN_WATER),
            (sensed.in_floatable_water, MobFlags::IN_FLOATABLE_WATER),
            (self.panic == Panic::Panicking, MobFlags::IN_PANIC),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(MobFlags::NONE, |flags, (_, flag)| flags.union(flag));
        MobView {
            key: sensed.key,
            position,
            eye_height: sensed.eye_height,
            flags,
            fluid: sensed.fluid,
            idle_time: self.idle_time,
            damage,
            disabled: ControlFlags::NONE,
            path,
        }
    }

    pub(crate) fn set_panic(&mut self, panic: Panic) {
        self.panic = panic;
    }
}

pub(crate) fn forget_orders(discard: On<Discard<Navigation>>, mut mobs: Query<&mut MobGoals>) {
    if let Ok(mut goals) = mobs.get_mut(discard.event().entity) {
        goals.forget_orders();
    }
}

pub(crate) fn end_orders(
    discard: On<Discard<MobGoals>>,
    mut mobs: Query<(&mut MobGoals, Option<&mut Navigation>)>,
    mut commands: Commands,
) {
    let mob = discard.event().entity;
    if let Ok((mut goals, navigation)) = mobs.get_mut(mob)
        && let Some(target) = goals.end_orders(navigation.map(Mut::into_inner))
    {
        commands.queue(plugin_release(mob, target));
    }
}
