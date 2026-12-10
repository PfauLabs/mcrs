use core::fmt::{self, Display, Formatter, Write};

use mcrs_minecraft_entity::spawn::{MobCategory, SpawnerData};
use mcrs_minecraft_registries::{Named, Ref};
use mcrs_minecraft_snbt::{java_double, java_float};
use mcrs_minecraft_text_flatten::{TextHost, plain_text};
use mcrs_minecraft_value_provider::IntProvider;

use crate::attribute_value::AttributeValue;
use crate::fixed_text::fixed_text;
use crate::mob_spawns::MobSpawnSettings;
use crate::operation::{Argument, Operation};
use crate::value::{
    AmbientParticle, AmbientSounds, BackgroundMusic, BedRule, BedRuleCondition, Music, TriState,
};

type NamedSound = mcrs_minecraft_sound::Sound<Named>;

#[derive(Debug)]
pub struct ValueText<'a, H> {
    value: &'a AttributeValue,
    host: &'a H,
}

impl<'a, H: TextHost> ValueText<'a, H> {
    #[must_use]
    pub fn new(value: &'a AttributeValue, host: &'a H) -> Self {
        Self { value, host }
    }
}

#[derive(Debug)]
pub struct ArgumentText<'a, H> {
    argument: &'a Argument,
    host: &'a H,
}

impl<'a, H: TextHost> ArgumentText<'a, H> {
    #[must_use]
    pub fn new(argument: &'a Argument, host: &'a H) -> Self {
        Self { argument, host }
    }
}

#[derive(Debug)]
pub struct ModifierText<'a, H> {
    operation: Operation,
    argument: &'a Argument,
    host: &'a H,
}

impl<'a, H: TextHost> ModifierText<'a, H> {
    #[must_use]
    pub fn new(operation: Operation, argument: &'a Argument, host: &'a H) -> Self {
        Self {
            operation,
            argument,
            host,
        }
    }
}

impl<H: TextHost> Display for ModifierText<'_, H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}({})",
            self.operation.name(),
            ArgumentText::new(self.argument, self.host)
        )
    }
}

impl<H: TextHost> Display for ArgumentText<'_, H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.argument {
            Argument::Value(value) => ValueText::new(value, self.host).fmt(f),
            Argument::FloatBlend { value, alpha } => write!(
                f,
                "({}, alpha={})",
                fixed_text(f64::from(*value)),
                fixed_text(f64::from(*alpha))
            ),
            Argument::Gray { brightness, factor } => write!(
                f,
                "(brightness={}, factor={})",
                java_float(*brightness),
                java_float(*factor)
            ),
        }
    }
}

impl<H: TextHost> Display for ValueText<'_, H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.value {
            AttributeValue::Boolean(value) => write!(f, "{value}"),
            AttributeValue::TriState(value) => f.write_str(match value {
                TriState::True => "true",
                TriState::False => "false",
                TriState::Default => "default",
            }),
            AttributeValue::Float(value) => f.write_str(&fixed_text(f64::from(*value))),
            AttributeValue::Integer(value) => write!(f, "{value}"),
            AttributeValue::Rgb(channels) => write_channels(f, channels),
            AttributeValue::Argb(channels) => write_channels(f, channels),
            AttributeValue::MoonPhase(phase) => f.write_str(phase.name()),
            AttributeValue::Activity(activity) => f.write_str(activity.location().path()),
            AttributeValue::BedRule(rule) => write_bed_rule(f, rule, self.host),
            AttributeValue::Particle(particle) => f.write_str(particle.location()),
            AttributeValue::BackgroundMusic(music) => write_background_music(f, music),
            AttributeValue::AmbientSounds(sounds) => write_ambient_sounds(f, sounds),
            AttributeValue::MobSpawnSettings(settings) => write_spawn_settings(f, settings),
            AttributeValue::AmbientParticles(particles) => write_ambient_particles(f, particles),
        }
    }
}

fn write_channels(f: &mut Formatter<'_>, channels: &[f32]) -> fmt::Result {
    f.write_char('(')?;
    for (position, channel) in channels.iter().enumerate() {
        if position > 0 {
            f.write_str(", ")?;
        }
        f.write_str(&fixed_text(f64::from(*channel)))?;
    }
    f.write_char(')')
}

fn write_separated<T>(
    f: &mut Formatter<'_>,
    items: impl IntoIterator<Item = T>,
    separator: &str,
    mut write_item: impl FnMut(&mut Formatter<'_>, T) -> fmt::Result,
) -> fmt::Result {
    for (position, item) in items.into_iter().enumerate() {
        if position > 0 {
            f.write_str(separator)?;
        }
        write_item(f, item)?;
    }
    Ok(())
}

fn sound_text(sound: &NamedSound) -> &str {
    match sound {
        Ref::Id(key) => key.as_str(),
        Ref::Inline(value) => value.sound_id.as_str(),
    }
}

fn write_ambient_particles(f: &mut Formatter<'_>, particles: &[AmbientParticle]) -> fmt::Result {
    if particles.is_empty() {
        return f.write_str("none");
    }
    write_separated(f, particles, "; ", |f, particle| {
        write!(
            f,
            "{}, {}",
            particle.particle.location(),
            java_float(particle.probability)
        )
    })
}

fn write_ambient_sounds(f: &mut Formatter<'_>, sounds: &AmbientSounds) -> fmt::Result {
    let mut parts: Vec<String> = Vec::new();
    if let Some(sound) = &sounds.loop_sound {
        parts.push(format!("loop: {}", sound_text(sound)));
    }
    if let Some(mood) = &sounds.mood {
        parts.push(format!(
            "mood: {} (delay: {}, search: {}, offset: {})",
            sound_text(&mood.sound),
            mood.tick_delay.0,
            mood.block_search_extent.0,
            java_double(mood.offset)
        ));
    }
    for addition in &sounds.additions.0 {
        parts.push(format!(
            "addition: {} (chance: {})",
            sound_text(&addition.sound),
            java_double(addition.tick_chance)
        ));
    }
    write_parts(f, &parts)
}

fn write_background_music(f: &mut Formatter<'_>, music: &BackgroundMusic) -> fmt::Result {
    let labelled = [
        ("default", &music.default),
        ("creative", &music.creative),
        ("underwater", &music.underwater),
    ];
    let parts: Vec<String> = labelled
        .into_iter()
        .filter_map(|(label, music)| music.as_ref().map(|music| music_text(label, music)))
        .collect();
    write_parts(f, &parts)
}

fn music_text(label: &str, music: &Music) -> String {
    format!(
        "{label}: {} (delay: {}-{}, replace: {})",
        sound_text(&music.sound),
        music.min_delay.0,
        music.max_delay.0,
        music.replace_current_music
    )
}

fn write_parts(f: &mut Formatter<'_>, parts: &[String]) -> fmt::Result {
    if parts.is_empty() {
        return f.write_str("none");
    }
    write_separated(f, parts, "; ", |f, part| f.write_str(part))
}

fn condition_name(condition: BedRuleCondition) -> &'static str {
    match condition {
        BedRuleCondition::Always => "always",
        BedRuleCondition::WhenDark => "when_dark",
        BedRuleCondition::Never => "never",
    }
}

fn write_bed_rule(f: &mut Formatter<'_>, rule: &BedRule, host: &impl TextHost) -> fmt::Result {
    write!(
        f,
        "sleep: {}, set spawn: {}, destroy on use: {}, destroy on leave: {}",
        condition_name(rule.can_sleep),
        condition_name(rule.can_set_spawn),
        rule.destroy_on_use,
        rule.destroy_on_leave
    )?;
    match &rule.error_message {
        Some(message) => write!(f, ", error: {}", plain_text(host, message)),
        None => Ok(()),
    }
}

fn category_name(category: MobCategory) -> String {
    let mut name = String::new();
    for letter in format!("{category:?}").chars() {
        if letter.is_ascii_uppercase() {
            if !name.is_empty() {
                name.push('_');
            }
            name.push(letter.to_ascii_lowercase());
        } else {
            name.push(letter);
        }
    }
    name
}

fn provider_type(provider: &IntProvider) -> &'static str {
    match provider {
        IntProvider::Constant(_) => "minecraft:constant",
        IntProvider::Dispatched(dispatched) => dispatched.location(),
    }
}

fn share(weight: i32, total: i64) -> i64 {
    if total == 0 {
        return 0;
    }
    (100.0_f32 * weight as f32 / total as f32 + 0.5).floor() as i64
}

fn write_spawner(f: &mut Formatter<'_>, spawner: &SpawnerData, total: i64) -> fmt::Result {
    let (least, greatest) = spawner.count.bounds();
    write!(
        f,
        "{}*({least}-{greatest}) ({}) x{} ({}%)",
        spawner.entity.as_str(),
        provider_type(&spawner.count),
        spawner.weight.0,
        share(spawner.weight.0, total)
    )
}

fn write_spawn_settings(f: &mut Formatter<'_>, settings: &MobSpawnSettings) -> fmt::Result {
    if settings.spawns_by_category.is_empty() {
        return f.write_str("no spawns");
    }
    write_separated(
        f,
        &settings.spawns_by_category,
        "; ",
        |f, (category, spawners)| {
            let total: i64 = spawners
                .iter()
                .map(|spawner| i64::from(spawner.weight.0))
                .sum();
            write!(f, "{}: [", category_name(*category))?;
            write_separated(f, spawners, ", ", |f, spawner| {
                write_spawner(f, spawner, total)
            })?;
            f.write_char(']')
        },
    )?;
    for (entity, cost) in &settings.spawn_costs {
        write!(
            f,
            "; cost/{}: energy {}, charge {}",
            entity.as_str(),
            java_double(cost.energy_budget),
            java_double(cost.charge)
        )?;
    }
    Ok(())
}
