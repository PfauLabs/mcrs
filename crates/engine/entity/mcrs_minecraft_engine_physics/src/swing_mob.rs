use bevy_ecs::entity::Entity;
use mcrs_minecraft_damage::DyingState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_swing::SwingModifiers;

use mcrs_minecraft_engine_mob::MobSwing;
use mcrs_minecraft_engine_mob::MobSwung;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MobSwingSpec {
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
    pub modifiers: SwingModifiers,
}

impl MobSwingSpec {
    #[must_use]
    pub const fn new(hand: Hand, animation: SwingAnimationKind, duration: i32) -> Self {
        Self {
            hand,
            animation,
            duration,
            modifiers: SwingModifiers {
                haste: None,
                conduit_power: None,
                mining_fatigue: None,
            },
        }
    }

    #[must_use]
    pub const fn with_modifiers(mut self, modifiers: SwingModifiers) -> Self {
        self.modifiers = modifiers;
        self
    }
}

pub fn swing_mob(
    entity: Entity,
    gait: Option<&GaitState>,
    dying: Option<&DyingState>,
    swing: &mut MobSwing,
    spec: MobSwingSpec,
    tick: u64,
) -> Option<MobSwung> {
    gait?;
    if dying.is_some_and(DyingState::corpse_removed) {
        return None;
    }
    let base_duration = spec.duration.max(0);
    swing.0.try_start(tick, base_duration, spec.modifiers)?;
    Some(MobSwung::new(
        entity,
        spec.hand,
        spec.animation,
        base_duration,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_damage::CORPSE_REMOVAL_TICKS;

    fn dying_state(death_time: u8) -> DyingState {
        DyingState { death_time }
    }

    #[test]
    fn swing_mob_checks_living_and_corpse_removal_eligibility() {
        let entity = Entity::from_raw_u32(7).expect("entity");
        let gait = GaitState::default();
        let non_living = None;
        let living = Some(&gait);
        let default_spec = MobSwingSpec::new(Hand::Main, SwingAnimationKind::Whack, 6);
        let removed = dying_state(CORPSE_REMOVAL_TICKS);
        let dying = dying_state(CORPSE_REMOVAL_TICKS - 1);
        let cases = [
            (non_living, None, false, "non-living state must not swing"),
            (
                living,
                Some(&removed),
                false,
                "a mob at corpse removal must not swing",
            ),
            (
                living,
                Some(&dying),
                true,
                "a dying mob swings until corpse removal",
            ),
            (living, None, true, "a living mob can swing"),
        ];
        for (state, dying, expected, reason) in cases {
            let mut swing = MobSwing::default();
            assert_eq!(
                swing_mob(entity, state, dying, &mut swing, default_spec, 10).is_some(),
                expected,
                "{reason}"
            );
        }
    }

    #[test]
    fn swing_mob_enforces_cooldown_and_modifier_scaling() {
        let entity = Entity::from_raw_u32(7).expect("entity");
        let gait = GaitState::default();
        let living = Some(&gait);
        let mut swing = MobSwing::default();
        let default_spec = MobSwingSpec::new(Hand::Main, SwingAnimationKind::Whack, 6);
        let haste = MobSwingSpec::new(Hand::Off, SwingAnimationKind::Stab, 10)
            .with_modifiers(SwingModifiers::from_effects([("minecraft:haste", 2)]));

        let first = swing_mob(entity, living, None, &mut swing, haste, 10);
        assert!(first.is_some(), "alive mob starts swing");
        assert!(
            swing_mob(entity, living, None, &mut swing, default_spec, 10).is_none(),
            "SWG-STA-004: same-tick second swing is suppressed"
        );
        assert!(
            swing_mob(entity, living, None, &mut swing, default_spec, 13).is_none(),
            "CMD-SWG-006: haste 2 scales B=10 to D=7 blocking T+3"
        );
        let second = swing_mob(entity, living, None, &mut swing, default_spec, 14);
        assert!(second.is_some(), "CMD-SWG-006: D=7 unlocks at T+4");
        let swings: Vec<_> = [first, second]
            .into_iter()
            .flatten()
            .map(|swung| (swung.entity, swung.hand, swung.animation, swung.duration))
            .collect();
        assert_eq!(
            swings,
            [
                (entity, Hand::Off, SwingAnimationKind::Stab, 10),
                (entity, Hand::Main, SwingAnimationKind::Whack, 6),
            ],
            "wire duration stays unscaled"
        );
    }
}
