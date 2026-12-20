use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;

use crate::health::{Dying, HurtTimers, TimerWork};

pub(crate) fn has_other_timers(work: Res<TimerWork>) -> bool {
    work.has_others()
}

pub(crate) fn has_player_timers(work: Res<TimerWork>) -> bool {
    work.has_players()
}

pub(crate) fn count_timers(
    mut work: ResMut<TimerWork>,
    mut counted: Query<(&mut HurtTimers, Option<&mut Dying>, Has<MotionHold>)>,
) {
    work.others().retain(|&entity| {
        let Ok((mut timers, dying, held)) = counted.get_mut(entity) else {
            return false;
        };
        if held {
            return true;
        }
        let mut next = *timers.state();
        next.decrease_hurt_time();
        next.decrease_damage_cooldown();
        timers.set_if_neq(HurtTimers::new(next));
        advance(dying) || next.is_counting()
    });
}

pub(crate) fn count_player_timers(
    mut work: ResMut<TimerWork>,
    mut players: Query<(&mut HurtTimers, Option<&mut Dying>)>,
) {
    work.players().retain(|&entity| {
        let Ok((mut timers, dying)) = players.get_mut(entity) else {
            return false;
        };
        let mut next = *timers.state();
        next.decrease_damage_cooldown();
        next.decrease_hurt_time();
        timers.set_if_neq(HurtTimers::new(next));
        advance(dying) || next.is_counting()
    });
}

pub(crate) fn has_received_cooldowns(work: Res<TimerWork>) -> bool {
    work.has_others() || work.has_players()
}

pub(crate) fn count_received_cooldowns(
    mut work: ResMut<TimerWork>,
    mut counted: Query<&mut HurtTimers>,
) {
    let mut count = |&entity: &Entity| {
        let Ok(mut timers) = counted.get_mut(entity) else {
            return false;
        };
        let mut next = *timers.state();
        next.decrease_damage_cooldown();
        timers.set_if_neq(HurtTimers::new(next));
        next.damage_cooldown > 0
    };
    work.others().retain(&mut count);
    work.players().retain(&mut count);
}

fn advance(dying: Option<bevy_ecs::change_detection::Mut<Dying>>) -> bool {
    let Some(mut dying) = dying else {
        return false;
    };
    let mut next = *dying.state();
    next.advance();
    let next = dying.with_state(next);
    dying.set_if_neq(next);
    true
}
