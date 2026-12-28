use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Commands, Query, ResMut, SystemParam};

use crate::health::{HealthParts, HealthSnapshot, Stored, follow_health};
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
        if parts.store(next) == Stored::Same {
            return;
        }
        follow_health(
            self.commands.reborrow(),
            &mut self.work,
            target,
            TimerList::of(parts.player),
            &next.health,
            &next.timers,
            parts.dying,
        );
        show_health(self.commands.reborrow(), target, parts.shown, &next.health);
    }
}
