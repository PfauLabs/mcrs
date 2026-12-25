const WEAK_SHARE: f32 = 0.2;
const STRENGTH_SHARE: f32 = 0.8;

#[must_use]
pub fn attack_amount(attack_damage: f64, strength: f32) -> f32 {
    (attack_damage as f32 * (WEAK_SHARE + strength * strength * STRENGTH_SHARE)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_of_attack() {
        let cases = [
            (1.0, 1.0, 1.0),
            (1.0, 0.1, 0.208),
            (7.0, 0.955, 6.50734),
            (0.0, 1.0, 0.0),
        ];
        for (attack_damage, strength, expected) in cases {
            let amount = attack_amount(attack_damage, strength);
            assert!((amount - expected).abs() < 1.0E-5, "{amount} != {expected}");
        }
    }
}
