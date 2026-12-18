use bevy::prelude::*;

use mcrs_minecraft_dimension::Skybox;
use mcrs_minecraft_dimension_environment::environment::{
    AttributeStack, DimensionAttributes, EnvironmentContext, WeatherLevel,
};
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_fog::{CameraMedium, FogInputs, FogParameters};

use mcrs_minecraft_render::sky::SkyEffects;

const SKY_ATTRIBUTES: [EnvironmentAttribute; 23] = [
    EnvironmentAttribute::VisualSkyColor,
    EnvironmentAttribute::VisualFogColor,
    EnvironmentAttribute::VisualCloudColor,
    EnvironmentAttribute::VisualSkyLightColor,
    EnvironmentAttribute::VisualSkyLightFactor,
    EnvironmentAttribute::VisualSunriseSunsetColor,
    EnvironmentAttribute::VisualStarBrightness,
    EnvironmentAttribute::VisualSunAngle,
    EnvironmentAttribute::VisualMoonAngle,
    EnvironmentAttribute::VisualStarAngle,
    EnvironmentAttribute::VisualMoonPhase,
    EnvironmentAttribute::VisualAmbientLightColor,
    EnvironmentAttribute::VisualBlockLightTint,
    EnvironmentAttribute::VisualNightVisionColor,
    EnvironmentAttribute::VisualWaterFogColor,
    EnvironmentAttribute::VisualCloudFogEndDistance,
    EnvironmentAttribute::VisualCloudHeight,
    EnvironmentAttribute::VisualFogEndDistance,
    EnvironmentAttribute::VisualFogStartDistance,
    EnvironmentAttribute::VisualSkyFogEndDistance,
    EnvironmentAttribute::VisualWaterFogEndDistance,
    EnvironmentAttribute::VisualWaterFogStartDistance,
    EnvironmentAttribute::VisualHasSkyOccluder,
];

pub type SkyValues = [Option<SkyValue>; EnvironmentAttribute::ALL.len()];

fn value_of(values: &SkyValues, attribute: EnvironmentAttribute) -> Option<SkyValue> {
    values.get(attribute.id().index()).copied().flatten()
}

fn set_value(values: &mut SkyValues, attribute: EnvironmentAttribute, value: SkyValue) {
    if let Some(slot) = values.get_mut(attribute.id().index()) {
        *slot = Some(value);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkyValue {
    Scalar(f32),
    Color([f32; 4]),
}

impl SkyValue {
    pub fn color(self) -> [f32; 4] {
        match self {
            SkyValue::Color(channels) => channels,
            SkyValue::Scalar(_) => [0.0; 4],
        }
    }
}

fn stack_value(
    attributes: &DimensionAttributes,
    attribute: EnvironmentAttribute,
    ctx: &EnvironmentContext,
) -> SkyValue {
    attributes
        .stack(attribute)
        .map_or(SkyValue::Scalar(0.0), |stack| {
            sky_value(&stack.evaluate(ctx))
        })
}

fn sky_value(value: &AttributeValue) -> SkyValue {
    match value {
        AttributeValue::Rgb([red, green, blue]) => SkyValue::Color([*red, *green, *blue, 1.0]),
        AttributeValue::Argb(channels) => SkyValue::Color(*channels),
        AttributeValue::Float(v) => SkyValue::Scalar(*v),
        AttributeValue::Integer(v) => SkyValue::Scalar(*v as f32),
        AttributeValue::MoonPhase(phase) => SkyValue::Scalar(phase.index() as f32),
        AttributeValue::Boolean(v) => SkyValue::Scalar(if *v { 1.0 } else { 0.0 }),
        _ => SkyValue::Scalar(0.0),
    }
}

pub struct SkyTime<'a> {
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
    pub fn draws(self) -> u32 {
        self.effects.bits().count_ones()
    }
}

#[derive(Debug, Clone)]
pub struct SkyLayout {
    frame: Vec<EnvironmentAttribute>,
    constant: Vec<EnvironmentAttribute>,
}

impl SkyLayout {
    pub fn derive(attributes: &DimensionAttributes) -> Self {
        let (frame, constant) = SKY_ATTRIBUTES.into_iter().partition(|attribute| {
            attributes
                .stack(*attribute)
                .is_some_and(AttributeStack::is_dynamic)
        });

        SkyLayout { frame, constant }
    }

    #[cfg(test)]
    pub fn frame_attributes(&self) -> impl Iterator<Item = EnvironmentAttribute> + '_ {
        self.frame.iter().copied()
    }

    #[cfg(test)]
    pub fn constant_attributes(&self) -> impl Iterator<Item = EnvironmentAttribute> + '_ {
        self.constant.iter().copied()
    }

    pub fn evaluate(
        &self,
        attributes: &DimensionAttributes,
        time: &SkyTime,
        camera: Vec3,
        weather: WeatherLevel,
        frame: &mut SkyFrame,
    ) {
        frame.camera = camera.to_array();
        frame.rain = weather.rain;
        frame.thunder = weather.thunder;
        frame.values = [None; EnvironmentAttribute::ALL.len()];
        for &attribute in &self.frame {
            let value = attributes
                .stack(attribute)
                .map_or(SkyValue::Scalar(0.0), |stack| {
                    sky_value(&stack.frame_value(&time.previous, &time.current, time.partial))
                });
            set_value(&mut frame.values, attribute, value);
        }
    }

    pub fn constants(
        &self,
        attributes: &DimensionAttributes,
        ctx: &EnvironmentContext,
    ) -> SkyStatic {
        let skybox = attributes.skybox();
        let mut values = [None; EnvironmentAttribute::ALL.len()];
        for &attribute in &self.constant {
            set_value(
                &mut values,
                attribute,
                stack_value(attributes, attribute, ctx),
            );
        }

        SkyStatic {
            key: SkyKey {
                skybox,
                effects: effects(skybox, attributes, ctx),
            },
            values,
        }
    }
}

fn effects(
    skybox: Skybox,
    attributes: &DimensionAttributes,
    ctx: &EnvironmentContext,
) -> SkyEffects {
    if skybox != Skybox::Overworld {
        return SkyEffects::empty();
    }
    let mut effects =
        SkyEffects::DISC | SkyEffects::TWILIGHT | SkyEffects::CELESTIAL | SkyEffects::STARS;
    let clouds = attributes
        .stack(EnvironmentAttribute::VisualCloudColor)
        .is_some_and(|stack| {
            stack.is_dynamic() || sky_value(&stack.evaluate(ctx)).color()[3] > 0.0
        });
    if clouds {
        effects |= SkyEffects::CLOUDS;
    }
    let occluder = attributes
        .stack(EnvironmentAttribute::VisualHasSkyOccluder)
        .is_some_and(|stack| {
            stack.is_dynamic() || matches!(stack.evaluate(ctx), AttributeValue::Boolean(true))
        });
    if occluder {
        effects |= SkyEffects::OCCLUDER;
    }
    effects
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct SkyFrame {
    camera: [f32; 3],
    pub rain: f32,
    pub thunder: f32,
    pub medium: CameraMedium,
    pub values: SkyValues,
    pub fog: FogParameters,
}

impl Default for SkyFrame {
    fn default() -> Self {
        Self {
            camera: [0.0; 3],
            rain: 0.0,
            thunder: 0.0,
            medium: CameraMedium::Air,
            values: [None; EnvironmentAttribute::ALL.len()],
            fog: FogParameters::from_inputs(&FogInputs::default()),
        }
    }
}

impl SkyFrame {
    pub fn get(&self, attribute: EnvironmentAttribute) -> Option<SkyValue> {
        value_of(&self.values, attribute)
    }

    #[must_use]
    pub(crate) fn camera_below(&self, y: f32) -> bool {
        self.camera[1] < y
    }

    pub(crate) fn derive_fog_for_medium(
        &mut self,
        inputs: &FogInputs,
        medium: CameraMedium,
    ) -> FogParameters {
        self.medium = medium;
        self.fog = FogParameters::from_inputs_for_medium(inputs, medium);
        self.fog
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkyStatic {
    pub key: SkyKey,
    pub values: SkyValues,
}

impl SkyStatic {
    pub fn get(&self, attribute: EnvironmentAttribute) -> Option<SkyValue> {
        value_of(&self.values, attribute)
    }
}

#[cfg(test)]
pub(crate) fn test_resolved<T: mcrs_minecraft_registries::Resolve>(named: T::Named) -> T {
    T::resolve(named, mcrs_minecraft_registry_fixtures::test_registries()).unwrap()
}

#[cfg(test)]
pub(crate) fn test_clock_count() -> usize {
    mcrs_minecraft_registry_fixtures::test_registries()
        .registry::<mcrs_minecraft_environment::WorldClock>()
        .unwrap()
        .len()
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_dimension_environment::environment::{
        DimensionAttributes, DimensionEnvironment, EnvironmentContext, WeatherLevel,
    };
    use mcrs_minecraft_environment::Timeline;
    use mcrs_minecraft_environment::{ClockTime, WorldClocks};
    use mcrs_minecraft_environment_attribute::ModifierMap;

    use super::*;
    use super::{test_clock_count, test_resolved};
    use mcrs_minecraft_registries::Named;

    const NOON: i64 = 6000;

    #[derive(serde::Deserialize)]
    struct Dimension {
        has_skylight: bool,
        has_ceiling: bool,
        #[serde(default)]
        skybox: Skybox,
        #[serde(default)]
        attributes: ModifierMap,
    }

    fn dimension_type(name: &str) -> Dimension {
        let bytes = std::fs::read(
            mcrs_minecraft_client_jar::vanilla_dir()
                .expect("the vanilla data pack is installed")
                .join("dimension_type")
                .join(name),
        )
        .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn timeline(name: &str) -> Timeline {
        let bytes = std::fs::read(
            mcrs_minecraft_client_jar::vanilla_dir()
                .expect("the vanilla data pack is installed")
                .join("timeline")
                .join(name),
        )
        .unwrap();
        test_resolved(serde_json::from_slice::<Timeline<Named>>(&bytes).unwrap())
    }

    #[derive(serde::Deserialize)]
    struct TimelineTag {
        values: Vec<String>,
    }

    fn tagged_timelines(tag: &str) -> Vec<Timeline> {
        fn collect(tag: &str, out: &mut Vec<String>) {
            let path = mcrs_minecraft_client_jar::vanilla_dir()
                .expect("the vanilla data pack is installed")
                .join("tags/timeline")
                .join(format!("{}.json", tag.trim_start_matches("minecraft:")));
            let file: TimelineTag = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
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

    fn shape(proto: &Dimension) -> DimensionEnvironment<'_> {
        DimensionEnvironment {
            attributes: &proto.attributes,
            skybox: proto.skybox,
            can_have_weather: proto.has_skylight && !proto.has_ceiling,
        }
    }

    fn build(file: &str, timelines: &[Timeline]) -> DimensionAttributes {
        let proto = dimension_type(file);
        let borrowed: Vec<&Timeline> = timelines.iter().collect();
        DimensionAttributes::build(&shape(&proto), &borrowed, test_clock_count()).unwrap()
    }

    fn overworld() -> (DimensionAttributes, Vec<Timeline>) {
        let timelines = tagged_timelines("in_overworld");
        (build("overworld.json", &timelines), timelines)
    }

    fn ticks_at(attributes: &DimensionAttributes, total_ticks: i64) -> Vec<i64> {
        let mut clocks = WorldClocks::default();
        for clock in attributes.clocks() {
            clocks.insert(
                *clock,
                ClockTime {
                    total_ticks,
                    ..ClockTime::default()
                },
            );
        }
        let mut ticks = Vec::new();
        attributes.clock_ticks(&clocks, &mut ticks);
        ticks
    }

    fn context(ticks: &[i64]) -> EnvironmentContext<'_> {
        EnvironmentContext { ticks }
    }

    fn color(
        attributes: &DimensionAttributes,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> u32 {
        let value = attributes.value(attribute, ctx).unwrap();
        value
            .packed_argb()
            .unwrap_or_else(|| panic!("{attribute:?} is not a colour: {value:?}"))
    }

    fn float(
        attributes: &DimensionAttributes,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> f32 {
        match attributes.value(attribute, ctx).unwrap() {
            AttributeValue::Float(value) => value,
            other => panic!("{attribute:?} is not a float: {other:?}"),
        }
    }

    #[test]
    fn the_dimension_constant_set_comes_from_the_loaded_timelines() {
        let (attributes, _timelines) = overworld();
        let layout = SkyLayout::derive(&attributes);

        let frame: Vec<EnvironmentAttribute> = layout.frame_attributes().collect();
        let constant: Vec<EnvironmentAttribute> = layout.constant_attributes().collect();
        assert_eq!(frame.len() + constant.len(), SKY_ATTRIBUTES.len());
        assert_eq!(frame.len(), 11, "{frame:?}");
        assert_eq!(
            constant.len(),
            12,
            "the 14 constants less the two particle payloads"
        );

        for attribute in [
            EnvironmentAttribute::VisualSkyColor,
            EnvironmentAttribute::VisualFogColor,
            EnvironmentAttribute::VisualCloudColor,
            EnvironmentAttribute::VisualSkyLightColor,
            EnvironmentAttribute::VisualSkyLightFactor,
            EnvironmentAttribute::VisualSunriseSunsetColor,
            EnvironmentAttribute::VisualStarBrightness,
            EnvironmentAttribute::VisualSunAngle,
            EnvironmentAttribute::VisualMoonAngle,
            EnvironmentAttribute::VisualStarAngle,
            EnvironmentAttribute::VisualMoonPhase,
        ] {
            assert!(
                frame.contains(&attribute),
                "{attribute:?} has a track and belongs in the frame block"
            );
        }
        assert!(constant.contains(&EnvironmentAttribute::VisualCloudHeight));
    }

    #[test]
    fn a_track_for_cloud_height_moves_it_into_the_frame_block() {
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
        let attributes = build("overworld.json", &timelines);
        let layout = SkyLayout::derive(&attributes);

        let frame: Vec<EnvironmentAttribute> = layout.frame_attributes().collect();
        assert!(
            frame.contains(&EnvironmentAttribute::VisualCloudHeight),
            "{frame:?}"
        );
        assert!(
            !layout
                .constant_attributes()
                .any(|attribute| attribute == EnvironmentAttribute::VisualCloudHeight)
        );
        assert_eq!(frame.len(), 12);
    }

    #[test]
    fn one_pass_fills_the_frame_block_in_layout_order() {
        let (attributes, _timelines) = overworld();
        let layout = SkyLayout::derive(&attributes);
        let ticks = ticks_at(&attributes, NOON);
        let weather = WeatherLevel {
            rain: 0.5,
            thunder: 0.25,
        };

        let mut frame = SkyFrame::default();
        let time = SkyTime {
            previous: context(&ticks),
            current: context(&ticks),
            partial: 0.5,
        };
        let camera = Vec3::new(8.0, 64.0, -8.0);
        layout.evaluate(&attributes, &time, camera, weather, &mut frame);

        assert_eq!(
            frame.values.iter().flatten().count(),
            layout.frame_attributes().count()
        );
        assert_eq!(frame.camera, [8.0, 64.0, -8.0]);
        assert_eq!((frame.rain, frame.thunder), (0.5, 0.25));
        assert_eq!(
            frame.get(EnvironmentAttribute::VisualSunAngle),
            Some(SkyValue::Scalar(0.0))
        );

        let before = frame.values;
        layout.evaluate(&attributes, &time, camera, weather, &mut frame);
        assert_eq!(frame.values, before);
    }

    #[test]
    fn the_overworld_draws_the_whole_sky() {
        let (attributes, _timelines) = overworld();
        let layout = SkyLayout::derive(&attributes);
        let ticks = ticks_at(&attributes, NOON);

        let constants = layout.constants(&attributes, &context(&ticks));
        assert_eq!(constants.key.skybox, Skybox::Overworld);
        assert_eq!(constants.key.effects, SkyEffects::all());
        assert_eq!(constants.key.draws(), 6);
        assert_eq!(
            constants.get(EnvironmentAttribute::VisualCloudHeight),
            Some(SkyValue::Scalar(192.33))
        );
    }

    #[test]
    fn the_nether_draws_no_sky() {
        let nether_timelines = [timeline("villager_schedule.json")];
        let borrowed: Vec<&Timeline> = nether_timelines.iter().collect();
        let proto = dimension_type("the_nether.json");
        let attributes =
            DimensionAttributes::build(&shape(&proto), &borrowed, test_clock_count()).unwrap();

        let layout = SkyLayout::derive(&attributes);
        let ticks = ticks_at(&attributes, NOON);
        let ctx = context(&ticks);
        let constants = layout.constants(&attributes, &ctx);

        assert_eq!(constants.key.skybox, Skybox::None);
        assert_eq!(constants.key.effects, SkyEffects::empty());
        assert_eq!(constants.key.draws(), 0);

        let overworld_draws = {
            let (overworld, _timelines) = overworld();
            SkyLayout::derive(&overworld)
                .constants(&overworld, &context(&ticks_at(&overworld, NOON)))
                .key
                .draws()
        };
        assert_eq!(overworld_draws - constants.key.draws(), 6);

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
