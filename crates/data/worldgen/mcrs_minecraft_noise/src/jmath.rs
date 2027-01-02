#[inline]
pub fn vmin(left: f32, right: f32) -> f32 {
    if right < left { right } else { left }
}

#[inline]
pub fn vmax(left: f32, right: f32) -> f32 {
    if right > left { right } else { left }
}

#[inline(always)]
pub fn mul_add(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(feature = "fast")]
    return a.mul_add(b, c);
    #[cfg(not(feature = "fast"))]
    return a * b + c;
}

#[inline(always)]
pub(crate) fn mul_add64(a: f64, b: f64, c: f64) -> f64 {
    #[cfg(feature = "fast")]
    return a.mul_add(b, c);
    #[cfg(not(feature = "fast"))]
    return a * b + c;
}

#[inline(always)]
pub fn lerp(delta: f32, from: f32, to: f32) -> f32 {
    mul_add(delta, to - from, from)
}

#[inline]
pub fn sampler_lerp(alpha: f32, first: f32, second: f32) -> f32 {
    if alpha == 0.0 {
        first
    } else if alpha == 1.0 {
        second
    } else {
        lerp(alpha, first, second)
    }
}

#[inline]
#[must_use]
pub fn sign_f32(x: f32) -> f32 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x > 0.0 {
        1.0
    } else {
        -1.0
    }
}

#[inline]
#[must_use]
pub fn ln_f32(x: f32) -> f32 {
    f64::from(x).ln() as f32
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_fixtures::fixture;
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Artefact {
        min_max_signum: Vec<[String; 5]>,
        log_pow: Vec<[String; 4]>,
    }

    fn bits(hex: &str) -> u32 {
        u32::from_str_radix(hex, 16).unwrap()
    }

    fn same(actual: f32, expected: &str) -> bool {
        let expected = f32::from_bits(bits(expected));
        actual.to_bits() == expected.to_bits() || (actual.is_nan() && expected.is_nan())
    }

    #[test]
    fn sign_and_logarithm_match_the_artefact() {
        let artefact: Artefact = serde_json::from_str(&fixture("numeric").text()).unwrap();
        assert!(
            !artefact.min_max_signum.is_empty(),
            "the section min_max_signum has rows"
        );
        assert!(!artefact.log_pow.is_empty(), "the section log_pow has rows");
        for [x, _, _, _, expected] in &artefact.min_max_signum {
            assert!(
                same(sign_f32(f32::from_bits(bits(x))), expected),
                "sign of {x}"
            );
        }
        for [x, _, expected, _] in &artefact.log_pow {
            assert!(
                same(ln_f32(f32::from_bits(bits(x))), expected),
                "logarithm of {x}"
            );
        }
    }

    #[test]
    fn min_max_follow_the_volume_path_not_math_min() {
        assert_eq!(vmin(3.0, 5.0), 3.0);
        assert_eq!(vmax(3.0, 5.0), 5.0);
        assert!(vmin(0.0, -0.0).is_sign_positive());
        assert!(vmax(-0.0, 0.0).is_sign_negative());
    }

    #[test]
    fn a_unit_alpha_lerps_to_the_endpoint_exactly() {
        let (first, second) = (-0.524_070_74_f32, 0.088_458_45_f32);
        assert_eq!(sampler_lerp(1.0, first, second), second);
        assert_eq!(sampler_lerp(0.0, first, second), first);
        assert_ne!(
            lerp(1.0, first, second),
            second,
            "the unbranched lerp misses the endpoint, which is why the samplers branch"
        );
    }
}
