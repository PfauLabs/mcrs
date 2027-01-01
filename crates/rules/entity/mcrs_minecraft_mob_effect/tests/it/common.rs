use mcrs_minecraft_mob_effect::{ActiveEffects, Effect, EffectDuration, EffectFlags};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;

pub(crate) const KIND: MobEffect = MobEffect::Speed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level {
    pub(crate) amplifier: u8,
    pub(crate) duration: EffectDuration,
    pub(crate) flags: EffectFlags,
}

pub(crate) const fn level(amplifier: u8, ticks: u32) -> Level {
    Level {
        amplifier,
        duration: EffectDuration::Ticks(ticks),
        flags: EffectFlags {
            ambient: false,
            visible: true,
            icon: true,
        },
    }
}

pub(crate) const fn infinite(amplifier: u8) -> Level {
    Level {
        duration: EffectDuration::Infinite,
        ..level(amplifier, 0)
    }
}

pub(crate) const fn with_flags(level: Level, ambient: bool, visible: bool, icon: bool) -> Level {
    Level {
        flags: EffectFlags {
            ambient,
            visible,
            icon,
        },
        ..level
    }
}

pub(crate) fn effect(level: Level) -> Effect {
    Effect::new(KIND, level.amplifier, level.duration, level.flags)
}

pub(crate) fn effects_of(levels: &[Level]) -> ActiveEffects {
    let mut effects = ActiveEffects::default();
    for &level in levels {
        let _ = effects.add(effect(level), &mut Vec::new());
    }
    effects
}

pub(crate) fn chain(effects: &ActiveEffects) -> Vec<Level> {
    let mut out = Vec::new();
    let mut next = effects.get(KIND).map(|effect| &effect.level);
    while let Some(effect) = next {
        out.push(Level {
            amplifier: effect.amplifier,
            duration: effect.duration,
            flags: effect.flags,
        });
        next = effect.hidden();
    }
    out
}
