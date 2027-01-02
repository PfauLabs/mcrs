use crate::item::harness::WireCodec;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_wire::HashedComponent;
use mcrs_minecraft_item_stack_wire::HashedStack;
use mcrs_minecraft_protocol::{Decode, Encode, ErrorKind, VarInt};
use mcrs_minecraft_registries::{IdSet, Resolved};
use mcrs_minecraft_resource_id::Id;

use crate::item::harness::{entry, json_of, list_set, lookup, one_set, registries, tag_set};

#[test]
fn a_hashed_slot_writes_the_map_then_the_set() {
    let hashed = HashedStack {
        kind: Kind(Item::Stone.id().number()),
        count: 3,
        values: vec![HashedComponent {
            component: ComponentType(DataComponentType::MaxStackSize as u16),
            hash: 0x0102_0304,
        }],
        removals: vec![ComponentType(DataComponentType::Damage as u16)],
    };
    let mut wire = Vec::new();
    Some(hashed.clone()).encode(&mut wire).unwrap();
    assert_eq!(wire, [1, 1, 3, 1, 1, 1, 2, 3, 4, 1, 3]);
    assert_eq!(
        Option::<HashedStack>::decode(&mut &wire[..]).unwrap(),
        Some(hashed)
    );

    let mut oversized = vec![1, 3, 0x81, 0x02];
    oversized.extend(std::iter::repeat_n([0, 0, 0, 0, 0], 257).flatten());
    assert!(HashedStack::decode(&mut &oversized[..]).is_err());
}

#[test]
fn a_one_entry_holder_set_is_the_bare_entry() {
    let one: IdSet<Block> = list_set(&["stone"]);
    assert_eq!(one, one_set::<Block>("stone"));
    assert_eq!(json_of(&one), r#""minecraft:stone""#);
    let two: IdSet<Block> = list_set(&["stone", "dirt"]);
    assert_eq!(json_of(&two), r#"["minecraft:stone","minecraft:dirt"]"#);

    let lookup = lookup();
    type Blocks = IdSet<Block>;
    let dirt: Id<Block> = entry("dirt");
    let d = u8::try_from(dirt.number()).unwrap();
    let cases: [(Blocks, &[u8]); 4] = [
        (
            tag_set("logs"),
            &[
                0, 14, b'm', b'i', b'n', b'e', b'c', b'r', b'a', b'f', b't', b':', b'l', b'o',
                b'g', b's',
            ],
        ),
        (IdSet::List(Box::new([dirt])), &[2, d]),
        (IdSet::List(Box::new([dirt, dirt])), &[3, d, d]),
        (IdSet::List(Box::new([])), &[1]),
    ];
    for (set, bytes) in cases {
        let mut wire = Vec::new();
        set.encode_checked(&lookup, &mut wire).unwrap();
        assert_eq!(wire, bytes, "{set:?}");
        assert_eq!(
            Blocks::decode_checked(&lookup, &mut &wire[..]).unwrap(),
            set
        );
    }
}

#[test]
fn a_direct_holder_set_encodes_from_a_registry_without_tags() {
    use mcrs_minecraft_sound_key::registry_keys::SoundEvent;

    assert!(
        registries()
            .tags::<SoundEvent>()
            .is_none_or(|tags| tags.iter().next().is_none())
    );
    let lookup = lookup();
    let names = registries().entries::<SoundEvent>().unwrap().names();
    let id = |n: usize| entry::<SoundEvent>(names.get(n).unwrap().path());
    let (first, fourth) = (id(1), id(4));
    for (set, bytes) in [
        (IdSet::List(Box::new([first])), &[2, 1][..]),
        (IdSet::List(Box::new([fourth, first])), &[3, 4, 1][..]),
    ] {
        let mut wire = Vec::new();
        set.encode_checked(&lookup, &mut wire).unwrap();
        assert_eq!(wire, bytes, "{set:?}");
    }
}

#[test]
fn a_holder_set_naming_what_the_receiver_lacks_fails_the_packet() {
    let lookup = lookup();
    let mut unknown_tag = vec![0, 13];
    unknown_tag.extend(b"minecraft:zzz");
    let mut unassigned = vec![2];
    let blocks = registries().entries::<Block>().unwrap().names().len();
    VarInt(i32::try_from(blocks).unwrap())
        .encode(&mut unassigned)
        .unwrap();
    for (what, wire) in [
        ("a tag the receiver never built", unknown_tag),
        ("a number the receiver never assigned", unassigned),
    ] {
        assert!(
            IdSet::<Block>::decode_checked(&lookup, &mut &wire[..]).is_err(),
            "{what}"
        );
    }
    let stone = u8::try_from(entry::<Block>("stone").number()).unwrap();
    assert_eq!(
        IdSet::<Block>::decode_checked(&lookup, &mut &[2u8, stone][..]).unwrap(),
        one_set("stone")
    );
}

#[test]
fn a_kind_is_a_var_int_on_the_wire() {
    let mut wire = Vec::new();
    DataComponentType::CushionColor.encode(&mut wire).unwrap();
    assert_eq!(wire, [122]);
    assert_eq!(
        DataComponentType::decode(&mut &wire[..]).unwrap(),
        DataComponentType::CushionColor
    );
    let mut unknown = Vec::new();
    VarInt(123).encode(&mut unknown).unwrap();
    let error = DataComponentType::decode(&mut &unknown[..]).unwrap_err();
    assert_eq!(
        error.kind,
        ErrorKind::UnknownTag {
            ty: "data_component_type",
            tag: 123,
        }
    );
}

#[test]
fn a_holder_id_below_zero_is_an_error_not_a_panic() {
    type Sound = mcrs_minecraft_sound::Sound<Resolved>;
    let lookup = lookup();
    let min_var_int = [0x80, 0x80, 0x80, 0x80, 0x08];
    let error = Sound::decode_checked(&lookup, &mut &min_var_int[..]).unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<mcrs_minecraft_protocol::Error>()
            .map(|error| error.kind),
        Some(ErrorKind::OutOfRange {
            what: "holder id",
            value: i32::MIN,
        })
    );
    let too_big = [0xFF, 0xFF, 0xFF, 0xFF, 0x07];
    assert!(Sound::decode_checked(&lookup, &mut &too_big[..]).is_err());
}

#[test]
fn color_channels_floor_and_mask_as_argb_does() {
    use mcrs_minecraft_codec::{ArgbInt, HexRgb, RgbInt};
    for (json, expected) in [
        ("[2.0,0.5,-0.5,1.0]", Some(-98432)),
        ("[0.0,0.0,1.5,0.5]", Some(2130706558)),
        ("[0.0,2.0,0.0,0.5]", Some(2130771456)),
        ("[0.5,0.5,0.5,0.5]", Some(2139062143)),
        ("4294967295", Some(-1)),
        ("-2147483648", Some(i32::MIN)),
        ("1.0", Some(1)),
        ("4294967296", None),
        ("-2147483649", None),
        ("1e10", None),
        ("1.9", None),
    ] {
        assert_eq!(
            serde_json::from_str::<ArgbInt>(json).ok(),
            expected.map(ArgbInt),
            "{json}"
        );
    }
    for (json, rgb, hex) in [
        ("4294967295", Some(-1), Some(0x00FF_FFFF)),
        ("1.0", Some(1), Some(1)),
        ("1.9", None, None),
        ("4294967296", None, None),
    ] {
        assert_eq!(
            serde_json::from_str::<RgbInt>(json).ok(),
            rgb.map(RgbInt),
            "{json}"
        );
        assert_eq!(
            serde_json::from_str::<HexRgb>(json).ok(),
            hex.map(HexRgb),
            "{json}"
        );
    }
    assert_eq!(
        serde_json::from_str::<RgbInt>("[1.0,-0.5,0.5]").unwrap(),
        RgbInt(-32641)
    );
}
