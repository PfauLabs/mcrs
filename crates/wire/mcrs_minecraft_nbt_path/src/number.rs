use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Whole(i64),
    Fraction(f64),
}

impl Number {
    #[must_use]
    pub fn of(tag: &NbtTag) -> Option<Number> {
        match tag {
            NbtTag::Byte(value) => Some(Number::Whole(i64::from(*value))),
            NbtTag::Short(value) => Some(Number::Whole(i64::from(*value))),
            NbtTag::Int(value) => Some(Number::Whole(i64::from(*value))),
            NbtTag::Long(value) => Some(Number::Whole(*value)),
            NbtTag::Float(value) => Some(Number::Fraction(f64::from(*value))),
            NbtTag::Double(value) => Some(Number::Fraction(*value)),
            _ => None,
        }
    }

    #[must_use]
    pub fn to_f64(self) -> f64 {
        match self {
            Number::Whole(value) => value as f64,
            Number::Fraction(value) => value,
        }
    }

    #[must_use]
    pub fn to_f32(self) -> f32 {
        match self {
            Number::Whole(value) => value as f32,
            Number::Fraction(value) => value as f32,
        }
    }

    #[must_use]
    pub fn to_i64(self) -> i64 {
        match self {
            Number::Whole(value) => value,
            Number::Fraction(value) => value.floor() as i64,
        }
    }

    #[must_use]
    pub fn to_i32(self) -> i32 {
        match self {
            Number::Whole(value) => value as i32,
            Number::Fraction(value) => value.floor() as i32,
        }
    }

    #[must_use]
    pub fn to_i16(self) -> i16 {
        match self {
            Number::Whole(value) => value as i16,
            Number::Fraction(value) => value.floor() as i16,
        }
    }

    #[must_use]
    pub fn to_i8(self) -> i8 {
        match self {
            Number::Whole(value) => value as i8,
            Number::Fraction(value) => value.floor() as i8,
        }
    }

    #[must_use]
    pub fn to_bool(self) -> bool {
        self.to_i8() != 0
    }
}
