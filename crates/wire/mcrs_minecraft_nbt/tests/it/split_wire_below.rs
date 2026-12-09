use mcrs_minecraft_nbt::{COMPOUND_ID, END_ID, LIST_ID, split_wire_below};

fn compounds(levels: usize) -> Vec<u8> {
    let mut bytes = vec![COMPOUND_ID];
    for _ in 1..levels {
        bytes.extend_from_slice(&[COMPOUND_ID, 0, 1, b'a']);
    }
    bytes.resize(bytes.len() + levels, END_ID);
    bytes
}

#[test]
fn a_network_nbt_below_a_level_stops_at_the_level_512() {
    let empty_list = vec![LIST_ID, END_ID, 0, 0, 0, 0];
    let cases = [
        (0, compounds(512), true),
        (0, compounds(513), false),
        (510, compounds(2), true),
        (511, compounds(1), true),
        (511, compounds(2), false),
        (511, empty_list.clone(), true),
        (512, empty_list, false),
    ];
    for (level, bytes, passes) in cases {
        let input = [bytes.as_slice(), &[0xAB]].concat();
        let mut rest = input.as_slice();
        let split = split_wire_below(&mut rest, level);
        assert_eq!(
            split.is_ok(),
            passes,
            "level {level}, {} bytes",
            bytes.len()
        );
        if passes {
            assert_eq!(split.ok(), Some(bytes.as_slice()));
            assert_eq!(rest, [0xAB]);
        }
    }
}
