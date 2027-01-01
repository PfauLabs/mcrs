use mcrs_minecraft_resource::{ResourceKey, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::{Decode, VarInt, WireId};

use crate::support::{
    Kind, borrows_from, encoded, every_prefix_is_short, prefixed, round_trip, whole,
};

struct Thing;

const STONE: &[u8] = b"\x0fminecraft:stone";

#[test]
fn a_resource_name_is_the_text_of_its_namespace_and_path() {
    let location = ResourceLocation::new("minecraft", "stone").unwrap();
    let owned = ResourceLocationBuf::from(location);
    let key = ResourceKeyBuf::<Thing>::from_location(owned.clone());
    round_trip(&location, STONE);
    round_trip(&owned, STONE);
    round_trip(&key, STONE);
    assert_eq!(
        encoded(&ResourceKey::<Thing>::new(location)).as_deref(),
        Ok(STONE)
    );
    every_prefix_is_short::<ResourceLocation>(STONE);
    every_prefix_is_short::<ResourceLocationBuf>(STONE);
    every_prefix_is_short::<ResourceKeyBuf<Thing>>(STONE);

    let read = whole::<ResourceLocation>(STONE).unwrap();
    assert!(borrows_from(read.path().as_bytes(), STONE));
}

#[test]
fn a_name_without_a_namespace_reads_as_minecraft() {
    let location = ResourceLocation::new("minecraft", "stone").unwrap();
    for bytes in [&b"\x05stone"[..], b"\x06:stone"] {
        assert_eq!(whole::<ResourceLocation>(bytes), Ok(location));
        assert_eq!(
            whole::<ResourceLocationBuf>(bytes),
            Ok(ResourceLocationBuf::from(location))
        );
        assert_eq!(
            whole::<ResourceKeyBuf<Thing>>(bytes),
            Ok(ResourceKeyBuf::from_location(location.to_buf()))
        );
    }
}

#[test]
fn a_name_read_without_a_namespace_is_written_with_it() {
    let location = whole::<ResourceLocation>(b"\x05stone").unwrap();
    assert_eq!(encoded(&location).as_deref(), Ok(STONE));
    let owned = whole::<ResourceLocationBuf>(b"\x05stone").unwrap();
    assert_eq!(encoded(&owned).as_deref(), Ok(STONE));
    let key = whole::<ResourceKeyBuf<Thing>>(b"\x05stone").unwrap();
    assert_eq!(encoded(&key).as_deref(), Ok(STONE));
}

#[test]
fn an_invalid_name_does_not_decode() {
    for text in ["Stone", "a:b:c", "a b", "A:b"] {
        let bytes = prefixed(i32::try_from(text.len()).unwrap(), text.as_bytes());
        assert!(ResourceLocation::decode(&mut &bytes[..]).is_err(), "{text}");
        assert!(
            ResourceLocationBuf::decode(&mut &bytes[..]).is_err(),
            "{text}"
        );
        assert!(
            ResourceKeyBuf::<Thing>::decode(&mut &bytes[..]).is_err(),
            "{text}"
        );
    }
}

#[test]
fn a_resource_name_holds_32767_bytes() {
    let longest = "a".repeat(32_767 - "minecraft:".len());
    let over = format!("{longest}a");
    let too_long = Kind::TooLong {
        len: 32_768,
        max: 32_767,
    };

    let location = ResourceLocationBuf::new("minecraft", &longest).unwrap();
    let bytes = prefixed(32_767, location.as_str().as_bytes());
    round_trip(&location, &bytes);
    round_trip(&location.as_location(), &bytes);

    let location = ResourceLocationBuf::new("minecraft", &over).unwrap();
    let bytes = prefixed(32_768, location.as_str().as_bytes());
    assert_eq!(encoded(&location).as_ref(), Err(&too_long));
    assert_eq!(encoded(&location.as_location()).as_ref(), Err(&too_long));
    assert_eq!(whole::<ResourceLocation>(&bytes).as_ref(), Err(&too_long));
    assert_eq!(
        whole::<ResourceLocationBuf>(&bytes).as_ref(),
        Err(&too_long)
    );
}

#[test]
fn an_id_is_its_number_as_a_var_int() {
    for (number, bytes) in [
        (0, &[0][..]),
        (128, &[0x80, 1]),
        (u16::MAX, &[0xff, 0xff, 3]),
    ] {
        let id = Id::<Thing>::checked(number, 1 << 16).unwrap();
        round_trip(&id, bytes);
        every_prefix_is_short::<Id<Thing>>(bytes);
        assert_eq!(encoded(&WireId::<Thing>::new(number)).as_deref(), Ok(bytes));
        assert!(whole::<WireId<Thing>>(bytes) == Ok(WireId::new(number)));
        assert_eq!(WireId::from(id).number(), number);
    }
    for raw in [-1, 65_536, i32::MAX] {
        let bytes = encoded(&VarInt(raw)).unwrap();
        assert!(Id::<Thing>::decode(&mut &bytes[..]).is_err(), "{raw}");
        assert!(WireId::<Thing>::decode(&mut &bytes[..]).is_err(), "{raw}");
    }
}
