#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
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
                Self::Float(value) => f64::from(value).floor() as $target,
                Self::Double(value) => value.floor() as $target,
            }
        }
    )*};
}

macro_rules! to_float {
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

impl Number {
    to_float!(to_f32: f32, to_f64: f64);

    floor_to!(floor_to_i8: i8, floor_to_i16: i16, floor_to_i32: i32, floor_to_i64: i64);

    #[must_use]
    pub fn floor_to_bool(self) -> bool {
        self.floor_to_i8() != 0
    }
}
