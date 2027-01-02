use bevy::prelude::*;

use mcrs_minecraft_dimension::Skybox;
use mcrs_minecraft_dimension_environment::environment::{
    DimensionAttributes, EnvironmentContext, PlainStack,
};
use mcrs_minecraft_environment_attribute::{PlainAttribute, PlainValue};

use mcrs_minecraft_render::sky::SkyEffects;
use mcrs_minecraft_render_layout::SkyUniform;

const SKY_ATTRIBUTE_COUNT: usize = 22;

const SKY_ATTRIBUTES: [PlainAttribute; SKY_ATTRIBUTE_COUNT] = [
    PlainAttribute::VisualSkyColor,
    PlainAttribute::VisualFogColor,
    PlainAttribute::VisualCloudColor,
    PlainAttribute::VisualSkyLightColor,
    PlainAttribute::VisualSunriseSunsetColor,
    PlainAttribute::VisualAmbientLightColor,
    PlainAttribute::VisualBlockLightTint,
    PlainAttribute::VisualSkyLightFactor,
    PlainAttribute::VisualStarBrightness,
    PlainAttribute::VisualSunAngle,
    PlainAttribute::VisualMoonAngle,
    PlainAttribute::VisualStarAngle,
    PlainAttribute::VisualMoonPhase,
    PlainAttribute::VisualCloudFogEndDistance,
    PlainAttribute::VisualCloudHeight,
    PlainAttribute::VisualFogEndDistance,
    PlainAttribute::VisualFogStartDistance,
    PlainAttribute::VisualSkyFogEndDistance,
    PlainAttribute::VisualHasSkyOccluder,
    PlainAttribute::VisualWaterFogColor,
    PlainAttribute::VisualWaterFogStartDistance,
    PlainAttribute::VisualWaterFogEndDistance,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SkyValues {
    pub sky_color: [f32; 4],
    pub fog_color: [f32; 4],
    pub cloud_color: [f32; 4],
    pub sky_light_color: [f32; 4],
    pub sunrise_sunset_color: [f32; 4],
    pub ambient_light_color: [f32; 4],
    pub block_light_tint: [f32; 4],
    pub sky_light_factor: f32,
    pub star_brightness: f32,
    pub sun_angle: f32,
    pub moon_angle: f32,
    pub star_angle: f32,
    pub moon_phase: f32,
    pub cloud_fog_end_distance: f32,
    pub cloud_height: f32,
    pub fog_end_distance: f32,
    pub fog_start_distance: f32,
    pub sky_fog_end_distance: f32,
    pub has_sky_occluder: f32,
    pub water_fog_color: [f32; 4],
    pub water_fog_start_distance: f32,
    pub water_fog_end_distance: f32,
}

impl SkyValues {
    fn of(table: [PlainValue; SKY_ATTRIBUTE_COUNT]) -> Self {
        let [
            sky_color,
            fog_color,
            cloud_color,
            sky_light_color,
            sunrise_sunset_color,
            ambient_light_color,
            block_light_tint,
            sky_light_factor,
            star_brightness,
            sun_angle,
            moon_angle,
            star_angle,
            moon_phase,
            cloud_fog_end_distance,
            cloud_height,
            fog_end_distance,
            fog_start_distance,
            sky_fog_end_distance,
            has_sky_occluder,
            water_fog_color,
            water_fog_start_distance,
            water_fog_end_distance,
        ] = table;
        SkyValues {
            sky_color: color(sky_color),
            fog_color: color(fog_color),
            cloud_color: color(cloud_color),
            sky_light_color: color(sky_light_color),
            sunrise_sunset_color: color(sunrise_sunset_color),
            ambient_light_color: color(ambient_light_color),
            block_light_tint: color(block_light_tint),
            sky_light_factor: scalar(sky_light_factor),
            star_brightness: scalar(star_brightness),
            sun_angle: scalar(sun_angle),
            moon_angle: scalar(moon_angle),
            star_angle: scalar(star_angle),
            moon_phase: scalar(moon_phase),
            cloud_fog_end_distance: scalar(cloud_fog_end_distance),
            cloud_height: scalar(cloud_height),
            fog_end_distance: scalar(fog_end_distance),
            fog_start_distance: scalar(fog_start_distance),
            sky_fog_end_distance: scalar(sky_fog_end_distance),
            has_sky_occluder: scalar(has_sky_occluder),
            water_fog_color: color(water_fog_color),
            water_fog_start_distance: scalar(water_fog_start_distance),
            water_fog_end_distance: scalar(water_fog_end_distance),
        }
    }
}

fn color(value: PlainValue) -> [f32; 4] {
    match value {
        PlainValue::Rgb([red, green, blue]) => [red, green, blue, 1.0],
        PlainValue::Argb(channels) => channels,
        _ => [0.0; 4],
    }
}

fn scalar(value: PlainValue) -> f32 {
    match value {
        PlainValue::Float(value) => value,
        PlainValue::Integer(value) => value as f32,
        PlainValue::MoonPhase(phase) => phase.index() as f32,
        PlainValue::Boolean(value) => f32::from(u8::from(value)),
        _ => 0.0,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SkyStacks([PlainStack; SKY_ATTRIBUTE_COUNT]);

impl SkyStacks {
    pub(crate) fn compile(attributes: &DimensionAttributes) -> Self {
        SkyStacks(SKY_ATTRIBUTES.map(|attribute| attributes.plain_stack(attribute).clone()))
    }

    pub(crate) fn table(&self, time: &SkyTime) -> [PlainValue; SKY_ATTRIBUTE_COUNT] {
        self.0
            .each_ref()
            .map(|stack| stack.frame_value(&time.previous, &time.current, time.partial))
    }

    pub(crate) fn evaluate(&self, time: &SkyTime) -> SkyValues {
        SkyValues::of(self.table(time))
    }

    #[cfg(test)]
    pub(crate) fn dynamic(&self) -> impl Iterator<Item = PlainAttribute> + '_ {
        SKY_ATTRIBUTES
            .into_iter()
            .zip(&self.0)
            .filter(|(_, stack)| stack.is_dynamic())
            .map(|(attribute, _)| attribute)
    }
}

pub(crate) struct SkyTime<'a> {
    pub previous: EnvironmentContext<'a>,
    pub current: EnvironmentContext<'a>,
    pub partial: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkyKey {
    pub skybox: Skybox,
    pub effects: SkyEffects,
}

impl SkyKey {
    pub fn of(attributes: &DimensionAttributes) -> Self {
        let skybox = attributes.skybox();
        SkyKey {
            skybox,
            effects: effects(skybox, attributes),
        }
    }

    pub fn draws(self) -> u32 {
        self.effects.bits().count_ones()
    }
}

fn effects(skybox: Skybox, attributes: &DimensionAttributes) -> SkyEffects {
    if skybox != Skybox::Overworld {
        return SkyEffects::empty();
    }
    let ctx = EnvironmentContext { ticks: &[] };
    let mut effects =
        SkyEffects::DISC | SkyEffects::TWILIGHT | SkyEffects::CELESTIAL | SkyEffects::STARS;
    let clouds = attributes.plain_stack(PlainAttribute::VisualCloudColor);
    if clouds.is_dynamic() || color(clouds.evaluate(&ctx))[3] > 0.0 {
        effects |= SkyEffects::CLOUDS;
    }
    let occluder = attributes.plain_stack(PlainAttribute::VisualHasSkyOccluder);
    if occluder.is_dynamic() || occluder.evaluate(&ctx) == PlainValue::Boolean(true) {
        effects |= SkyEffects::OCCLUDER;
    }
    effects
}

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SkyFrame {
    pub uniform: SkyUniform,
    pub world_darkness: f32,
    pub effects: SkyEffects,
}

#[cfg(test)]
pub(crate) fn test_resolved<T: mcrs_minecraft_resource_id::Resolve>(named: T::Named) -> T {
    T::resolve(named, mcrs_minecraft_registry_fixtures::test_registries()).unwrap()
}

#[cfg(test)]
pub(crate) fn test_clock_count() -> usize {
    mcrs_minecraft_registry_fixtures::test_registries()
        .registry::<mcrs_minecraft_environment::WorldClock>()
        .unwrap()
        .values()
        .len()
}

#[cfg(test)]
pub(crate) fn test_dimension(
    name: &str,
) -> (
    DimensionAttributes,
    &'static mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile,
) {
    use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
    use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};

    let registries = mcrs_minecraft_registry_fixtures::test_registries();
    let types = registries.registry::<DimensionTypeFile>().unwrap();
    let location = ResourceLocationBuf::read(name).unwrap();
    let id = types.by_name(&location).unwrap();
    let key = ResourceKeyBuf::from_location(location);
    let attributes = DimensionAttributes::of_dimension(registries, &key, id).unwrap();
    (attributes, types.get(id).unwrap())
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_dimension_environment::environment::{
        DimensionAttributes, DimensionEnvironment, EnvironmentContext,
    };
    use mcrs_minecraft_environment::Timeline;
    use mcrs_minecraft_environment::WorldClocks;
    use mcrs_minecraft_environment_attribute::{PlainAttribute, PlainValue, argb_hex};
    use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;

    use super::*;
    use super::{test_clock_count, test_dimension, test_resolved};
    use mcrs_minecraft_registries::Named;

    const NOON: i64 = 6000;

    fn timeline(name: &str) -> Timeline {
        let bytes = mcrs_minecraft_client_jar::vanilla_file(&format!("timeline/{name}")).unwrap();
        test_resolved(serde_json::from_slice::<Timeline<Named>>(&bytes).unwrap())
    }

    #[derive(serde::Deserialize)]
    struct TimelineTag {
        values: Vec<String>,
    }

    fn tagged_timelines(tag: &str) -> Vec<Timeline> {
        fn collect(tag: &str, out: &mut Vec<String>) {
            let path = tag.trim_start_matches("minecraft:");
            let bytes =
                mcrs_minecraft_client_jar::vanilla_file(&format!("tags/timeline/{path}.json"))
                    .unwrap();
            let file: TimelineTag = serde_json::from_slice(&bytes).unwrap();
            for entry in &file.values {
                match entry.strip_prefix('#') {
                    Some(nested) => collect(nested, out),
                    None => out.push(entry.trim_start_matches("minecraft:").to_owned()),
                }
            }
        }
        let mut names = Vec::new();
        collect(tag, &mut names);
        names
            .iter()
            .map(|name| timeline(&format!("{name}.json")))
            .collect()
    }

    fn build(name: &str, timelines: &[Timeline]) -> DimensionAttributes {
        let (_, file) = test_dimension(name);
        let (dimension_type, environment) = file.split();
        let key = name.parse().unwrap();
        let borrowed: Vec<&Timeline> = timelines.iter().collect();
        DimensionAttributes::build(
            &DimensionEnvironment::of(&key, &dimension_type, &environment),
            &borrowed,
            test_clock_count(),
        )
        .unwrap()
    }

    fn overworld() -> DimensionAttributes {
        test_dimension("minecraft:overworld").0
    }

    fn ticks_at(attributes: &DimensionAttributes, total_ticks: i64) -> Vec<i64> {
        let mut ticks = Vec::new();
        attributes.clock_ticks(&WorldClocks::default(), &mut ticks);
        ticks.fill(total_ticks);
        ticks
    }

    fn context(ticks: &[i64]) -> EnvironmentContext<'_> {
        EnvironmentContext { ticks }
    }

    fn sampled(
        attributes: &DimensionAttributes,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> PlainValue {
        attributes
            .plain_stack(PlainAttribute::try_from(attribute).unwrap())
            .evaluate(ctx)
    }

    fn color(
        attributes: &DimensionAttributes,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> u32 {
        let hex = match sampled(attributes, attribute, ctx) {
            PlainValue::Rgb([red, green, blue]) => argb_hex([red, green, blue, 1.0]),
            PlainValue::Argb(channels) => argb_hex(channels),
            value => panic!("{attribute:?} is not a colour: {value:?}"),
        };
        u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap()
    }

    fn float(
        attributes: &DimensionAttributes,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> f32 {
        match sampled(attributes, attribute, ctx) {
            PlainValue::Float(value) => value,
            other => panic!("{attribute:?} is not a float: {other:?}"),
        }
    }

    fn stacks(attributes: &DimensionAttributes) -> SkyStacks {
        SkyStacks::compile(attributes)
    }

    fn time<'a>(previous: &'a [i64], current: &'a [i64], partial: f32) -> SkyTime<'a> {
        SkyTime {
            previous: context(previous),
            current: context(current),
            partial,
        }
    }

    #[test]
    fn the_dynamic_sky_attributes_come_from_the_loaded_timelines() {
        let dynamic: Vec<PlainAttribute> = stacks(&overworld()).dynamic().collect();
        assert_eq!(
            dynamic,
            [
                PlainAttribute::VisualSkyColor,
                PlainAttribute::VisualFogColor,
                PlainAttribute::VisualCloudColor,
                PlainAttribute::VisualSkyLightColor,
                PlainAttribute::VisualSunriseSunsetColor,
                PlainAttribute::VisualSkyLightFactor,
                PlainAttribute::VisualStarBrightness,
                PlainAttribute::VisualSunAngle,
                PlainAttribute::VisualMoonAngle,
                PlainAttribute::VisualStarAngle,
                PlainAttribute::VisualMoonPhase,
            ]
        );
    }

    #[test]
    fn a_track_for_cloud_height_makes_it_dynamic() {
        let mut timelines = tagged_timelines("in_overworld");
        timelines.push(test_resolved(
            serde_json::from_str::<Timeline<Named>>(
                r#"{
                    "clock": "minecraft:overworld",
                    "period_ticks": 24000,
                    "tracks": {
                        "minecraft:visual/cloud_height": {
                            "keyframes": [{"ticks": 0, "value": 192.33}, {"ticks": 12000, "value": 128.0}]
                        }
                    }
                }"#,
            )
            .unwrap(),
        ));
        let attributes = build("minecraft:overworld", &timelines);

        let dynamic: Vec<PlainAttribute> = stacks(&attributes).dynamic().collect();
        assert!(
            dynamic.contains(&PlainAttribute::VisualCloudHeight),
            "{dynamic:?}"
        );
        assert_eq!(dynamic.len(), 12);
    }

    #[test]
    fn one_evaluation_reads_the_frame_values() {
        let attributes = overworld();
        let compiled = stacks(&attributes);
        let ticks = ticks_at(&attributes, NOON);

        let values = compiled.evaluate(&time(&ticks, &ticks, 0.5));
        assert_eq!(values.sun_angle, 0.0);
        assert_eq!(values.cloud_height, 192.33);
        assert_eq!(compiled.evaluate(&time(&ticks, &ticks, 0.5)), values);
    }

    #[test]
    fn the_overworld_draws_the_whole_sky() {
        let key = SkyKey::of(&overworld());
        assert_eq!(key.skybox, Skybox::Overworld);
        assert_eq!(key.effects, SkyEffects::all());
        assert_eq!(key.draws(), 6);
    }

    #[test]
    fn the_nether_draws_no_sky() {
        let attributes = build(
            "minecraft:the_nether",
            &[timeline("villager_schedule.json")],
        );

        let ticks = ticks_at(&attributes, NOON);
        let ctx = context(&ticks);
        let key = SkyKey::of(&attributes);

        assert_eq!(key.skybox, Skybox::None);
        assert_eq!(key.effects, SkyEffects::empty());
        assert_eq!(key.draws(), 0);
        assert_eq!(SkyKey::of(&overworld()).draws() - key.draws(), 6);

        for id in [
            EnvironmentAttribute::VisualSunAngle,
            EnvironmentAttribute::VisualMoonAngle,
            EnvironmentAttribute::VisualStarAngle,
            EnvironmentAttribute::VisualStarBrightness,
        ] {
            assert_eq!(
                float(&attributes, id, &ctx),
                0.0,
                "{id:?} must be inert in the nether"
            );
        }
        assert_eq!(
            color(&attributes, EnvironmentAttribute::VisualCloudColor, &ctx) >> 24,
            0,
            "a fully transparent cloud colour is what removes the cloud draw"
        );
    }
}
