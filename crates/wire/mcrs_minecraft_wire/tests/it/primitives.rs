use std::borrow::Cow;
use std::fmt::Debug;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{DVec3, IVec3, Vec2, Vec3, Vec4};
use mcrs_minecraft_wire::{Decode, Encode, RawBytes, Result, VarInt};
use uuid::Uuid;

use crate::support::{
    Kind, borrows_from, decoded, encoded, every_prefix_is_short, round_trip, whole,
};

fn number<T>(cases: &[(T, &[u8])])
where
    T: Encode + PartialEq + Debug + for<'a> Decode<'a>,
{
    for (value, bytes) in cases {
        round_trip(value, bytes);
        every_prefix_is_short::<T>(bytes);
    }
}

#[test]
fn an_integer_is_big_endian_in_its_own_width() {
    number::<u8>(&[(0, &[0]), (0xab, &[0xab]), (u8::MAX, &[0xff])]);
    number::<i8>(&[(i8::MIN, &[0x80]), (-1, &[0xff]), (i8::MAX, &[0x7f])]);
    number::<u16>(&[(0x0102, &[1, 2]), (u16::MAX, &[0xff; 2])]);
    number::<i16>(&[(i16::MIN, &[0x80, 0]), (-2, &[0xff, 0xfe])]);
    number::<u32>(&[(0x0102_0304, &[1, 2, 3, 4]), (u32::MAX, &[0xff; 4])]);
    number::<i32>(&[
        (i32::MIN, &[0x80, 0, 0, 0]),
        (-2, &[0xff, 0xff, 0xff, 0xfe]),
    ]);
    number::<u64>(&[(0x0102_0304_0506_0708, &[1, 2, 3, 4, 5, 6, 7, 8])]);
    number::<i64>(&[(i64::MIN, &[0x80, 0, 0, 0, 0, 0, 0, 0]), (-1, &[0xff; 8])]);
    let wide: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    number::<u128>(&[(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10, &wide)]);
    number::<i128>(&[
        (0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10, &wide),
        (-1, &[0xff; 16]),
    ]);
}

#[test]
fn a_float_keeps_its_bits() {
    let singles: [(u32, [u8; 4]); 4] = [
        (1.0_f32.to_bits(), [0x3f, 0x80, 0, 0]),
        ((-0.0_f32).to_bits(), [0x80, 0, 0, 0]),
        (f32::INFINITY.to_bits(), [0x7f, 0x80, 0, 0]),
        (0x7fc0_0001, [0x7f, 0xc0, 0, 1]),
    ];
    for (bits, bytes) in singles {
        assert_eq!(encoded(&f32::from_bits(bits)).as_deref(), Ok(&bytes[..]));
        assert_eq!(whole::<f32>(&bytes).map(f32::to_bits), Ok(bits));
        assert_eq!(whole::<f32>(&bytes[..3]), Err(Kind::UnexpectedEnd));
    }
    let doubles: [(u64, [u8; 8]); 3] = [
        (1.0_f64.to_bits(), [0x3f, 0xf0, 0, 0, 0, 0, 0, 0]),
        ((-0.0_f64).to_bits(), [0x80, 0, 0, 0, 0, 0, 0, 0]),
        (0x7ff8_0000_0000_0001, [0x7f, 0xf8, 0, 0, 0, 0, 0, 1]),
    ];
    for (bits, bytes) in doubles {
        assert_eq!(encoded(&f64::from_bits(bits)).as_deref(), Ok(&bytes[..]));
        assert_eq!(whole::<f64>(&bytes).map(f64::to_bits), Ok(bits));
        assert_eq!(whole::<f64>(&bytes[..7]), Err(Kind::UnexpectedEnd));
    }
}

#[test]
fn a_bool_writes_zero_or_one_and_reads_any_other_byte_as_true() {
    round_trip(&false, &[0]);
    round_trip(&true, &[1]);
    for byte in [2, 0x80, 0xff] {
        assert_eq!(whole::<bool>(&[byte]), Ok(true), "{byte}");
    }
    assert_eq!(whole::<bool>(&[]), Err(Kind::UnexpectedEnd));
}

#[test]
fn an_option_is_a_bool_and_then_the_value() {
    round_trip(&None::<u16>, &[0]);
    round_trip(&Some(0x0102_u16), &[1, 1, 2]);
    round_trip(&Some(None::<u8>), &[1, 0]);
    round_trip(&Some(Some(7_u8)), &[1, 1, 7]);
    assert_eq!(whole::<Option<u8>>(&[2, 9]), Ok(Some(9)));
    assert_eq!(decoded::<Option<u8>>(&[0, 9]), Ok((None, &[9_u8][..])));
    every_prefix_is_short::<Option<u16>>(&[1, 1, 2]);
}

#[test]
fn a_wrapper_has_the_form_of_its_value() {
    let seven = &[0_u8, 7][..];
    assert_eq!(encoded(&&7_u16).as_deref(), Ok(seven));
    round_trip(&Box::new(7_u16), seven);
    round_trip(&Cow::<u16>::Owned(7), seven);
    round_trip(&Box::<str>::from("ab"), b"\x02ab");
    assert_eq!(encoded(&Cow::Borrowed("ab")).as_deref(), Ok(&b"\x02ab"[..]));
    assert_eq!(
        encoded(&Cow::Borrowed(&[1_u8, 2][..])).as_deref(),
        Ok(&[2, 1, 2][..])
    );
    assert!(matches!(
        whole::<Cow<str>>(b"\x02ab"),
        Ok(Cow::Owned(text)) if text == "ab"
    ));
    assert!(matches!(
        whole::<Cow<[u8]>>(&[2, 1, 2]),
        Ok(Cow::Owned(bytes)) if bytes == [1, 2]
    ));
}

#[test]
fn an_array_has_no_count() {
    round_trip(&[1_u16, 2, 3], &[0, 1, 0, 2, 0, 3]);
    round_trip(&[] as &[u8; 0], &[]);
    round_trip(&[9_u8, 8, 7], &[9, 8, 7]);
    round_trip(&[true, false], &[1, 0]);
    round_trip(&[String::from("a"), String::from("bc")], b"\x01a\x02bc");
    every_prefix_is_short::<[u16; 3]>(&[0, 1, 0, 2, 0, 3]);
    every_prefix_is_short::<[String; 2]>(b"\x01a\x02bc");
    assert_eq!(
        whole::<[VarInt; 2]>(&[1, 0xff, 0xff, 0xff, 0xff, 0xff]),
        Err(Kind::VarIntTooLong)
    );
}

static DROPPED: AtomicUsize = AtomicUsize::new(0);

struct Counted;

impl Decode<'_> for Counted {
    fn decode(input: &mut &[u8]) -> Result<Self> {
        u8::decode(input).map(|_| Counted)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn an_array_that_fails_drops_the_elements_it_read() {
    assert!(whole::<[Counted; 3]>(&[1, 2]).is_err());
    assert_eq!(DROPPED.load(Ordering::Relaxed), 2);
}

#[test]
fn a_borrowed_array_points_into_the_input() {
    let input = [1_u8, 2, 3, 4, 5];
    let (array, rest) = decoded::<&[u8; 4]>(&input).unwrap();
    assert_eq!((array, rest), (&[1, 2, 3, 4], &input[4..]));
    assert!(borrows_from(array, &input));
    assert_eq!(encoded(array).as_deref(), Ok(&input[..4]));
    every_prefix_is_short::<&[u8; 4]>(&input[..4]);
}

#[test]
fn a_tuple_is_its_elements_in_order() {
    round_trip(&(1_u8, 0x0203_u16), &[1, 2, 3]);
    round_trip(&(1_u8, VarInt(128), true), &[1, 0x80, 1, 1]);
    round_trip(&(1_u8, 2_u8, 3_u8, 4_u8), &[1, 2, 3, 4]);
    every_prefix_is_short::<(u8, u16)>(&[1, 2, 3]);
    every_prefix_is_short::<(u8, VarInt, bool)>(&[1, 0x80, 1, 1]);
    every_prefix_is_short::<(u8, u8, u8, u8)>(&[1, 2, 3, 4]);
}

#[test]
fn raw_bytes_take_the_rest_of_the_input() {
    for input in [&[][..], &[1, 2, 3]] {
        let (raw, rest) = decoded::<RawBytes>(input).unwrap();
        assert_eq!((raw, rest), (RawBytes(input), &[][..]));
        assert!(borrows_from(raw.0, input));
        assert_eq!(encoded(&raw).as_deref(), Ok(input));
    }
    let raw = RawBytes::from(&[1_u8, 2, 3][..]);
    assert_eq!(raw.len(), 3);
    assert_eq!(<&[u8]>::from(raw), &[1, 2, 3]);
    assert_eq!(RawBytes::default(), RawBytes(&[]));
}

#[test]
fn a_uuid_is_sixteen_big_endian_bytes() {
    let bytes = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    round_trip(&Uuid::from_bytes(bytes), &bytes);
    every_prefix_is_short::<Uuid>(&bytes);
}

#[test]
fn a_vector_writes_its_components_from_x() {
    let singles = [
        0x3f, 0x80, 0, 0, 0x40, 0, 0, 0, 0x40, 0x40, 0, 0, 0x40, 0x80, 0, 0,
    ];
    round_trip(&Vec2::new(1.0, 2.0), &singles[..8]);
    round_trip(&Vec3::new(1.0, 2.0, 3.0), &singles[..12]);
    round_trip(&Vec4::new(1.0, 2.0, 3.0, 4.0), &singles);
    every_prefix_is_short::<Vec2>(&singles[..8]);
    every_prefix_is_short::<Vec3>(&singles[..12]);
    every_prefix_is_short::<Vec4>(&singles);

    let ints = [0, 0, 0, 1, 0xff, 0xff, 0xff, 0xfe, 0, 0, 0, 3];
    round_trip(&IVec3::new(1, -2, 3), &ints);
    every_prefix_is_short::<IVec3>(&ints);

    let doubles = [
        0x3f, 0xf0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0x40, 8, 0, 0, 0, 0, 0, 0,
    ];
    round_trip(&DVec3::new(1.0, 2.0, 3.0), &doubles);
    every_prefix_is_short::<DVec3>(&doubles);
}

#[test]
fn a_whole_decode_refuses_bytes_after_the_value() {
    assert_eq!(whole::<u16>(&[0, 7]), Ok(7));
    assert_eq!(whole::<u16>(&[0, 7, 1, 2]), Err(Kind::TrailingBytes(2)));
    assert_eq!(whole::<u16>(&[0]), Err(Kind::UnexpectedEnd));
    let input = *b"\x02ab";
    let text = whole::<&str>(&input).unwrap();
    assert!(borrows_from(text.as_bytes(), &input));
}
