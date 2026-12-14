#[expect(clippy::disallowed_methods, reason = "the radix is the constant 16")]
pub fn unhex(hex: &str) -> Vec<u8> {
    let digits: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let (pairs, rest) = digits.as_chunks::<2>();
    assert!(rest.is_empty(), "a hex fixture holds whole bytes");
    pairs
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair).expect("a hex fixture is ASCII");
            u8::from_str_radix(digits, 16).expect("a hex fixture holds hex digits")
        })
        .collect()
}
