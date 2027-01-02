use glam::DVec3;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_location_predicate::{BlockHost, LocationView};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::EntityView;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;

pub trait LootWorld:
    LocationView
    + EntityView
    + ScoreView<<Self as EntityView>::Entity>
    + StorageView
    + EnvironmentView
    + WeatherView
    + ClockView
{
}

impl<W> LootWorld for W where
    W: LocationView
        + EntityView
        + ScoreView<<W as EntityView>::Entity>
        + StorageView
        + EnvironmentView
        + WeatherView
        + ClockView
        + ?Sized
{
}

pub trait ClockView {
    fn total_ticks(&self, clock: Id<WorldClock>) -> Option<i64>;
}

impl<F, E> ClockView for BlockHost<F, E> {
    fn total_ticks(&self, _: Id<WorldClock>) -> Option<i64> {
        None
    }
}

pub trait StorageView {
    fn storage_number(&self, storage: ResourceLocation<'_>, path: &NbtPath) -> Option<NbtNumber>;
}

impl<F, E> StorageView for BlockHost<F, E> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NbtNumber {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl NbtNumber {
    #[must_use]
    pub(crate) fn to_i32(self) -> i32 {
        match self {
            NbtNumber::Byte(value) => i32::from(value),
            NbtNumber::Short(value) => i32::from(value),
            NbtNumber::Int(value) => value,
            NbtNumber::Long(value) => value as i32,
            NbtNumber::Float(value) => value as i32,
            NbtNumber::Double(value) => value as i32,
        }
    }

    #[must_use]
    pub(crate) fn to_f32(self) -> f32 {
        match self {
            NbtNumber::Byte(value) => f32::from(value),
            NbtNumber::Short(value) => f32::from(value),
            NbtNumber::Int(value) => value as f32,
            NbtNumber::Long(value) => value as f32,
            NbtNumber::Float(value) => value,
            NbtNumber::Double(value) => value as f32,
        }
    }
}

pub trait ScoreView<E> {
    fn score(&self, holder: ScoreHolder<'_, E>, objective: &str) -> Option<i32>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreHolder<'a, E> {
    Entity(&'a E),
    Name(&'a str),
}

impl<F, E> ScoreView<E> for BlockHost<F, E> {
    fn score(&self, _: ScoreHolder<'_, E>, _: &str) -> Option<i32> {
        None
    }
}

pub trait EnvironmentView {
    fn environment_value(
        &self,
        attribute: EnvironmentAttribute,
        position: Option<DVec3>,
    ) -> Option<AttributeValue>;
}

impl<F, E> EnvironmentView for BlockHost<F, E> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

pub trait WeatherView {
    fn weather(&self) -> Option<WeatherLevel>;
}

impl<F, E> WeatherView for BlockHost<F, E> {
    fn weather(&self) -> Option<WeatherLevel> {
        None
    }
}
