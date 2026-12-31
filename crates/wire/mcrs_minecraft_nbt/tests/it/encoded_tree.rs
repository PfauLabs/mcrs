use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

use mcrs_minecraft_nbt::{Budget, Compound, Index, ReadError, StrRef, Tag, TagRef};

fn read(bytes: &[u8]) -> Result<Tag, ReadError> {
    Tag::read(
        &mut &*[&[10], bytes].concat(),
        &mut Budget::unlimited(),
        &mut Index::default(),
    )
}

fn written(tag: &Tag) -> Vec<u8> {
    let mut out = Vec::new();
    tag.write(&mut out).unwrap();
    out.split_off(1)
}

fn hash(tag: &Tag) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(tag)
}

fn compound(tag: &mut Tag) -> &mut Compound {
    tag.as_compound_mut().unwrap()
}

fn own_each_node(tag: &mut Tag) {
    match tag {
        Tag::Compound(compound) => compound.iter_mut().for_each(|(_, tag)| own_each_node(tag)),
        Tag::List(list) => list.items_mut().iter_mut().for_each(own_each_node),
        _ => {}
    }
}

#[test]
fn a_read_tree_writes_the_values_that_it_holds() {
    let cases: &[(&str, &[u8], Result<&[u8], ReadError>)] = &[
        (
            "a repeated key",
            b"\x01\0\x01a\x01\x01\0\x01b\x02\x01\0\x01a\x03\0",
            Ok(b"\x01\0\x01a\x03\x01\0\x01b\x02\0"),
        ),
        (
            "a repeated key after a compound with many keys",
            b"\x01\0\x01a\x01\x0a\0\x01b\x01\0\x01a\0\x01\0\x01b\0\x01\0\x01c\0\x01\0\x01d\0\x01\0\x01e\0\x01\0\x01f\0\x01\0\x01g\0\x01\0\x01h\0\x01\0\x01i\0\0\x01\0\x01a\x03\0",
            Ok(b"\x01\0\x01a\x03\x0a\0\x01b\x01\0\x01a\0\x01\0\x01b\0\x01\0\x01c\0\x01\0\x01d\0\x01\0\x01e\0\x01\0\x01f\0\x01\0\x01g\0\x01\0\x01h\0\x01\0\x01i\0\0\0"),
        ),
        (
            "a negative zero",
            b"\x05\0\x01a\x80\0\0\0\0",
            Ok(b"\x05\0\x01a\0\0\0\0\0"),
        ),
        (
            "a surrogate pair and a zero character",
            b"\x08\0\x01a\0\x08\xED\xA0\xBD\xED\xB8\x80\xC0\x80\0",
            Ok(b"\x08\0\x01a\0\x08\xED\xA0\xBD\xED\xB8\x80\xC0\x80\0"),
        ),
        (
            "a malformed text",
            b"\x08\0\x01a\0\x01\xFF\0",
            Err(ReadError::Text),
        ),
        (
            "a list of wrappers of one kind",
            b"\x09\0\x01l\x0a\0\0\0\x02\x03\0\0\0\0\0\x01\0\x03\0\0\0\0\0\x02\0\0",
            Ok(b"\x09\0\x01l\x03\0\0\0\x02\0\0\0\x01\0\0\0\x02\0"),
        ),
        (
            "a list of wrappers of two kinds",
            b"\x09\0\x01l\x0a\0\0\0\x02\x01\0\0\x07\0\x08\0\0\0\x01x\0\0",
            Ok(b"\x09\0\x01l\x0a\0\0\0\x02\x01\0\0\x07\0\x08\0\0\0\x01x\0\0"),
        ),
        (
            "a wrapper of a wrapper",
            b"\x09\0\x01l\x0a\0\0\0\x01\x0a\0\0\x03\0\0\0\0\0\x01\0\0\0",
            Ok(b"\x09\0\x01l\x0a\0\0\0\x01\x0a\0\0\x03\0\0\0\0\0\x01\0\0\0"),
        ),
        (
            "a wrapper of an empty compound",
            b"\x09\0\x01l\x0a\0\0\0\x01\x0a\0\0\0\0\0",
            Ok(b"\x09\0\x01l\x0a\0\0\0\x01\0\0"),
        ),
        (
            "a wrapper with a second key",
            b"\x09\0\x01l\x0a\0\0\0\x01\x01\0\0\x01\x01\0\x01a\x01\0\0",
            Ok(b"\x09\0\x01l\x0a\0\0\0\x01\x01\0\0\x01\x01\0\x01a\x01\0\0"),
        ),
        (
            "an empty list of numbers",
            b"\x09\0\x01l\x03\0\0\0\0\0",
            Ok(b"\x09\0\x01l\0\0\0\0\0\0"),
        ),
    ];
    for (name, bytes, expected) in cases {
        let tag = read(bytes);
        assert_eq!(
            tag.as_ref().map(written).map_err(Clone::clone),
            expected.map(<[u8]>::to_vec),
            "{name}"
        );
        if let Ok(tag) = tag {
            let mut owned = tag.clone();
            own_each_node(&mut owned);
            assert_eq!(written(&owned), written(&tag), "{name}");
            assert_eq!((&owned, hash(&owned)), (&tag, hash(&tag)), "{name}");
            assert_eq!(read(&written(&tag)), Ok(tag), "{name}");
        }
    }
}

#[test]
fn the_order_of_the_keys_changes_neither_equality_nor_the_hash() {
    let [forward, back, other] = [
        &b"\x01\0\x01a\x01\x01\0\x01b\x02\0"[..],
        b"\x01\0\x01b\x02\x01\0\x01a\x01\0",
        b"\x01\0\x01b\x01\x01\0\x01a\x02\0",
    ]
    .map(|bytes| read(bytes).unwrap());
    assert_eq!((&forward, hash(&forward)), (&back, hash(&back)));
    assert_ne!(forward, other);

    let many = |keys: &mut dyn Iterator<Item = i32>| {
        Tag::from(Compound::from_iter(
            keys.map(|key| (key.to_string(), key.into())),
        ))
    };
    let (forward, back) = (many(&mut (0..4096)), many(&mut (0..4096).rev()));
    let read_back = read(&written(&back)).unwrap();
    assert_eq!((&forward, hash(&forward)), (&back, hash(&back)));
    assert_eq!((&forward, hash(&forward)), (&read_back, hash(&read_back)));
}

#[test]
fn an_insert_of_an_encoded_tree_counts_its_levels() {
    let deep = |levels: usize| [[10, 0, 1, b'a'].repeat(levels - 1), vec![0; levels]].concat();
    assert_eq!(read(&deep(513)), Err(ReadError::TooDeep));
    let within = |levels| {
        let mut outer = read(&[0]).unwrap();
        compound(&mut outer).insert("a", read(&deep(levels)).unwrap());
        outer
    };
    assert_eq!(written(&within(511)), deep(512));
    assert!(within(512).write(&mut Vec::new()).is_err());
}

#[test]
fn a_text_whose_written_form_is_too_long_is_refused() {
    for (zeros, held) in [(32767_u16, true), (32768, false)] {
        let zeros = [&zeros.to_be_bytes()[..], &vec![0; zeros.into()]].concat();
        let value = [&b"\x08\0\x01a"[..], &zeros, &[0]].concat();
        let key = [&[1][..], &zeros, &[1, 0]].concat();
        for input in [value, key] {
            let tag = read(&input);
            assert_eq!(tag.as_ref().err(), (!held).then_some(&ReadError::Text));
            let written = tag.map(|tag| tag.write(&mut Vec::new()));
            assert!(written.is_err() || written == Ok(Ok(())));
        }
        let text = StrRef::read(&mut &*zeros).unwrap();
        let mut buffer = String::from("a");
        assert_eq!(text.to_str().is_ok(), held);
        assert_eq!(text.decode_into(&mut buffer).is_ok(), held);
        assert_eq!(buffer.len() > 1, held);
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }

    fn text(&mut self) -> String {
        match self.below(9) {
            0 => "",
            1 => "a",
            2 => "Name",
            3 => "block_states",
            4 => "minecraft:enchantments",
            5 => "a text that is longer than the text in place",
            6 => "\u{416}\u{416}",
            7 => "\u{1F600}x",
            _ => "a\0b",
        }
        .into()
    }

    fn key(&mut self) -> String {
        match self.below(6) {
            0 => self.text(),
            _ => format!("key_{}", self.below(40)),
        }
    }

    fn tag(&mut self, depth: u64) -> Tag {
        match self.below(if depth == 0 { 7 } else { 12 }) {
            0 => Tag::Byte(self.below(9) as i8),
            1 => Tag::Int(self.below(99) as i32),
            2 => Tag::Double(-0.0),
            3 | 4 => Tag::from(self.text()),
            5 => Tag::from(vec![1_i64; 8 * self.below(5) as usize]),
            6 => Tag::Float(1.5),
            7 | 8 => Tag::from(vec![Tag::Int(4); self.below(40) as usize]),
            9 => Tag::List((0..self.below(24)).map(|_| self.tag(depth - 1)).collect()),
            10 => Tag::List(
                (0..self.below(24))
                    .map(|_| self.compound(depth - 1))
                    .collect(),
            ),
            _ => self.compound(depth - 1),
        }
    }

    fn compound(&mut self, depth: u64) -> Tag {
        let mut made = Compound::default();
        for _ in 0..self.below(14) {
            let key = self.key();
            made.insert(&key, self.tag(depth));
        }
        Tag::from(made)
    }
}

fn edit(random: &mut Random, tag: &mut Tag) {
    match tag {
        Tag::Compound(compound) => {
            let key = random.key();
            match random.below(8) {
                0 => drop(compound.remove(&key)),
                1 | 2 => drop(compound.insert(&key, random.tag(1))),
                3 => compound.retain(|key, _| key.len() != 5),
                4 => compound.rename_keys(|from, _| (from == key).then(|| "Name".into())),
                5 => compound.merge(random.compound(1).as_compound().unwrap()),
                _ => {
                    if let Some(child) = compound.get_mut(&key) {
                        edit(random, child);
                    }
                }
            }
        }
        Tag::List(list) if !list.is_empty() => {
            let at = random.below(list.len() as u64) as usize;
            match random.below(4) {
                0 => list.items_mut().push(Tag::Byte(1)),
                1 => *list.get_mut(at).unwrap() = random.tag(1),
                _ => edit(random, list.get_mut(at).unwrap()),
            }
        }
        _ => {}
    }
}

fn encoded_and_owned_trees_agree(trees: u32) {
    let mut random = Random(7);
    for _ in 0..trees {
        let made = random.compound(3);
        let bytes = written(&made);
        let mut encoded = read(&bytes).unwrap();
        let mut owned = encoded.clone();
        own_each_node(&mut owned);
        assert_eq!((&made, hash(&made)), (&encoded, hash(&encoded)));
        for _ in 0..12 {
            let seed = random.below(1 << 40);
            edit(&mut Random(seed), &mut encoded);
            edit(&mut Random(seed), &mut owned);
            let key = random.key();
            let get = |tag: &Tag| tag.as_compound().unwrap().get(&key).map(TagRef::to_tag);
            assert_eq!(get(&encoded), get(&owned));
            let bytes = written(&encoded);
            assert_eq!(bytes, written(&owned));
            assert_eq!((&encoded, hash(&encoded)), (&owned, hash(&owned)));
            assert_eq!(read(&bytes).as_ref(), Ok(&encoded));
        }
    }
}

#[test]
fn each_edit_gives_the_same_tree_on_an_encoded_and_an_owned_tree() {
    encoded_and_owned_trees_agree(100);
}

mod exhaustive {
    #[test]
    fn each_edit_gives_the_same_tree_on_many_trees() {
        super::encoded_and_owned_trees_agree(3000);
    }
}
