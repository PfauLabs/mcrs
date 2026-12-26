pub fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub fn default_true() -> bool {
    true
}

pub fn is_true(value: &bool) -> bool {
    *value
}

#[must_use]
pub fn one() -> f32 {
    1.0
}

#[must_use]
pub fn is_one(value: &f32) -> bool {
    value.to_bits() == 1.0_f32.to_bits()
}
