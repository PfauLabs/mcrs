use mcrs_minecraft_wire::{Bounded, Decode, Encode, RawBytes, VarInt};

use crate::support::{
    Kind, borrows_from, decoded, encoded, every_prefix_is_short, round_trip, whole,
};

#[derive(Debug, PartialEq, Encode, Decode)]
struct Named {
    id: VarInt,
    name: String,
    count: Option<u16>,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Tuple(u16, VarInt, bool);

#[derive(Debug, PartialEq, Encode, Decode)]
struct Unit;

#[derive(Debug, PartialEq, Encode, Decode)]
struct EmptyNamed {}

#[derive(Debug, PartialEq, Encode, Decode)]
struct EmptyTuple();

#[derive(Debug, PartialEq, Encode, Decode)]
struct ManyNames {
    r#type: u8,
    w: u8,
    r: u8,
    out: u8,
    input: u8,
    ctx: u8,
    disc: u8,
    tag: u8,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Borrowing<'a> {
    name: &'a str,
    data: &'a [u8],
    rest: RawBytes<'a>,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Generic<T: Copy> {
    first: T,
    more: Vec<T>,
    pair: (T, u8),
    plain: u8,
}

trait Family {
    type Member;
}

#[derive(Debug, PartialEq)]
struct Narrow;

impl Family for Narrow {
    type Member = u16;
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Associated<F>
where
    F: Family,
{
    member: F::Member,
    members: Vec<F::Member>,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct BorrowingLimit<'a, const MAX: usize> {
    host: Bounded<&'a str, MAX>,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Fixed<const N: usize>([u8; N]);

#[derive(Encode)]
struct TwoLifetimes<'a, 'b> {
    first: &'a str,
    second: &'b str,
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum Shape {
    Unit,
    Tuple(u16, VarInt),
    Named { to: u8, name: String },
    EmptyTuple(),
    EmptyNamed {},
    Last,
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum Positional {
    First = 0,
    Second = 1,
    Third,
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum Numbered {
    A = -1,
    B,
    C = 4,
    D,
}

#[derive(Encode)]
struct Tail<T: ?Sized> {
    head: u8,
    tail: T,
}

trait Anywhere<'a> {}

impl Anywhere<'_> for u16 {}

#[derive(Debug, PartialEq, Encode, Decode)]
struct HigherRanked<T>
where
    T: for<'a> Anywhere<'a>,
{
    value: T,
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum Message<'a, T> {
    Text(&'a str),
    Value { value: T, values: Vec<T> },
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Holder {
    shape: Shape,
    after: u8,
}

#[test]
fn a_struct_is_its_fields_in_order() {
    let named = Named {
        id: VarInt(128),
        name: String::from("ab"),
        count: Some(3),
    };
    let bytes = [0x80, 1, 2, b'a', b'b', 1, 0, 3];
    round_trip(&named, &bytes);
    every_prefix_is_short::<Named>(&bytes);

    let bytes = [1, 2, 3, 1];
    round_trip(&Tuple(0x0102, VarInt(3), true), &bytes);
    every_prefix_is_short::<Tuple>(&bytes);

    let many = ManyNames {
        r#type: 1,
        w: 2,
        r: 3,
        out: 4,
        input: 5,
        ctx: 6,
        disc: 7,
        tag: 8,
    };
    round_trip(&many, &[1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn a_struct_without_fields_has_no_bytes() {
    round_trip(&Unit, &[]);
    round_trip(&EmptyNamed {}, &[]);
    round_trip(&EmptyTuple(), &[]);
    assert_eq!(decoded::<Unit>(&[1]), Ok((Unit, &[1_u8][..])));
}

#[test]
fn a_struct_with_a_lifetime_borrows_from_the_input() {
    let input = *b"\x02ab\x02cdef";
    let value = whole::<Borrowing>(&input).unwrap();
    assert_eq!(
        value,
        Borrowing {
            name: "ab",
            data: b"cd",
            rest: RawBytes(b"ef"),
        }
    );
    assert!(borrows_from(value.name.as_bytes(), &input));
    assert!(borrows_from(value.data, &input));
    assert!(borrows_from(value.rest.0, &input));
    assert_eq!(encoded(&value).as_deref(), Ok(&input[..]));
}

#[test]
fn a_generic_struct_uses_the_codecs_of_its_field_types() {
    let value = Generic {
        first: 1_u16,
        more: vec![2],
        pair: (3, 4),
        plain: 5,
    };
    round_trip(&value, &[0, 1, 1, 0, 2, 0, 3, 4, 5]);

    let value = Associated::<Narrow> {
        member: 1,
        members: vec![2],
    };
    round_trip(&value, &[0, 1, 1, 0, 2]);

    let value = BorrowingLimit::<2> {
        host: Bounded("ab"),
    };
    round_trip(&value, b"\x02ab");
    assert_eq!(
        whole::<BorrowingLimit<1>>(b"\x02ab"),
        Err(Kind::TooLong { len: 2, max: 1 })
    );
    assert_eq!(
        encoded(&BorrowingLimit::<1> {
            host: Bounded("ab")
        }),
        Err(Kind::TooLong { len: 2, max: 1 })
    );

    round_trip(&Fixed([1, 2, 3]), &[1, 2, 3]);
}

#[test]
fn an_encoder_can_borrow_for_two_lifetimes() {
    let value = TwoLifetimes {
        first: "a",
        second: "b",
    };
    assert_eq!(encoded(&value).as_deref(), Ok(&b"\x01a\x01b"[..]));
}

#[test]
fn an_enum_is_the_position_of_its_variant_and_then_the_fields() {
    let cases: [(Shape, &[u8]); 6] = [
        (Shape::Unit, &[0]),
        (Shape::Tuple(0x0102, VarInt(3)), &[1, 1, 2, 3]),
        (
            Shape::Named {
                to: 9,
                name: String::from("a"),
            },
            &[2, 9, 1, b'a'],
        ),
        (Shape::EmptyTuple(), &[3]),
        (Shape::EmptyNamed {}, &[4]),
        (Shape::Last, &[5]),
    ];
    for (value, bytes) in cases {
        round_trip(&value, bytes);
        every_prefix_is_short::<Shape>(bytes);
    }

    round_trip(&Positional::First, &[0]);
    round_trip(&Positional::Second, &[1]);
    round_trip(&Positional::Third, &[2]);
}

#[test]
fn a_tag_follows_the_discriminant_of_its_variant() {
    for (value, tag) in [
        (Numbered::A, -1),
        (Numbered::B, 0),
        (Numbered::C, 4),
        (Numbered::D, 5),
    ] {
        let bytes = encoded(&VarInt(tag)).unwrap();
        assert_eq!(encoded(&value).as_ref(), Ok(&bytes), "{value:?}");
        assert_eq!(whole::<Numbered>(&bytes), Ok(value), "{tag}");
    }
}

#[test]
fn an_unsized_last_field_is_written_like_the_sized_one() {
    let sized = Tail {
        head: 1,
        tail: [2_u8, 3],
    };
    let unsized_tail: &Tail<[u8]> = &sized;
    assert_eq!(encoded(unsized_tail).as_deref(), Ok(&[1, 2, 2, 3][..]));
}

#[test]
fn a_higher_ranked_bound_keeps_its_own_lifetime() {
    round_trip(&HigherRanked { value: 1_u16 }, &[0, 1]);
}

#[test]
fn a_generic_enum_can_borrow() {
    round_trip(&Message::<u16>::Text("a"), b"\x00\x01a");
    round_trip(
        &Message::Value {
            value: 1_u16,
            values: vec![2],
        },
        &[1, 0, 1, 1, 0, 2],
    );
}

#[test]
fn an_unknown_tag_names_the_enum_and_the_tag() {
    for tag in [6, 127, 128, -1, i32::MAX, i32::MIN] {
        let bytes = encoded(&VarInt(tag)).unwrap();
        assert_eq!(
            whole::<Shape>(&bytes),
            Err(Kind::UnknownTag { ty: "Shape", tag }),
            "{tag}"
        );
    }
    assert_eq!(
        whole::<Positional>(&[3]),
        Err(Kind::UnknownTag {
            ty: "Positional",
            tag: 3
        })
    );
    assert_eq!(
        whole::<Message<u8>>(&[2]),
        Err(Kind::UnknownTag {
            ty: "Message",
            tag: 2
        })
    );
}

#[test]
fn a_tag_is_read_as_a_var_int() {
    assert_eq!(whole::<Shape>(&[0x80, 0]), Ok(Shape::Unit));
    assert_eq!(whole::<Shape>(&[]), Err(Kind::UnexpectedEnd));
    assert_eq!(whole::<Shape>(&[0x80]), Err(Kind::UnexpectedEnd));
    assert_eq!(whole::<Shape>(&[0xff; 5]), Err(Kind::VarIntTooLong));
}

#[test]
fn a_field_that_fails_gives_its_own_kind() {
    assert_eq!(
        whole::<Holder>(&[6, 0]),
        Err(Kind::UnknownTag {
            ty: "Shape",
            tag: 6
        })
    );
    assert_eq!(whole::<Holder>(&[2, 0, 1, 0xff, 0]), Err(Kind::InvalidUtf8));
    assert_eq!(whole::<Holder>(&[0]), Err(Kind::UnexpectedEnd));
    assert_eq!(
        whole::<Vec<Named>>(&[1, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 0]),
        Err(Kind::NegativeLength(-1))
    );
    assert_eq!(
        encoded(&vec![BorrowingLimit::<1> {
            host: Bounded("ab")
        }]),
        Err(Kind::TooLong { len: 2, max: 1 })
    );
}
