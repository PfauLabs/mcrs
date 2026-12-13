pub fn unhex(hex: &str) -> Vec<u8> {
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    assert!(rest.is_empty(), "a hex fixture holds whole bytes");
    pairs
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair).expect("a hex fixture is ASCII");
            u8::from_str_radix(digits, 16).expect("a hex fixture holds hex digits")
        })
        .collect()
}
