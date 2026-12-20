use mcrs_minecraft_environment_modifier::{
    Bounds, Operation, argb_alpha_blend, argb_blend_to_gray, argb_multiply, float_alpha_blend,
    rgb_alpha_blend, rgb_blend_to_gray,
};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_numeric::lerp;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::attribute_value::{
    AttributeValue, Interpolation, PlainValue, channels, lerp_i32, read_float,
};
use crate::color::Form;
use crate::kind::AttributeType;
use crate::mob_spawns::MobSpawnSettings;
use crate::read_error::AttributeReadError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentKind {
    Value(AttributeType),
    FloatBlend,
    Gray,
}

impl ArgumentKind {
    #[must_use]
    pub fn of(modifier: Operation, kind: AttributeType) -> Option<ArgumentKind> {
        use AttributeType as T;
        use Operation::{
            Add, AlphaBlend, And, Append, BlendToGray, Maximum, Minimum, Multiply, Nand, Nor, Or,
            Overlay, Override, Subtract, Xnor, Xor,
        };
        Some(match (kind, modifier) {
            (_, Override) => ArgumentKind::Value(kind),
            (T::Float | T::AngleDegrees, Add | Subtract | Multiply | Minimum | Maximum) => {
                ArgumentKind::Value(T::Float)
            }
            (T::Float | T::AngleDegrees, AlphaBlend) => ArgumentKind::FloatBlend,
            (T::Integer, Add | Subtract | Multiply | Minimum | Maximum) => {
                ArgumentKind::Value(T::Integer)
            }
            (T::Boolean, And | Nand | Or | Nor | Xor | Xnor) => ArgumentKind::Value(T::Boolean),
            (T::RgbColor, Add | Subtract | Multiply) | (T::ArgbColor, Add | Subtract) => {
                ArgumentKind::Value(T::RgbColor)
            }
            (T::RgbColor, AlphaBlend) | (T::ArgbColor, Multiply | AlphaBlend) => {
                ArgumentKind::Value(T::ArgbColor)
            }
            (T::RgbColor | T::ArgbColor, BlendToGray) => ArgumentKind::Gray,
            (T::AmbientParticles, Append) => ArgumentKind::Value(kind),
            (T::MobSpawnSettings, Overlay) => ArgumentKind::Value(kind),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Argument {
    Value(AttributeValue),
    FloatBlend { value: f32, alpha: f32 },
    Gray { brightness: f32, factor: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlainArgument {
    Value(PlainValue),
    FloatBlend { value: f32, alpha: f32 },
    Gray { brightness: f32, factor: f32 },
}

impl From<PlainArgument> for Argument {
    fn from(argument: PlainArgument) -> Self {
        match argument {
            PlainArgument::Value(value) => Argument::Value(AttributeValue::Plain(value)),
            PlainArgument::FloatBlend { value, alpha } => Argument::FloatBlend { value, alpha },
            PlainArgument::Gray { brightness, factor } => Argument::Gray { brightness, factor },
        }
    }
}

fn unit(name: &'static str, tag: Option<&NbtTag>) -> Result<f32, AttributeReadError> {
    let value = read_float(tag.ok_or(AttributeReadError::Missing(name))?)?;
    if Bounds::UNIT.contains(value) {
        Ok(value)
    } else {
        Err(AttributeReadError::NotUnit { name, value })
    }
}

impl PlainArgument {
    #[must_use]
    pub fn apply(self, modifier: Operation, subject: PlainValue) -> Option<PlainValue> {
        use Operation::{AlphaBlend, BlendToGray, Multiply, Override};
        use PlainValue as V;
        Some(match (modifier, subject, self) {
            (Override, _, PlainArgument::Value(value)) => value,
            (_, V::Float(s), PlainArgument::Value(V::Float(a))) => V::Float(modifier.float(s, a)?),
            (AlphaBlend, V::Float(s), PlainArgument::FloatBlend { value, alpha }) => {
                V::Float(float_alpha_blend(s, value, alpha))
            }
            (_, V::Integer(s), PlainArgument::Value(V::Integer(a))) => {
                V::Integer(modifier.integer(s, a)?)
            }
            (_, V::Boolean(s), PlainArgument::Value(V::Boolean(a))) => {
                V::Boolean(modifier.boolean(s, a)?)
            }
            (_, V::Rgb(s), PlainArgument::Value(V::Rgb(a))) => V::Rgb(modifier.rgb(s, a)?),
            (_, V::Argb(s), PlainArgument::Value(V::Rgb(a))) => {
                V::Argb(modifier.argb_with_rgb(s, a)?)
            }
            (AlphaBlend, V::Rgb(s), PlainArgument::Value(V::Argb(a))) => {
                V::Rgb(rgb_alpha_blend(s, a))
            }
            (Multiply, V::Argb(s), PlainArgument::Value(V::Argb(a))) => {
                V::Argb(argb_multiply(s, a))
            }
            (AlphaBlend, V::Argb(s), PlainArgument::Value(V::Argb(a))) => {
                V::Argb(argb_alpha_blend(s, a))
            }
            (BlendToGray, V::Rgb(s), PlainArgument::Gray { brightness, factor }) => {
                V::Rgb(rgb_blend_to_gray(s, brightness, factor))
            }
            (BlendToGray, V::Argb(s), PlainArgument::Gray { brightness, factor }) => {
                V::Argb(argb_blend_to_gray(s, brightness, factor))
            }
            _ => return None,
        })
    }

    #[must_use]
    pub fn interpolate(
        modifier: Operation,
        kind: AttributeType,
        t: f32,
        from: PlainArgument,
        to: PlainArgument,
    ) -> PlainArgument {
        match (from, to) {
            (
                PlainArgument::FloatBlend { value, alpha },
                PlainArgument::FloatBlend {
                    value: to_value,
                    alpha: to_alpha,
                },
            ) => PlainArgument::FloatBlend {
                value: lerp(t, value, to_value),
                alpha: lerp(t, alpha, to_alpha),
            },
            (
                PlainArgument::Gray { brightness, factor },
                PlainArgument::Gray {
                    brightness: to_brightness,
                    factor: to_factor,
                },
            ) => PlainArgument::Gray {
                brightness: lerp(t, brightness, to_brightness),
                factor: lerp(t, factor, to_factor),
            },
            (PlainArgument::Value(a), PlainArgument::Value(b)) => {
                PlainArgument::Value(interpolate_value(modifier, kind, t, a, b))
            }
            _ if t >= 1.0 => to,
            _ => from,
        }
    }
}

impl Argument {
    #[must_use]
    pub fn plain(&self) -> Option<PlainArgument> {
        Some(match self {
            Argument::Value(value) => PlainArgument::Value(value.plain()?),
            Argument::FloatBlend { value, alpha } => PlainArgument::FloatBlend {
                value: *value,
                alpha: *alpha,
            },
            Argument::Gray { brightness, factor } => PlainArgument::Gray {
                brightness: *brightness,
                factor: *factor,
            },
        })
    }

    #[must_use]
    pub fn apply(&self, modifier: Operation, subject: &AttributeValue) -> Option<AttributeValue> {
        use AttributeValue as V;
        use Operation::{Append, Overlay, Override};
        Some(match (modifier, subject, self) {
            (Override, _, Argument::Value(value)) => value.clone(),
            (_, V::Plain(s), argument) => V::Plain(argument.plain()?.apply(modifier, *s)?),
            (Append, V::AmbientParticles(s), Argument::Value(V::AmbientParticles(a))) => {
                V::AmbientParticles(s.iter().chain(a).cloned().collect())
            }
            (Overlay, V::MobSpawnSettings(s), Argument::Value(V::MobSpawnSettings(a))) => {
                V::MobSpawnSettings(overlay(s, a))
            }
            _ => return None,
        })
    }

    #[must_use]
    pub fn interpolate(
        modifier: Operation,
        kind: AttributeType,
        t: f32,
        from: &Argument,
        to: &Argument,
    ) -> Argument {
        if let (Some(from), Some(to)) = (from.plain(), to.plain()) {
            return PlainArgument::interpolate(modifier, kind, t, from, to).into();
        }
        match (from, to) {
            (Argument::Value(a), Argument::Value(b))
                if matches!(modifier, Operation::Override | Operation::Append) =>
            {
                Argument::Value(AttributeValue::interpolate(
                    kind,
                    Interpolation::Keyframe,
                    t,
                    a,
                    b,
                ))
            }
            _ if t >= 1.0 => to.clone(),
            _ => from.clone(),
        }
    }

    pub fn read(kind: ArgumentKind, tag: &NbtTag) -> Result<Argument, AttributeReadError> {
        Self::read_in(kind, tag, Form::File)
    }

    pub(crate) fn read_in(
        kind: ArgumentKind,
        tag: &NbtTag,
        form: Form,
    ) -> Result<Argument, AttributeReadError> {
        match (kind, tag) {
            (ArgumentKind::Value(kind), tag) => {
                AttributeValue::read_in(kind, tag, form).map(Argument::Value)
            }
            (ArgumentKind::FloatBlend, NbtTag::Compound(fields)) => {
                let value = read_float(
                    fields
                        .get("value")
                        .ok_or(AttributeReadError::Missing("value"))?,
                )?;
                let alpha = match fields.get("alpha") {
                    Some(alpha) => unit("alpha", Some(alpha))?,
                    None => 1.0,
                };
                Ok(Argument::FloatBlend { value, alpha })
            }
            (ArgumentKind::FloatBlend, tag) => Ok(Argument::FloatBlend {
                value: read_float(tag)?,
                alpha: 1.0,
            }),
            (ArgumentKind::Gray, NbtTag::Compound(fields)) => Ok(Argument::Gray {
                brightness: unit("brightness", fields.get("brightness"))?,
                factor: unit("factor", fields.get("factor"))?,
            }),
            (ArgumentKind::Gray, _) => {
                Err(AttributeReadError::Expected("`brightness` and `factor`"))
            }
        }
    }
}

impl Serialize for Argument {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Argument::Value(value) => value.serialize(serializer),
            Argument::FloatBlend { value, alpha } if *alpha == 1.0 => {
                serializer.serialize_f32(*value)
            }
            Argument::FloatBlend { value, alpha } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("value", value)?;
                map.serialize_entry("alpha", alpha)?;
                map.end()
            }
            Argument::Gray { brightness, factor } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("brightness", brightness)?;
                map.serialize_entry("factor", factor)?;
                map.end()
            }
        }
    }
}

fn interpolate_value(
    modifier: Operation,
    kind: AttributeType,
    t: f32,
    a: PlainValue,
    b: PlainValue,
) -> PlainValue {
    use PlainValue as V;
    match (modifier, a, b) {
        (Operation::Override | Operation::Append, _, _) => {
            PlainValue::interpolate(kind, Interpolation::Keyframe, t, a, b)
        }
        (_, V::Float(a), V::Float(b)) => V::Float(lerp(t, a, b)),
        (_, V::Integer(a), V::Integer(b)) => V::Integer(lerp_i32(t, a, b)),
        (_, V::Rgb(a), V::Rgb(b)) => V::Rgb(channels(t, a, b)),
        (_, V::Argb(a), V::Argb(b)) => V::Argb(channels(t, a, b)),
        _ if t >= 1.0 => b,
        _ => a,
    }
}

fn overlay(subject: &MobSpawnSettings, argument: &MobSpawnSettings) -> MobSpawnSettings {
    let mut out = subject.clone();
    for (category, spawns) in &argument.spawns_by_category {
        out.spawns_by_category.insert(*category, spawns.clone());
    }
    for (entity, cost) in &argument.spawn_costs {
        out.spawn_costs.insert(entity.clone(), cost.clone());
    }
    out
}
