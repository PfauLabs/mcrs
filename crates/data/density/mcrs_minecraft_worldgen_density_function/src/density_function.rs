use crate::args::{
    BlendedNoiseArguments, GradientArguments, MAX_SURFACE_LOWER_BOUND, MIN_SURFACE_LOWER_BOUND,
    ScaleValue, SmearScaleMultiplier, SurfaceLowerBound, UpscaleAxis,
};
use crate::constant_value::{ConstantValue, bare_value};
use crate::distance_metric::DistanceMetric;
use crate::noise_settings::NoiseSettings;
use crate::noise_value::{MAX_REASONABLE_NOISE_VALUE, NoiseValue};
use crate::tiling::Tiling;
use mcrs_minecraft_codec::Validate;
use mcrs_minecraft_codec::validated;
use mcrs_minecraft_core::Axis;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_noise::proto::{HashableF64, NoiseHolder};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use serde::de::{Error, IgnoredAny, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU32;
use std::ops::{Add, Bound, Div, Mul, RangeBounds, RangeInclusive, Sub};

validated!(ClampArguments, IntervalSelectArguments);

pub type Df = DensityFunctionHolder;

#[data_value]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "bevy", derive(bevy_asset::Asset, bevy_reflect::TypePath))]
pub enum DensityFunctionHolder {
    Value(#[serde(with = "bare_value")] ConstantValue),
    Reference(ResourceLocationBuf),
    Owned(Box<ProtoDensityFunction>),
}

impl mcrs_minecraft_resource::RegistryValue for DensityFunctionHolder {
    type Registry = crate::registry_keys::DensityFunctionHolder;
}

mcrs_minecraft_registries::resolve_as_is!(DensityFunctionHolder);

impl DensityFunctionHolder {
    fn as_constant(&self) -> Option<f32> {
        match self {
            Self::Value(c) => Some(c.value.0),
            Self::Owned(f) => match &**f {
                ProtoDensityFunction::Constant(c) => Some(c.value.0),
                _ => None,
            },
            Self::Reference(_) => None,
        }
    }

    pub fn is_zero_constant(&self) -> bool {
        self.as_constant().is_some_and(|v| v.to_bits() == 0)
    }
}

#[data_value(
    registry = crate::density_function_type_keys::DensityFunctionType,
    unsupported(DomainWarp)
)]
#[derive(Hash, Eq, PartialEq, Debug, Clone)]
pub enum ProtoDensityFunction {
    Constant(ConstantValue),
    BlendAlpha,
    BlendOffset,
    Beardifier,
    Noise {
        noise: NoiseHolder,
        xz_scale: HashableF64,
        y_scale: HashableF64,
        #[serde(default = "zero_holder", skip_serializing_if = "is_zero_holder")]
        shift_x: DensityFunctionHolder,
        #[serde(default = "zero_holder", skip_serializing_if = "is_zero_holder")]
        shift_y: DensityFunctionHolder,
        #[serde(default = "zero_holder", skip_serializing_if = "is_zero_holder")]
        shift_z: DensityFunctionHolder,
    },
    EndOuterIslands,
    DistanceToPoint {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        point: [i32; 3],
        metric: DistanceMetric,
    },
    Gradient(GradientArguments),
    ShiftA {
        noise: NoiseHolder,
    },
    ShiftB {
        noise: NoiseHolder,
    },
    Shift {
        noise: NoiseHolder,
    },
    Abs {
        input: DensityFunctionHolder,
    },
    Square {
        input: DensityFunctionHolder,
    },
    Cube {
        input: DensityFunctionHolder,
    },
    Sqrt {
        input: DensityFunctionHolder,
    },
    HalfNegative {
        input: DensityFunctionHolder,
    },
    QuarterNegative {
        input: DensityFunctionHolder,
    },
    Reciprocal {
        input: DensityFunctionHolder,
    },
    Negate {
        input: DensityFunctionHolder,
    },
    Squeeze {
        input: DensityFunctionHolder,
    },
    Log {
        input: DensityFunctionHolder,
    },
    Sign {
        input: DensityFunctionHolder,
    },
    Floor {
        input: DensityFunctionHolder,
        #[serde(default = "one_holder", skip_serializing_if = "is_one_holder")]
        multiple: DensityFunctionHolder,
    },
    Round {
        input: DensityFunctionHolder,
        #[serde(default = "one_holder", skip_serializing_if = "is_one_holder")]
        multiple: DensityFunctionHolder,
    },
    Ceil {
        input: DensityFunctionHolder,
        #[serde(default = "one_holder", skip_serializing_if = "is_one_holder")]
        multiple: DensityFunctionHolder,
    },
    Truncate {
        input: DensityFunctionHolder,
        #[serde(default = "one_holder", skip_serializing_if = "is_one_holder")]
        multiple: DensityFunctionHolder,
    },
    Add {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Sub {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Mul {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Div {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Min {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Max {
        left: DensityFunctionHolder,
        right: DensityFunctionHolder,
    },
    Pow {
        base: DensityFunctionHolder,
        exponent: DensityFunctionHolder,
    },
    Spline {
        spline: ProtoSpline,
    },
    Lerp {
        alpha: DensityFunctionHolder,
        first: DensityFunctionHolder,
        second: DensityFunctionHolder,
    },
    Clamp(ClampArguments),
    RangeChoice {
        input: DensityFunctionHolder,
        min_inclusive: NoiseValue,
        max_exclusive: NoiseValue,
        when_in_range: DensityFunctionHolder,
        when_out_of_range: DensityFunctionHolder,
    },
    IntervalSelect(IntervalSelectArguments),
    Cache {
        input: DensityFunctionHolder,
    },
    BlendDensity {
        input: DensityFunctionHolder,
    },
    Upscale {
        input: DensityFunctionHolder,
        x: UpscaleAxis,
        y: UpscaleAxis,
        z: UpscaleAxis,
    },
    Slice {
        axis: Axis,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        coordinate: i32,
        input: DensityFunctionHolder,
    },
    FindTopSurface {
        density: DensityFunctionHolder,
        upper_bound: DensityFunctionHolder,
        lower_bound: SurfaceLowerBound,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        cell_height: NonZeroU32,
    },
    OldBlendedNoise(BlendedNoiseArguments),
}

fn zero_holder() -> DensityFunctionHolder {
    DensityFunctionHolder::ZERO
}

fn is_zero_holder(shift: &DensityFunctionHolder) -> bool {
    shift.is_zero_constant()
}

fn one_holder() -> DensityFunctionHolder {
    DensityFunctionHolder::from(1.0)
}

fn is_one_holder(multiple: &DensityFunctionHolder) -> bool {
    multiple
        .as_constant()
        .is_some_and(|v| v.to_bits() == 1.0f32.to_bits())
}

#[derive(Hash, PartialEq, Eq, Debug, Clone, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct ClampArguments {
    pub input: DensityFunctionHolder,
    pub min: NoiseValue,
    pub max: NoiseValue,
}

impl Validate for ClampArguments {
    fn validate(&self) -> Result<(), String> {
        if self.max.0 < self.min.0 {
            return Err(format!(
                "min ({}) must be less than or equal to max ({})",
                self.min.0, self.max.0
            ));
        }
        Ok(())
    }
}

#[derive(Hash, PartialEq, Eq, Debug, Clone, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct IntervalSelectArguments {
    pub input: DensityFunctionHolder,
    pub thresholds: Vec<NoiseValue>,
    pub functions: Vec<DensityFunctionHolder>,
}

impl Validate for IntervalSelectArguments {
    fn validate(&self) -> Result<(), String> {
        if self.functions.len() < 2 {
            return Err(format!(
                "List must have at least 2 elements: {}",
                self.functions.len()
            ));
        }
        if self.thresholds.len() != self.functions.len() - 1 {
            return Err(format!(
                "Expected {} thresholds for {} functions, but got {}",
                self.functions.len() - 1,
                self.functions.len(),
                self.thresholds.len()
            ));
        }
        let out_of_order = self
            .thresholds
            .iter()
            .zip(self.thresholds.iter().skip(1))
            .any(|(a, b)| a.0.total_cmp(&b.0).is_gt());
        if out_of_order {
            return Err("Threshold values must be ordered from smallest to largest".to_string());
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum ProtoSpline {
    Constant(f32),
    Multipoint {
        coordinate: DensityFunctionHolder,
        points: Box<[SplinePoint]>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SplinePoint {
    pub location: f32,
    pub value: ProtoSpline,
    pub derivative: f32,
}

impl ProtoSpline {
    pub fn visit_coordinates(&self, f: &mut impl FnMut(&DensityFunctionHolder)) {
        if let ProtoSpline::Multipoint { coordinate, points } = self {
            f(coordinate);
            for point in points {
                point.value.visit_coordinates(f);
            }
        }
    }

    pub fn map_values(self, f: impl Fn(f32) -> f32 + Copy) -> Self {
        match self {
            ProtoSpline::Constant(value) => ProtoSpline::Constant(f(value)),
            ProtoSpline::Multipoint { coordinate, points } => ProtoSpline::Multipoint {
                coordinate,
                points: points
                    .into_vec()
                    .into_iter()
                    .map(|point| SplinePoint {
                        value: point.value.map_values(f),
                        ..point
                    })
                    .collect(),
            },
        }
    }
}

impl PartialEq for ProtoSpline {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Constant(a), Self::Constant(b)) => a.to_bits() == b.to_bits(),
            (
                Self::Multipoint { coordinate, points },
                Self::Multipoint {
                    coordinate: other_coordinate,
                    points: other_points,
                },
            ) => coordinate == other_coordinate && points == other_points,
            _ => false,
        }
    }
}

impl Eq for ProtoSpline {}

impl Hash for ProtoSpline {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Constant(value) => {
                0u8.hash(state);
                value.to_bits().hash(state);
            }
            Self::Multipoint { coordinate, points } => {
                1u8.hash(state);
                coordinate.hash(state);
                points.hash(state);
            }
        }
    }
}

impl PartialEq for SplinePoint {
    fn eq(&self, other: &Self) -> bool {
        self.location.to_bits() == other.location.to_bits()
            && self.value == other.value
            && self.derivative.to_bits() == other.derivative.to_bits()
    }
}

impl Eq for SplinePoint {}

impl Hash for SplinePoint {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.location.to_bits().hash(state);
        self.value.hash(state);
        self.derivative.to_bits().hash(state);
    }
}

impl Serialize for ProtoSpline {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ProtoSpline::Constant(value) => serializer.serialize_f32(*value),
            ProtoSpline::Multipoint { coordinate, points } => {
                let mut multipoint = serializer.serialize_struct("ProtoSpline", 2)?;
                multipoint.serialize_field("coordinate", coordinate)?;
                multipoint.serialize_field("points", points)?;
                multipoint.end()
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum SplineField {
    Coordinate,
    Points,
    #[serde(other)]
    Unknown,
}

impl<'de> Deserialize<'de> for ProtoSpline {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SplineVisitor;

        impl<'de> Visitor<'de> for SplineVisitor {
            type Value = ProtoSpline;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a float or a spline object")
            }

            fn visit_f64<E: Error>(self, value: f64) -> Result<ProtoSpline, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_i64<E: Error>(self, value: i64) -> Result<ProtoSpline, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_u64<E: Error>(self, value: u64) -> Result<ProtoSpline, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ProtoSpline, A::Error> {
                let mut coordinate = None;
                let mut points = None;
                while let Some(field) = map.next_key()? {
                    match field {
                        SplineField::Coordinate if coordinate.is_some() => {
                            return Err(A::Error::duplicate_field("coordinate"));
                        }
                        SplineField::Coordinate => coordinate = Some(map.next_value()?),
                        SplineField::Points if points.is_some() => {
                            return Err(A::Error::duplicate_field("points"));
                        }
                        SplineField::Points => points = Some(map.next_value()?),
                        SplineField::Unknown => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let coordinate = coordinate.ok_or_else(|| A::Error::missing_field("coordinate"))?;
                let points: Box<[SplinePoint]> =
                    points.ok_or_else(|| A::Error::missing_field("points"))?;
                if points.is_empty() {
                    return Err(A::Error::custom("List must have contents"));
                }
                Ok(ProtoSpline::Multipoint { coordinate, points })
            }
        }

        deserializer.deserialize_any(SplineVisitor)
    }
}

impl ProtoDensityFunction {
    pub fn visit_children(&self, f: &mut impl FnMut(&DensityFunctionHolder)) {
        use ProtoDensityFunction::{
            Abs, Add, Beardifier, BlendAlpha, BlendDensity, BlendOffset, Cache, Ceil, Clamp,
            Constant, Cube, DistanceToPoint, Div, EndOuterIslands, FindTopSurface, Floor, Gradient,
            HalfNegative, IntervalSelect, Lerp, Log, Max, Min, Mul, Negate, Noise, OldBlendedNoise,
            Pow, QuarterNegative, RangeChoice, Reciprocal, Round, Shift, ShiftA, ShiftB, Sign,
            Slice, Spline, Sqrt, Square, Squeeze, Sub, Truncate, Upscale,
        };
        match self {
            Constant(_)
            | BlendAlpha
            | BlendOffset
            | Beardifier
            | EndOuterIslands
            | DistanceToPoint { .. }
            | Gradient(_)
            | ShiftA { .. }
            | ShiftB { .. }
            | Shift { .. }
            | OldBlendedNoise(_) => {}
            Abs { input }
            | Square { input }
            | Cube { input }
            | Sqrt { input }
            | HalfNegative { input }
            | QuarterNegative { input }
            | Reciprocal { input }
            | Negate { input }
            | Squeeze { input }
            | Log { input }
            | Sign { input }
            | Cache { input }
            | BlendDensity { input }
            | Upscale { input, .. }
            | Slice { input, .. } => f(input),
            Clamp(x) => f(&x.input),
            Noise {
                shift_x,
                shift_y,
                shift_z,
                ..
            } => {
                f(shift_x);
                f(shift_y);
                f(shift_z);
            }
            Floor { input, multiple }
            | Round { input, multiple }
            | Ceil { input, multiple }
            | Truncate { input, multiple } => {
                f(input);
                f(multiple);
            }
            Add { left, right }
            | Sub { left, right }
            | Mul { left, right }
            | Div { left, right }
            | Min { left, right }
            | Max { left, right } => {
                f(left);
                f(right);
            }
            Pow { base, exponent } => {
                f(base);
                f(exponent);
            }
            Lerp {
                alpha,
                first,
                second,
            } => {
                f(alpha);
                f(first);
                f(second);
            }
            Spline { spline } => spline.visit_coordinates(f),
            RangeChoice {
                input,
                when_in_range,
                when_out_of_range,
                ..
            } => {
                f(input);
                f(when_in_range);
                f(when_out_of_range);
            }
            IntervalSelect(x) => {
                f(&x.input);
                for function in &x.functions {
                    f(function);
                }
            }
            FindTopSurface {
                density,
                upper_bound,
                ..
            } => {
                f(density);
                f(upper_bound);
            }
        }
    }
}

impl Df {
    pub fn reference(name: ResourceLocation<'static>) -> Self {
        Self::Reference(name.into())
    }

    pub fn remap(self, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> Self {
        let factor = (to_max - to_min) / (from_max - from_min);
        let offset = to_min - from_min * factor;
        let scaled = self * factor;
        if offset == 0.0 {
            scaled
        } else {
            scaled + offset
        }
    }

    pub fn clamped_map(self, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> Self {
        self.clamp(from_min, from_max)
            .remap(from_min, from_max, to_min, to_max)
    }

    pub fn blended(self, blending_target: impl Into<Self>) -> Self {
        Self::lerp(Self::blend_alpha(), blending_target, self).cache()
    }

    pub fn y_limited(self, y: &Self, y_range: RangeInclusive<i32>, out_of_range: f32) -> Self {
        let range = *y_range.start() as f32..(*y_range.end() + 1) as f32;
        Self::range_choice(y, range, self, out_of_range)
    }

    pub fn slide(
        self,
        bounds: NoiseSettings,
        top: (i32, i32, f32),
        bottom: (i32, i32, f32),
    ) -> Self {
        let top_y = bounds.min_y + bounds.height.get() as i32;
        let top_factor = Self::y_gradient(top_y - top.0, top_y - top.1, 1.0, 0.0);
        let bottom_factor =
            Self::y_gradient(bounds.min_y + bottom.0, bounds.min_y + bottom.1, 0.0, 1.0);
        Self::lerp(bottom_factor, bottom.2, Self::lerp(top_factor, top.2, self))
    }

    pub fn mapped_noise(
        noise: ResourceLocation<'static>,
        xz_scale: f64,
        y_scale: f64,
        min_target: f32,
        max_target: f32,
    ) -> Self {
        Self::noise(noise, xz_scale, y_scale).remap(-1.0, 1.0, min_target, max_target)
    }

    pub fn y() -> Self {
        let (bottom, top) = (MIN_SURFACE_LOWER_BOUND, MAX_SURFACE_LOWER_BOUND);
        Self::y_gradient(bottom, top, bottom as f32, top as f32)
    }

    pub fn rarity_select(
        input: impl Into<Self>,
        noise: ResourceLocation<'static>,
        thresholds: &[f32],
        rarities: &[f32],
    ) -> Self {
        let functions = rarities
            .iter()
            .map(|rarity| {
                let scale = 1.0 / f64::from(*rarity);
                Self::noise(noise, scale, scale) * *rarity
            })
            .collect();
        Self::interval_select(input, thresholds, functions).abs()
    }
}

impl From<ProtoDensityFunction> for Df {
    fn from(function: ProtoDensityFunction) -> Self {
        Df::Owned(Box::new(function))
    }
}

impl From<f64> for Df {
    fn from(value: f64) -> Self {
        Df::Value(ConstantValue::from(value))
    }
}

impl From<f32> for Df {
    fn from(value: f32) -> Self {
        Df::Value(ConstantValue {
            value: value.into(),
        })
    }
}

impl From<&Df> for Df {
    fn from(function: &Df) -> Self {
        function.clone()
    }
}

impl From<ProtoSpline> for Df {
    fn from(spline: ProtoSpline) -> Self {
        Df::from(ProtoDensityFunction::Spline { spline })
    }
}

macro_rules! operators {
    ($($op:ident $method:ident => $variant:ident,)*) => {$(
        impl<R: Into<Df>> $op<R> for Df {
            type Output = Df;

            fn $method(self, right: R) -> Df {
                Df::from(ProtoDensityFunction::$variant {
                    left: self,
                    right: right.into(),
                })
            }
        }

        impl<R: Into<Df>> $op<R> for &Df {
            type Output = Df;

            fn $method(self, right: R) -> Df {
                self.clone().$method(right)
            }
        }

        impl $op<Df> for f64 {
            type Output = Df;

            fn $method(self, right: Df) -> Df {
                Df::from(self).$method(right)
            }
        }

        impl $op<&Df> for f64 {
            type Output = Df;

            fn $method(self, right: &Df) -> Df {
                Df::from(self).$method(right)
            }
        }
    )*};
}

operators! {
    Add add => Add,
    Sub sub => Sub,
    Mul mul => Mul,
    Div div => Div,
}

macro_rules! unary {
    ($($name:ident => $variant:ident,)*) => {$(
        pub fn $name(self) -> Self {
            Self::from(ProtoDensityFunction::$variant { input: self })
        }
    )*};
}

impl DensityFunctionHolder {
    pub const ZERO: Self = Self::Value(ConstantValue {
        value: NoiseValue(0.0),
    });

    unary! {
        abs => Abs,
        square => Square,
        cube => Cube,
        half_negative => HalfNegative,
        quarter_negative => QuarterNegative,
        negate => Negate,
        reciprocal => Reciprocal,
        squeeze => Squeeze,
        cache => Cache,
        blend_density => BlendDensity,
    }

    pub fn min(self, other: impl Into<Self>) -> Self {
        Self::from(ProtoDensityFunction::Min {
            left: self,
            right: other.into(),
        })
    }

    pub fn max(self, other: impl Into<Self>) -> Self {
        Self::from(ProtoDensityFunction::Max {
            left: self,
            right: other.into(),
        })
    }

    pub fn clamp(self, min: f32, max: f32) -> Self {
        Self::from(ProtoDensityFunction::Clamp(ClampArguments {
            input: self,
            min: min.into(),
            max: max.into(),
        }))
    }

    pub fn interpolated(self, cell_size_xz: NonZeroU32, cell_size_y: NonZeroU32) -> Self {
        Self::from(ProtoDensityFunction::Upscale {
            input: self,
            x: UpscaleAxis::linear(cell_size_xz),
            y: UpscaleAxis::linear(cell_size_y),
            z: UpscaleAxis::linear(cell_size_xz),
        })
    }

    pub fn slice_y(self, y: i32) -> Self {
        Self::from(ProtoDensityFunction::Slice {
            axis: Axis::Y,
            coordinate: y,
            input: self,
        })
    }

    pub(crate) fn blend_alpha() -> Self {
        Self::from(ProtoDensityFunction::BlendAlpha)
    }

    pub fn blend_offset() -> Self {
        Self::from(ProtoDensityFunction::BlendOffset)
    }

    pub fn beardifier() -> Self {
        Self::from(ProtoDensityFunction::Beardifier)
    }

    pub fn end_outer_islands() -> Self {
        Self::from(ProtoDensityFunction::EndOuterIslands)
    }

    pub fn distance_to_point(point: [i32; 3], metric: DistanceMetric) -> Self {
        Self::from(ProtoDensityFunction::DistanceToPoint { point, metric })
    }

    pub fn shift_a(noise: ResourceLocation<'static>) -> Self {
        Self::from(ProtoDensityFunction::ShiftA {
            noise: NoiseHolder::Reference(noise.into()),
        })
    }

    pub fn shift_b(noise: ResourceLocation<'static>) -> Self {
        Self::from(ProtoDensityFunction::ShiftB {
            noise: NoiseHolder::Reference(noise.into()),
        })
    }

    pub fn noise(noise: ResourceLocation<'static>, xz_scale: f64, y_scale: f64) -> Self {
        Self::shifted_noise(noise, xz_scale, y_scale, Self::ZERO, Self::ZERO)
    }

    pub fn shifted_noise_2d(
        shift_x: &Self,
        shift_z: &Self,
        xz_scale: f64,
        noise: ResourceLocation<'static>,
    ) -> Self {
        Self::shifted_noise(noise, xz_scale, 0.0, shift_x.clone(), shift_z.clone())
    }

    fn shifted_noise(
        noise: ResourceLocation<'static>,
        xz_scale: f64,
        y_scale: f64,
        shift_x: Self,
        shift_z: Self,
    ) -> Self {
        Self::from(ProtoDensityFunction::Noise {
            noise: NoiseHolder::Reference(noise.into()),
            xz_scale: HashableF64(xz_scale),
            y_scale: HashableF64(y_scale),
            shift_x,
            shift_y: Self::ZERO,
            shift_z,
        })
    }

    pub fn old_blended_noise(
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        Self::from(ProtoDensityFunction::OldBlendedNoise(
            BlendedNoiseArguments {
                xz_scale: ScaleValue(xz_scale),
                y_scale: ScaleValue(y_scale),
                xz_factor: ScaleValue(xz_factor),
                y_factor: ScaleValue(y_factor),
                smear_scale_multiplier: SmearScaleMultiplier(smear_scale_multiplier),
            },
        ))
    }

    pub fn y_gradient(from_y: i32, to_y: i32, from_value: f32, to_value: f32) -> Self {
        Self::from(ProtoDensityFunction::Gradient(GradientArguments {
            axis: Axis::Y,
            tiling: Tiling::ClampToEdge,
            from_coordinate: from_y,
            to_coordinate: to_y,
            from_value: from_value.into(),
            to_value: to_value.into(),
        }))
    }

    pub(crate) fn lerp(
        alpha: impl Into<Self>,
        first: impl Into<Self>,
        second: impl Into<Self>,
    ) -> Self {
        Self::from(ProtoDensityFunction::Lerp {
            alpha: alpha.into(),
            first: first.into(),
            second: second.into(),
        })
    }

    pub fn range_choice(
        input: impl Into<Self>,
        range: impl RangeBounds<f32>,
        when_in_range: impl Into<Self>,
        when_out_of_range: impl Into<Self>,
    ) -> Self {
        let bound = |bound: Bound<&f32>, open: f32| match bound {
            Bound::Included(value) | Bound::Excluded(value) => *value,
            Bound::Unbounded => open,
        };
        Self::from(ProtoDensityFunction::RangeChoice {
            input: input.into(),
            min_inclusive: bound(range.start_bound(), -MAX_REASONABLE_NOISE_VALUE).into(),
            max_exclusive: bound(range.end_bound(), MAX_REASONABLE_NOISE_VALUE).into(),
            when_in_range: when_in_range.into(),
            when_out_of_range: when_out_of_range.into(),
        })
    }

    pub fn interval_select(
        input: impl Into<Self>,
        thresholds: &[f32],
        functions: Vec<Self>,
    ) -> Self {
        Self::from(ProtoDensityFunction::IntervalSelect(
            IntervalSelectArguments {
                input: input.into(),
                thresholds: thresholds.iter().copied().map(NoiseValue::from).collect(),
                functions,
            },
        ))
    }

    pub fn find_top_surface(
        density: impl Into<Self>,
        upper_bound: impl Into<Self>,
        lower_bound: i32,
        cell_height: NonZeroU32,
    ) -> Self {
        Self::from(ProtoDensityFunction::FindTopSurface {
            density: density.into(),
            upper_bound: upper_bound.into(),
            lower_bound: SurfaceLowerBound(lower_bound),
            cell_height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NoiseGeneratorSettings;
    use mcrs_minecraft_noise::proto::NoiseParam;
    use mcrs_minecraft_worldgen_fixtures::round_trips;

    const NESTED: &str = r#"{"coordinate":0.5,"points":[{"location":-1.0,"value":2.0,"derivative":0.0},{"location":1.0,"value":{"coordinate":0.25,"points":[{"location":0.0,"value":3.0,"derivative":1.0}]},"derivative":0.0}]}"#;

    #[test]
    fn the_either_round_trips_both_shapes() {
        let bare: ProtoSpline = serde_json::from_str("1.5").unwrap();
        assert_eq!(serde_json::to_string(&bare).unwrap(), "1.5");

        let nested: ProtoSpline = serde_json::from_str(NESTED).unwrap();
        assert_eq!(serde_json::to_string(&nested).unwrap(), NESTED);
    }

    #[test]
    fn an_empty_point_list_is_a_load_error() {
        serde_json::from_str::<ProtoSpline>(r#"{"coordinate":0.0,"points":[]}"#).unwrap_err();
    }

    #[test]
    fn the_read_of_a_spline_refuses_bad_keys() {
        let point = r#"[{"location":0.0,"value":1.0,"derivative":0.0}]"#;
        for (json, error) in [
            (format!(r#"{{"points":{point}}}"#), "coordinate"),
            (r#"{"coordinate":0.0}"#.to_owned(), "points"),
            (
                format!(r#"{{"coordinate":0.0,"coordinate":0.0,"points":{point}}}"#),
                "duplicate field `coordinate`",
            ),
        ] {
            let message = serde_json::from_str::<ProtoSpline>(&json)
                .unwrap_err()
                .to_string();
            assert!(message.contains(error), "{json}: {message}");
        }
    }

    #[test]
    fn an_unknown_key_of_a_spline_is_ignored() {
        let point = r#"{"location":0.0,"value":1.0,"derivative":0.0}"#;
        let known: ProtoSpline =
            serde_json::from_str(&format!(r#"{{"coordinate":0.0,"points":[{point}]}}"#)).unwrap();
        let extra: ProtoSpline = serde_json::from_str(
            r#"{"coordinate":0.0,"bogus":[null],"points":[{"location":0.0,"value":1.0,"derivative":0.0,"bogus":1}]}"#,
        )
        .unwrap();
        assert_eq!(extra, known);
    }

    #[test]
    fn signed_zero_survives_structural_equality() {
        let positive: ProtoSpline = serde_json::from_str(
            r#"{"coordinate":0.0,"points":[{"location":0.0,"value":1.0,"derivative":0.0}]}"#,
        )
        .unwrap();
        let negative: ProtoSpline = serde_json::from_str(
            r#"{"coordinate":0.0,"points":[{"location":0.0,"value":1.0,"derivative":-0.0}]}"#,
        )
        .unwrap();
        assert_ne!(positive, negative);
    }

    #[test]
    fn coordinates_are_visited_pre_order() {
        let nested: ProtoSpline = serde_json::from_str(NESTED).unwrap();
        let mut seen = Vec::new();
        nested.visit_coordinates(&mut |c| seen.push(c.as_constant()));
        assert_eq!(seen, vec![Some(0.5), Some(0.25)]);
    }

    #[test]
    fn every_noise_round_trips() {
        assert_eq!(round_trips::<NoiseParam>("noise"), 70);
    }

    #[test]
    fn every_density_function_round_trips() {
        assert_eq!(round_trips::<DensityFunctionHolder>("density_function"), 65);
    }

    #[test]
    fn every_noise_settings_round_trips() {
        assert_eq!(round_trips::<NoiseGeneratorSettings>("noise_settings"), 8);
    }

    #[test]
    fn a_bare_constant_round_trips_as_a_number() {
        let parsed: DensityFunctionHolder = serde_json::from_str("1.5").unwrap();
        assert_eq!(serde_json::to_string(&parsed).unwrap(), "1.5");
        assert_eq!(parsed.as_constant(), Some(1.5));
    }

    #[test]
    fn a_tagged_constant_round_trips() {
        let parsed: ProtoDensityFunction =
            serde_json::from_str(r#"{"type":"minecraft:constant","value":1.5}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            r#"{"type":"minecraft:constant","value":1.5}"#
        );
    }

    #[test]
    fn a_type_without_a_namespace_is_a_load_error() {
        assert!(
            serde_json::from_str::<ProtoDensityFunction>(r#"{"type":"constant","value":1.5}"#)
                .is_ok()
        );
        let error =
            serde_json::from_str::<ProtoDensityFunction>(r#"{"type":"nonsense","value":1.5}"#)
                .unwrap_err()
                .to_string();
        assert!(error.contains("minecraft:nonsense"), "{error}");
    }

    #[test]
    fn a_negative_zero_shift_is_not_the_default() {
        let plain: ProtoDensityFunction = serde_json::from_str(
            r#"{"type":"minecraft:noise","noise":"minecraft:ridge","xz_scale":1.0,"y_scale":1.0}"#,
        )
        .unwrap();
        let negative: ProtoDensityFunction = serde_json::from_str(
            r#"{"type":"minecraft:noise","noise":"minecraft:ridge","xz_scale":1.0,"y_scale":1.0,"shift_x":-0.0}"#,
        )
        .unwrap();
        assert_ne!(plain, negative);

        let ProtoDensityFunction::Noise { shift_x, .. } = &negative else {
            panic!("the parsed function is a noise")
        };
        assert!(!shift_x.is_zero_constant());
        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"type":"minecraft:noise","noise":"minecraft:ridge","xz_scale":1.0,"y_scale":1.0}"#
        );
    }
}
