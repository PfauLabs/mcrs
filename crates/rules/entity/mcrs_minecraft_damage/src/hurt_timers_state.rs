pub const HURT_COOLDOWN: u8 = 20;
const HEAL_COOLDOWN: u8 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HurtTimersState {
    pub last_damage: f32,
    pub damage_cooldown: u8,
    pub hurt_time: u8,
}

const _: () = assert!(
    size_of::<HurtTimersState>() == 8,
    "a living entity pays 8 bytes for its hurt timers"
);

impl HurtTimersState {
    #[must_use]
    pub const fn is_counting(&self) -> bool {
        self.hurt_time > 0 || self.damage_cooldown > 0
    }

    pub const fn decrease_hurt_time(&mut self) {
        self.hurt_time = self.hurt_time.saturating_sub(1);
    }

    pub const fn decrease_damage_cooldown(&mut self) {
        self.damage_cooldown = self.damage_cooldown.saturating_sub(1);
    }

    pub const fn follow_received_health(&mut self, old_health: f32, new_health: f32) {
        if new_health < old_health {
            self.damage_cooldown = HURT_COOLDOWN;
        } else if new_health > old_health {
            self.damage_cooldown = HEAL_COOLDOWN;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_006_each_decrease_stops_at_zero_and_touches_only_its_timer() {
        let rows = [(0, 0, 0, 0), (1, 0, 0, 0), (2, 3, 1, 2), (0, 5, 0, 4)];
        for (hurt_time, damage_cooldown, hurt_after, cooldown_after) in rows {
            let mut timers = HurtTimersState {
                last_damage: 2.0,
                damage_cooldown,
                hurt_time,
            };
            timers.decrease_hurt_time();
            assert_eq!(
                (timers.hurt_time, timers.damage_cooldown),
                (hurt_after, damage_cooldown),
                "{hurt_time} and {damage_cooldown}"
            );
            timers.decrease_damage_cooldown();
            assert_eq!(
                (timers.hurt_time, timers.damage_cooldown, timers.last_damage),
                (hurt_after, cooldown_after, 2.0),
                "{hurt_time} and {damage_cooldown}"
            );
            assert_eq!(timers.is_counting(), hurt_after > 0 || cooldown_after > 0);
        }
    }
}
