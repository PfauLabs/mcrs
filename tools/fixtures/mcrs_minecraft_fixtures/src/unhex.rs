use mcrs_minecraft_wire::Hex;

pub fn unhex(hex: &str) -> Vec<u8> {
    let digits: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let (pairs, rest) = digits.as_chunks::<2>();
    assert!(rest.is_empty(), "a hex fixture holds whole bytes");
    pairs
        .iter()
        .map(|&[high, low]| {
            let high = Hex::digit(high).expect("a hex fixture holds hex digits");
            let low = Hex::digit(low).expect("a hex fixture holds hex digits");
            high << 4 | low
        })
        .collect()
}
