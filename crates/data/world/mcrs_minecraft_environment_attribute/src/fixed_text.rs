const FRACTION_DIGITS: usize = 4;

#[must_use]
pub(crate) fn fixed_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let shortest = format!("{:e}", value.abs());
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let Ok(exponent) = exponent.parse::<i64>() else {
        return shortest;
    };
    let digits: Vec<u8> = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|digit| digit - b'0')
        .collect();
    let integer_len = usize::try_from(exponent.saturating_add(1).max(1)).unwrap_or(1);
    let total = integer_len + FRACTION_DIGITS;
    let shift = exponent + 1 - i64::try_from(integer_len).unwrap_or(1);
    let digit_at = |position: usize| -> u8 {
        i64::try_from(position)
            .ok()
            .and_then(|position| usize::try_from(position + shift).ok())
            .and_then(|index| digits.get(index))
            .copied()
            .unwrap_or(0)
    };
    let mut shown: Vec<u8> = (0..total).map(digit_at).collect();
    if digit_at(total) >= 5 {
        let mut carry = true;
        for digit in shown.iter_mut().rev() {
            if !carry {
                break;
            }
            *digit += 1;
            carry = *digit == 10;
            if carry {
                *digit = 0;
            }
        }
        if carry {
            shown = std::iter::once(1).chain(shown).collect();
        }
    }
    let point = shown.len().saturating_sub(FRACTION_DIGITS);
    let mut text = String::with_capacity(shown.len() + 2);
    if value.is_sign_negative() {
        text.push('-');
    }
    for (position, digit) in shown.iter().enumerate() {
        if position == point {
            text.push('.');
        }
        text.push(char::from(b'0' + digit));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::fixed_text;

    #[test]
    fn rounds_the_shortest_digits_half_away_from_zero() {
        let cases = [
            (f64::from(0.5_f32), "0.5000"),
            (f64::from(192.33_f32), "192.3300"),
            (f64::from(1024.0_f32), "1024.0000"),
            (f64::from(-8.0_f32), "-8.0000"),
            (f64::from(0.00004_f32), "0.0000"),
            (f64::from(0.00005_f32), "0.0000"),
            (0.00005, "0.0001"),
            (-0.00005, "-0.0001"),
            (-0.0, "-0.0000"),
            (0.99995, "1.0000"),
            (99999.99996, "100000.0000"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (value, expected) in cases {
            assert_eq!(fixed_text(value), expected, "{value:e}");
        }
    }
}
