#[cfg(feature = "bevy")]
use bevy_ecs::prelude::{Component, Resource};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

use crate::attribute_trace::{AttributeTrace, TraceKind, TraceModifier, TraceRow};
use crate::dimension_type::{DimensionTypeEnvironment, DimensionTypeFile};
use mcrs_minecraft_dimension::{DimensionType, Skybox};
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType as DimensionTypeKey};
use mcrs_minecraft_environment::{Timeline, Track};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_attribute::{
    AttributeValue, HeapAttribute, Interpolation, ModifierMap, PlainAttribute, PlainValue,
    default_plain, default_value, info,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::{
    Timeline as TimelineKey, WorldClock as WorldClockKey,
};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(Component))]
pub struct WeatherLevel {
    pub rain: f32,
    pub thunder: f32,
}

impl WeatherLevel {
    const STEP: f32 = 0.01;

    #[must_use]
    pub fn effective_thunder(self) -> f32 {
        self.thunder * self.rain
    }

    #[must_use]
    pub fn rains(self) -> bool {
        f64::from(self.rain) > 0.2
    }

    #[must_use]
    pub fn thunders(self) -> bool {
        f64::from(self.effective_thunder()) > 0.9
    }

    #[must_use]
    pub fn step_toward(self, target: Self) -> Self {
        Self {
            rain: approach(self.rain, target.rain),
            thunder: approach(self.thunder, target.thunder),
        }
    }
}

fn approach(value: f32, target: f32) -> f32 {
    if value < target {
        (value + WeatherLevel::STEP).min(target)
    } else if value > target {
        (value - WeatherLevel::STEP).max(target)
    } else {
        value
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EnvironmentError {
    #[error("a timeline runs on a clock the world clock registry does not hold")]
    UnknownClock,
    #[error("the registry set holds no `{0}` registry")]
    MissingRegistry(&'static str),
    #[error("the dimension type registry holds no entry {0}")]
    UnknownDimensionType(u16),
}

#[derive(Debug, Clone, PartialEq)]
struct TrackLayer {
    clock: usize,
    track: Track,
}

impl TrackLayer {
    fn ticks(&self, ctx: &EnvironmentContext) -> i64 {
        ctx.ticks.get(self.clock).copied().unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
struct AttributeStack {
    attribute: HeapAttribute,
    base: AttributeValue,
    dimension_entry: bool,
    tracks: Vec<TrackLayer>,
}

impl AttributeStack {
    fn evaluate(&self, ctx: &EnvironmentContext) -> AttributeValue {
        self.tracks
            .iter()
            .fold(self.base.clone(), |value, layer| {
                layer.track.apply(value, layer.ticks(ctx))
            })
            .sanitized(self.attribute.into())
    }

    fn trace(&self, ctx: &EnvironmentContext) -> AttributeTrace {
        trace(
            self.attribute.into(),
            self.base.clone(),
            self.dimension_entry,
            &self.tracks,
            ctx,
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlainStack {
    attribute: PlainAttribute,
    base: PlainValue,
    dimension_entry: bool,
    tracks: Vec<TrackLayer>,
}

impl PlainStack {
    #[must_use]
    pub fn is_dynamic(&self) -> bool {
        !self.tracks.is_empty()
    }

    #[must_use]
    pub fn evaluate(&self, ctx: &EnvironmentContext) -> PlainValue {
        self.tracks
            .iter()
            .fold(self.base, |value, layer| {
                layer.track.apply_plain(value, layer.ticks(ctx))
            })
            .sanitized(self.attribute.into())
    }

    fn trace(&self, ctx: &EnvironmentContext) -> AttributeTrace {
        trace(
            self.attribute.into(),
            self.base.into(),
            self.dimension_entry,
            &self.tracks,
            ctx,
        )
    }

    #[must_use]
    pub fn frame_value(
        &self,
        previous: &EnvironmentContext,
        current: &EnvironmentContext,
        partial: f32,
    ) -> PlainValue {
        let now = self.evaluate(current);
        if !self.is_dynamic() {
            return now;
        }
        PlainValue::interpolate(
            info(self.attribute.into()).kind,
            Interpolation::PartialTick,
            partial,
            self.evaluate(previous),
            now,
        )
    }
}

fn trace(
    attribute: EnvironmentAttribute,
    base: AttributeValue,
    dimension_entry: bool,
    tracks: &[TrackLayer],
    ctx: &EnvironmentContext,
) -> AttributeTrace {
    let mut rows = Vec::with_capacity(tracks.len() + 1);
    if dimension_entry || !tracks.is_empty() {
        rows.push(TraceRow {
            kind: TraceKind::BaseValue,
            index: None,
            modifier: None,
            value: base.clone(),
        });
    }
    let mut value = base;
    for (index, layer) in tracks.iter().enumerate() {
        let ticks = layer.ticks(ctx);
        let modifier = layer.track.sample(ticks).map(|argument| TraceModifier {
            operation: layer.track.modifier(),
            argument,
        });
        value = layer.track.apply(value, ticks);
        rows.push(TraceRow {
            kind: TraceKind::Timeline,
            index: Some(index),
            modifier,
            value: value.clone(),
        });
    }
    AttributeTrace {
        rows,
        value: value.sanitized(attribute),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DimensionEnvironment<'a> {
    pub attributes: &'a ModifierMap,
    pub skybox: Skybox,
    pub can_have_weather: bool,
}

impl<'a> DimensionEnvironment<'a> {
    pub fn of(
        dimension: &ResourceKeyBuf<Dimension>,
        dimension_type: &DimensionType,
        environment: &'a DimensionTypeEnvironment,
    ) -> Self {
        DimensionEnvironment {
            attributes: &environment.attributes,
            skybox: dimension_type.skybox,
            can_have_weather: dimension_type.has_skylight
                && !dimension_type.has_ceiling
                && *dimension != mcrs_minecraft_dimension_key::dimension_keys::THE_END,
        }
    }

    #[must_use]
    pub fn has_fast_lava(&self) -> bool {
        self.plain_base(PlainAttribute::GameplayFastLava) == PlainValue::Boolean(true)
    }

    fn plain_base(&self, attribute: PlainAttribute) -> PlainValue {
        let base = default_plain(attribute);
        self.attributes
            .get(attribute.into())
            .map_or(base, |entry| entry.apply_plain(base))
    }
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "bevy", derive(Resource))]
pub struct DimensionAttributes {
    skybox: Skybox,
    can_have_weather: bool,
    clocks: Vec<Id<WorldClockKey>>,
    plain: [PlainStack; PlainAttribute::COUNT],
    heap: [AttributeStack; HeapAttribute::COUNT],
}

impl DimensionAttributes {
    pub fn build(
        dimension: &DimensionEnvironment,
        timelines: &[&Timeline],
        clock_count: usize,
    ) -> Result<Self, EnvironmentError> {
        let mut plain = PlainAttribute::ALL.map(|attribute| PlainStack {
            attribute,
            base: dimension.plain_base(attribute),
            dimension_entry: dimension.attributes.get(attribute.into()).is_some(),
            tracks: Vec::new(),
        });
        let mut heap = HeapAttribute::ALL.map(|attribute| {
            let base = default_value(attribute.into());
            let entry = dimension.attributes.get(attribute.into());
            AttributeStack {
                attribute,
                dimension_entry: entry.is_some(),
                base: match entry {
                    Some(entry) => entry.apply(base),
                    None => base,
                },
                tracks: Vec::new(),
            }
        });

        let mut clocks: Vec<Id<WorldClockKey>> = Vec::new();
        for timeline in timelines {
            if timeline.clock.index() >= clock_count {
                return Err(EnvironmentError::UnknownClock);
            }
            let clock =
                if let Some(known) = clocks.iter().position(|known| *known == timeline.clock) {
                    known
                } else {
                    clocks.push(timeline.clock);
                    clocks.len() - 1
                };
            for (attribute, track) in &timeline.tracks {
                let layer = TrackLayer {
                    clock,
                    track: track.clone(),
                };
                match PlainAttribute::try_from(*attribute) {
                    Ok(attribute) => attribute.select_mut(&mut plain).tracks.push(layer),
                    Err(attribute) => attribute.select_mut(&mut heap).tracks.push(layer),
                }
            }
        }

        Ok(DimensionAttributes {
            skybox: dimension.skybox,
            can_have_weather: dimension.can_have_weather,
            clocks,
            plain,
            heap,
        })
    }

    pub fn of_dimension(
        registries: &Registries,
        dimension: &ResourceKeyBuf<Dimension>,
        dimension_type: Id<DimensionTypeKey>,
    ) -> Result<Self, EnvironmentError> {
        let timelines = registries
            .registry::<Timeline>()
            .ok_or(EnvironmentError::MissingRegistry("timeline"))?;
        let timeline_tags = registries
            .tags::<TimelineKey>()
            .ok_or(EnvironmentError::MissingRegistry("timeline"))?;
        let world_clocks = registries
            .registry::<WorldClock>()
            .ok_or(EnvironmentError::MissingRegistry("world_clock"))?;
        let dimension_types = registries
            .registry::<DimensionTypeFile>()
            .ok_or(EnvironmentError::MissingRegistry("dimension_type"))?;
        let (dimension_type, environment) =
            Id::checked(dimension_type.number(), dimension_types.len())
                .and_then(|id| dimension_types.get(id))
                .ok_or(EnvironmentError::UnknownDimensionType(
                    dimension_type.number(),
                ))?
                .split();

        let dimension_timelines: Vec<&Timeline> = environment
            .timelines
            .ids(&timeline_tags)
            .filter_map(|id| timelines.values().get(id.index()))
            .collect();

        Self::build(
            &DimensionEnvironment::of(dimension, &dimension_type, &environment),
            &dimension_timelines,
            world_clocks.len(),
        )
    }

    #[must_use]
    pub fn plain_stack(&self, attribute: PlainAttribute) -> &PlainStack {
        attribute.select(&self.plain)
    }

    fn heap_stack(&self, attribute: HeapAttribute) -> &AttributeStack {
        attribute.select(&self.heap)
    }

    #[must_use]
    pub fn skybox(&self) -> Skybox {
        self.skybox
    }

    #[must_use]
    pub fn can_have_weather(&self) -> bool {
        self.can_have_weather
    }

    #[must_use]
    pub fn clocks(&self) -> &[Id<WorldClockKey>] {
        &self.clocks
    }

    pub fn clock_ticks(&self, clocks: &WorldClocks, out: &mut Vec<i64>) {
        out.clear();
        out.extend(
            self.clocks
                .iter()
                .map(|id| clocks.get(*id).map_or(0, |state| state.total_ticks)),
        );
    }

    #[must_use]
    pub fn value(
        &self,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> AttributeValue {
        match PlainAttribute::try_from(attribute) {
            Ok(attribute) => self.plain_stack(attribute).evaluate(ctx).into(),
            Err(attribute) => self.heap_stack(attribute).evaluate(ctx),
        }
    }

    #[must_use]
    pub fn trace(
        &self,
        attribute: EnvironmentAttribute,
        ctx: &EnvironmentContext,
    ) -> AttributeTrace {
        match PlainAttribute::try_from(attribute) {
            Ok(attribute) => self.plain_stack(attribute).trace(ctx),
            Err(attribute) => self.heap_stack(attribute).trace(ctx),
        }
    }
}

pub struct EnvironmentContext<'a> {
    pub ticks: &'a [i64],
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_environment_modifier::Operation;
    use mcrs_minecraft_resource::rl;

    use super::*;

    const ATTRIBUTE: PlainAttribute = PlainAttribute::VisualStarBrightness;

    fn trace(entries: &ModifierMap) -> AttributeTrace {
        let environment = DimensionEnvironment {
            attributes: entries,
            skybox: Skybox::default(),
            can_have_weather: false,
        };
        let attributes = DimensionAttributes::build(&environment, &[], 0).unwrap();
        attributes.trace(ATTRIBUTE.into(), &EnvironmentContext { ticks: &[] })
    }

    #[test]
    fn an_attribute_without_a_layer_has_no_row() {
        let trace = trace(&ModifierMap::default());
        assert!(trace.rows.is_empty());
        assert_eq!(trace.value, default_value(ATTRIBUTE.into()));
    }

    #[test]
    fn a_dimension_entry_folds_into_the_base_value_row() {
        let mut entries = ModifierMap::default();
        entries
            .modify(
                rl!("minecraft:visual/star_brightness"),
                Operation::Override,
                0.5_f32,
            )
            .unwrap();
        let trace = trace(&entries);
        assert_eq!(trace.rows.len(), 1);
        assert_eq!(trace.rows[0].kind, TraceKind::BaseValue);
        assert_eq!(trace.rows[0].index, None);
        assert_eq!(
            trace.rows[0].value,
            AttributeValue::Plain(PlainValue::Float(0.5))
        );
        assert_eq!(trace.value, AttributeValue::Plain(PlainValue::Float(0.5)));
    }
}
