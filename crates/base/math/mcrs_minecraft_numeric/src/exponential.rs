#[must_use]
pub fn pow_f32(base: f32, exponent: f32) -> f32 {
    pow_f64(f64::from(base), f64::from(exponent)) as f32
}

#[must_use]
pub fn pow_f64(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
        return f64::NAN;
    }
    base.powf(exponent)
}
