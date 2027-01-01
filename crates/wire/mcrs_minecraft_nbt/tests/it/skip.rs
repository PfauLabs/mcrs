use mcrs_minecraft_fixtures::unhex;

use crate::support::{forward, forward_below, forward_payload, skip_file};

#[test]
fn a_skip_checks_the_shape_and_not_the_strings() {
    let cases = [
        ("0a000008000161 0001ff00", true),
        ("0a0000010001ff0100", true),
        ("0a0000090001610d0000000000", true),
        ("0a00000900016103ffffffff00", false),
        ("0a000009000161000000000300", false),
        ("0a000007000161ffffffff00", false),
        ("0a0000070001610000001000", false),
        ("0a00000d00016100", false),
        ("0a00000100016101", false),
    ];
    for (input, accepted) in cases {
        let bytes = unhex(&input.replace(' ', ""));
        assert_eq!(skip_file(&bytes), accepted.then_some(0), "{input}");
    }
}

#[test]
fn a_forward_keeps_each_byte_of_the_tag_and_stops_after_it() {
    let inputs = [
        "080003eda080",
        "080002c1a1",
        "080001ff",
        "0a0300016100000001030001610000000200",
        "090300000000",
        "090d00000000",
        "0580000000",
        "068000000000000000",
    ];
    for input in inputs {
        let tag = unhex(input);
        let bytes = [tag.as_slice(), &[0xab]].concat();
        assert_eq!(forward(&bytes), Some((tag.as_slice(), 1)), "{input}");
    }
}

fn compounds(levels: usize) -> Vec<u8> {
    let mut bytes = vec![0x0a];
    for _ in 1..levels {
        bytes.extend([0x0a, 0, 1, b'a']);
    }
    bytes.resize(bytes.len() + levels, 0);
    bytes
}

#[test]
fn a_forward_below_a_level_stops_at_the_level_512() {
    let empty_list = unhex("090000000000");
    let cases = [
        (0, compounds(512), true),
        (0, compounds(513), false),
        (510, compounds(2), true),
        (511, compounds(1), true),
        (511, compounds(2), false),
        (511, empty_list.clone(), true),
        (512, empty_list, false),
    ];
    for (level, tag, passes) in cases {
        let bytes = [tag.as_slice(), &[0xab]].concat();
        let expected = passes.then_some((tag.as_slice(), 1));
        assert_eq!(
            forward_below(&bytes, level),
            expected,
            "level {level}, {} bytes",
            tag.len()
        );
    }
}

#[test]
fn a_forward_of_a_payload_stops_after_the_payload() {
    assert_eq!(forward_payload(&[0x00, 0xab], 0x0a), Some((&[0x00][..], 1)));
}
