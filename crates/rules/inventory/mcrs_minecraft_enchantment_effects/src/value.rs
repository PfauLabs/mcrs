use mcrs_minecraft_enchantment_file::ValueEffect;
use mcrs_minecraft_loot_condition::binomial;
use mcrs_minecraft_numeric::pow_f64;
use mcrs_minecraft_random::Random;

pub(crate) fn apply_value_effect<R: Random>(
    effect: &ValueEffect,
    level: i32,
    input: f32,
    random: &mut R,
) -> f32 {
    match effect {
        ValueEffect::AllOf { effects } => effects.iter().fold(input, |value, effect| {
            apply_value_effect(effect, level, value, random)
        }),
        ValueEffect::Add { value } => input + value.calculate(level),
        ValueEffect::Multiply { factor } => input * factor.calculate(level),
        ValueEffect::Set { value } => value.calculate(level),
        ValueEffect::Exponential { base, exponent } => {
            let power = pow_f64(
                f64::from(base.calculate(level)),
                f64::from(exponent.calculate(level)),
            );
            (f64::from(input) * power) as f32
        }
        ValueEffect::RemoveBinomial { chance } => {
            input - removed_units(input, chance.calculate(level), random)
        }
    }
}

fn removed_units<R: Random>(units: f32, chance: f32, random: &mut R) -> f32 {
    if units <= 128.0 || units * chance < 20.0 || units * (1.0 - chance) < 20.0 {
        return binomial(random, units.ceil() as i32, chance) as f32;
    }
    let mean = f64::from(units * chance).floor();
    let deviation = f64::from(units * chance * (1.0 - chance)).sqrt();
    let drawn = mean + random.next_gaussian() * deviation;
    let below = drawn.floor();
    let rounded = if drawn - below >= 0.5 {
        below + 1.0
    } else {
        below
    };
    (rounded as i32).clamp(0, units as i32) as f32
}
