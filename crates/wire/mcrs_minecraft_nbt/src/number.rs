use crate::payload::Short;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

fn floor(value: f64) -> f64 {
    let truncated = value as i64 as f64;
    if truncated > value {
        truncated - 1.0
    } else {
        truncated
    }
}

macro_rules! floor_to {
    ($($name:ident: $target:ty),*) => {$(
        #[must_use]
        pub fn $name(self) -> $target {
            match self {
                Self::Byte(value) => value as $target,
                Self::Short(value) => value as $target,
                Self::Int(value) => value as $target,
                Self::Long(value) => value as $target,
                Self::Float(value) => floor(f64::from(value)) as $target,
                Self::Double(value) => floor(value) as $target,
            }
        }
    )*};
}

macro_rules! to_integer {
    ($($name:ident: $target:ty),*) => {$(
        #[must_use]
        pub fn $name(self) -> $target {
            match self {
                Self::Byte(value) => value as $target,
                Self::Short(value) => value as $target,
                Self::Int(value) => value as $target,
                Self::Long(value) => value as $target,
                Self::Float(value) => value as $target,
                Self::Double(value) => value as $target,
            }
        }
    )*};
}

macro_rules! to_float {
    ($($name:ident: $target:ty),*) => {$(
        #[must_use]
        pub fn $name(self) -> $target {
            let value = match self {
                Self::Byte(value) => value as $target,
                Self::Short(value) => value as $target,
                Self::Int(value) => value as $target,
                Self::Long(value) => value as $target,
                Self::Float(value) => value as $target,
                Self::Double(value) => value as $target,
            };
            if value == 0.0 { 0.0 } else { value }
        }
    )*};
}

impl Number {
    #[inline(always)]
    pub(crate) fn word(self) -> Short<'static> {
        match self {
            Self::Byte(v) => Short::Number(v as u64, 1),
            Self::Short(v) => Short::Number(v as u64, 2),
            Self::Int(v) => Short::Number(v as u64, 4),
            Self::Long(v) => Short::Number(v as u64, 8),
            Self::Float(v) => Short::Number(v.to_bits().into(), 4),
            Self::Double(v) => Short::Number(v.to_bits(), 8),
        }
    }

    pub(crate) fn identity(self) -> u64 {
        match self {
            Self::Byte(value) => value as u64,
            Self::Short(value) => value as u64,
            Self::Int(value) => value as u64,
            Self::Long(value) => value as u64,
            Self::Float(value) => float_identity(value).into(),
            Self::Double(value) => double_identity(value),
        }
    }

    to_integer!(to_i32: i32, to_i64: i64);

    to_float!(to_f32: f32, to_f64: f64);

    floor_to!(floor_to_i8: i8, floor_to_i16: i16, floor_to_i32: i32, floor_to_i64: i64);

    #[must_use]
    pub fn to_bool(self) -> bool {
        match self {
            Self::Byte(value) => value != 0,
            Self::Short(value) => value != 0,
            Self::Int(value) => value != 0,
            Self::Long(value) => value != 0,
            Self::Float(value) => value != 0.0,
            Self::Double(value) => value != 0.0,
        }
    }

    #[must_use]
    pub fn floor_to_bool(self) -> bool {
        self.floor_to_i8() != 0
    }
}

#[must_use]
pub fn float_identity(value: f32) -> u32 {
    if value.is_nan() {
        f32::NAN.to_bits()
    } else {
        value.to_bits()
    }
}

#[must_use]
pub fn double_identity(value: f64) -> u64 {
    if value.is_nan() {
        f64::NAN.to_bits()
    } else {
        value.to_bits()
    }
}

#[inline]
pub(crate) fn positive_zero_f32(value: f32) -> f32 {
    if value == 0.0 { 0.0 } else { value }
}

#[inline]
pub(crate) fn positive_zero_f64(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}
