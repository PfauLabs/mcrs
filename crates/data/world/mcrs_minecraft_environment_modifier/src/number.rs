#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    #[must_use]
    pub fn float(self) -> f32 {
        match self {
            Number::Integer(value) => value as f32,
            Number::Float(value) => value as f32,
        }
    }

    #[must_use]
    pub fn integer(self) -> i32 {
        match self {
            Number::Integer(value) => value as i32,
            Number::Float(value) => value as i32,
        }
    }

    #[must_use]
    pub fn boolean(self) -> bool {
        match self {
            Number::Integer(value) => value != 0,
            Number::Float(value) => value != 0.0,
        }
    }
}
