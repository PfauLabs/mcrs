use mcrs_minecraft_wire::{Bounded, RawBytes};

use crate::support::{Kind, borrows_from, decoded, encoded, prefixed, round_trip, whole};

const OVER_TWO: Kind = Kind::TooLong { len: 3, max: 2 };

#[test]
fn a_bound_on_a_sequence_counts_elements() {
    let two = [2, 0, 1, 0, 2];
    round_trip(&Bounded::<Vec<u16>, 2>(vec![1, 2]), &two);
    assert_eq!(
        whole::<Bounded<Box<[u16]>, 2>>(&two),
        Ok(Bounded(Box::from([1, 2])))
    );
    assert_eq!(
        encoded(&Bounded::<&[u16], 2>(&[1, 2])).as_deref(),
        Ok(&two[..])
    );

    let three = [3, 0, 1, 0, 2, 0, 3];
    assert_eq!(
        encoded(&Bounded::<Vec<u16>, 2>(vec![1, 2, 3])),
        Err(OVER_TWO)
    );
    assert_eq!(encoded(&Bounded::<&[u16], 2>(&[1, 2, 3])), Err(OVER_TWO));
    assert_eq!(whole::<Bounded<Vec<u16>, 2>>(&three), Err(OVER_TWO));
    assert_eq!(whole::<Bounded<Box<[u16]>, 2>>(&three), Err(OVER_TWO));
    assert_eq!(whole::<Bounded<Vec<u16>, 2>>(&[3]), Err(OVER_TWO));
    assert_eq!(
        whole::<Bounded<Vec<u16>, 2>>(&[2, 0, 1]),
        Err(Kind::UnexpectedEnd)
    );
    assert_eq!(
        whole::<Bounded<Vec<u16>, 2>>(&prefixed(-1, &[])),
        Err(Kind::NegativeLength(-1))
    );
}

#[test]
fn a_bound_on_bytes_borrows_from_the_input() {
    let input = [2_u8, 8, 9, 10];
    let (bytes, rest) = decoded::<Bounded<&[u8], 2>>(&input).unwrap();
    assert_eq!((bytes, rest), (Bounded(&input[1..3]), &input[3..]));
    assert!(borrows_from(bytes.0, &input));
    assert_eq!(encoded(&bytes).as_deref(), Ok(&input[..3]));
    assert_eq!(whole::<Bounded<&[u8], 2>>(&[3, 1, 2, 3]), Err(OVER_TWO));
    assert_eq!(encoded(&Bounded::<&[u8], 2>(&[1, 2, 3])), Err(OVER_TWO));
    assert_eq!(
        whole::<Bounded<&[u8], 2>>(&[2, 1]),
        Err(Kind::UnexpectedEnd)
    );
}

#[test]
fn a_bound_inside_a_sequence_limits_each_element() {
    round_trip(
        &Bounded::<Vec<Bounded<&str, 2>>, 2>(vec![Bounded("ab"), Bounded("")]),
        b"\x02\x02ab\x00",
    );
    assert_eq!(
        whole::<Bounded<Vec<Bounded<&str, 2>>, 2>>(b"\x01\x03abc"),
        Err(OVER_TWO)
    );
}

#[test]
fn a_bound_on_raw_bytes_counts_the_rest_of_the_input() {
    let input = [1_u8, 2];
    let (raw, rest) = decoded::<Bounded<RawBytes, 2>>(&input).unwrap();
    assert_eq!((raw, rest), (Bounded(RawBytes(&input)), &[][..]));
    assert!(borrows_from(raw.0.0, &input));
    assert_eq!(encoded(&raw).as_deref(), Ok(&input[..]));
    assert_eq!(whole::<Bounded<RawBytes, 2>>(&[1, 2, 3]), Err(OVER_TWO));
    assert_eq!(
        encoded(&Bounded::<RawBytes, 2>(RawBytes(&[1, 2, 3]))),
        Err(OVER_TWO)
    );
}

#[test]
fn a_bounded_value_stands_for_its_value() {
    let name = Bounded::<String, 8>::from(String::from("steve"));
    assert_eq!(name, Bounded(String::from("steve")));
    assert_eq!((name.len(), name.to_string()), (5, String::from("steve")));
    assert_eq!(Bounded::<u8, 1>::default(), Bounded(0));
    assert!(Bounded::<u8, 1>(1) < Bounded(2));

    assert_eq!(serde_json::to_string(&name).unwrap(), "\"steve\"");
    assert_eq!(
        serde_json::from_str::<Bounded<String, 8>>("\"steve\"").unwrap(),
        name
    );
}
