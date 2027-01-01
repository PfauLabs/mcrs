use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Commands, Query, ResMut, SystemParam};
use mcrs_minecraft_damage::HealthState;

use crate::health::{
    DyingCause, DyingChange, HealthParts, HealthPartsItem, HealthSnapshot, Stored, needs_timer_work,
};
use crate::shown_health::show_health;
use crate::timer_work::{TimerList, TimerWork};

#[derive(SystemParam)]
pub struct HealthWriter<'w, 's> {
    targets: Query<'w, 's, HealthParts>,
    work: ResMut<'w, TimerWork>,
    commands: Commands<'w, 's>,
}

impl HealthWriter<'_, '_> {
    #[must_use]
    pub fn get(&self, target: Entity) -> Option<HealthSnapshot> {
        self.targets.get(target).ok().map(|parts| parts.load())
    }

    pub fn set(&mut self, target: Entity, next: &HealthSnapshot) {
        let Ok(mut parts) = self.targets.get_mut(target) else {
            return;
        };
        let previous = parts.load().health;
        if parts.store(next) == Stored::Same {
            return;
        }
        follow_health(
            self.commands.reborrow(),
            &mut self.work,
            target,
            &parts,
            &previous,
            next,
            DyingChange::between(&previous, &next.health),
        );
    }
}

pub(crate) fn follow_health(
    mut commands: Commands,
    work: &mut TimerWork,
    target: Entity,
    parts: &HealthPartsItem,
    previous: &HealthState,
    next: &HealthSnapshot,
    change: DyingChange,
) {
    change.apply(commands.entity(target), DyingCause::Death);
    if needs_timer_work(&next.health, &next.timers) {
        work.add(target, TimerList::of(parts.player));
    }
    if parts.shows_health {
        show_health(commands, target, previous, &next.health);
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use bevy_ecs::system::RunSystemOnce;
    use mcrs_minecraft_entity_value::ShownHealth;

    use super::*;
    use crate::HealthPlugin;
    use crate::health::{Dying, Health};
    use crate::shown_health::DeathPose;

    #[test]
    fn the_last_of_several_writes_of_one_system_decides_what_viewers_see() {
        for (writes, health, dying) in [
            (&[10.0, 20.0][..], 20.0, false),
            (&[0.0, 20.0], 20.0, false),
            (&[0.0, 20.0, 0.0], 0.0, true),
        ] {
            let mut app = App::new();
            app.add_plugins(HealthPlugin);
            let world = app.world_mut();
            let target = world.spawn(Health::new(HealthState::new(20.0))).id();
            world
                .run_system_once(move |mut writer: HealthWriter| {
                    for &health in writes {
                        let next = HealthSnapshot {
                            health: HealthState::new(health),
                            ..writer.get(target).unwrap()
                        };
                        writer.set(target, &next);
                    }
                })
                .unwrap();
            assert_eq!(
                (
                    world.get::<ShownHealth>(target),
                    world.get::<Dying>(target).is_some(),
                    world.get::<DeathPose>(target).is_some(),
                ),
                (Some(&ShownHealth(health)), dying, dying),
                "{writes:?}"
            );
        }
    }
}
