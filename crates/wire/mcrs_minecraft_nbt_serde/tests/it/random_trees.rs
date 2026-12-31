use mcrs_minecraft_nbt::WriteError;
use mcrs_minecraft_nbt::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{SerializeError, write_network};
use mcrs_minecraft_wire::Decode;

struct Random(u64);

impl Random {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (mixed ^ (mixed >> 27)) % bound
    }
}

fn leaf(random: &mut Random) -> NbtTag {
    match random.below(6) {
        0 => NbtTag::Byte(1),
        1 => NbtTag::Int(random.below(100) as i32),
        2 => NbtTag::from("a\0\u{1F600}".repeat(random.below(3) as usize)),
        3 => NbtTag::IntArray((0..random.below(70) as i32).collect()),
        4 => NbtTag::from(vec![-1_i64; random.below(3) as usize]),
        _ => NbtTag::ByteArray(vec![7; random.below(4) as usize].into_boxed_slice()),
    }
}

fn key(random: &mut Random, count: u64) -> String {
    match random.below(count) {
        0 => String::new(),
        index => format!("key {}", "a\0".repeat(index as usize)),
    }
}

fn tree(random: &mut Random, depth: u32) -> NbtTag {
    let size = random.below(5);
    match random.below(if depth == 0 { 1 } else { 4 }) {
        1 => NbtTag::List((0..size).map(|_| tree(random, depth - 1)).collect()),
        2 => NbtTag::Compound(NbtCompound::from_iter(
            (0..size).map(|_| (key(random, 12), tree(random, depth - 1))),
        )),
        3 => NbtTag::List((0..size).map(|_| leaf(random)).collect()),
        _ => leaf(random),
    }
}

#[test]
fn the_streaming_writer_and_the_tree_writer_give_the_same_bytes() {
    for seed in 0..4000 {
        let mut random = Random(seed);
        let tag = tree(&mut random, 5);
        let mut expected = Vec::new();
        tag.write(&mut expected).unwrap();
        let mut streamed = vec![0xAA];
        write_network(&tag, &mut streamed).unwrap();
        assert_eq!(streamed.split_off(1), expected, "seed {seed}: {tag:?}");
    }
}

#[test]
fn a_repeated_key_in_the_bytes_keeps_its_first_place_and_its_last_value() {
    for seed in 0..400 {
        let mut random = Random(seed);
        let mut bytes = vec![10];
        let mut united: Vec<(String, NbtTag)> = Vec::new();
        for _ in 0..random.below(40) {
            let (key, value) = (key(&mut random, 30), tree(&mut random, 2));
            let mut entry = Vec::new();
            NbtCompound::from_iter([(key.clone(), value.clone())])
                .write_network(&mut entry)
                .unwrap();
            bytes.extend_from_slice(&entry[1..entry.len() - 1]);
            match united.iter_mut().find(|(held, _)| *held == key) {
                Some((_, held)) => *held = value,
                None => united.push((key, value)),
            }
        }
        bytes.push(0);
        let tag = NbtTag::decode(&mut bytes.as_slice()).unwrap();
        let mut expected = Vec::new();
        NbtCompound::from_iter(united)
            .write_network(&mut expected)
            .unwrap();
        let (mut written, mut streamed) = (Vec::new(), Vec::new());
        tag.write(&mut written).unwrap();
        write_network(&tag, &mut streamed).unwrap();
        assert_eq!(written, expected, "seed {seed}: {tag:?}");
        assert_eq!(streamed, expected, "seed {seed}: {tag:?}");
    }
}

fn nested_lists(lists: u32, mixed: bool) -> NbtTag {
    let last = if mixed {
        NbtTag::from("a".to_owned())
    } else {
        NbtTag::Int(2)
    };
    (1..lists).fold(NbtTag::from(vec![NbtTag::Int(1), last]), |inner, _| {
        NbtTag::from(vec![inner])
    })
}

#[test]
fn a_late_wrapper_counts_as_a_level() {
    for (lists, mixed, expected) in [
        (512, false, Ok(())),
        (511, true, Ok(())),
        (512, true, Err(SerializeError::Write(WriteError::TooDeep))),
    ] {
        let mut bytes = Vec::new();
        let written = write_network(&nested_lists(lists, mixed), &mut bytes);
        assert_eq!(written, expected, "{lists} lists, mixed: {mixed}");
    }
}
