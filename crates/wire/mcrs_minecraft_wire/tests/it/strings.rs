use mcrs_minecraft_wire::Bounded;

use crate::support::{
    Kind, Outcome, borrows_from, decoded, encoded, every_prefix_is_short, prefixed, round_trip,
    whole,
};

fn wire_form(text: &str) -> Vec<u8> {
    prefixed(
        i32::try_from(text.len()).unwrap_or_default(),
        text.as_bytes(),
    )
}

#[test]
fn a_text_is_a_var_int_byte_count_and_then_utf8() {
    round_trip(&"", &[0]);
    round_trip(&"ab", b"\x02ab");
    round_trip(&String::from("é€"), &[5, 0xc3, 0xa9, 0xe2, 0x82, 0xac]);
    round_trip(&Box::<str>::from("\u{1f600}"), &[4, 0xf0, 0x9f, 0x98, 0x80]);
    round_trip(&"x".repeat(200), &wire_form(&"x".repeat(200)));
    every_prefix_is_short::<&str>(b"\x02ab");
    every_prefix_is_short::<String>(b"\x02ab");

    let input = *b"\x02abc";
    let (text, rest) = decoded::<&str>(&input).unwrap();
    assert_eq!((text, rest), ("ab", &input[3..]));
    assert!(borrows_from(text.as_bytes(), &input));
}

fn limit_of_four(text: &str, expected: Outcome<()>) {
    let bytes = wire_form(text);
    let written = expected.map(|()| bytes.clone());
    let read = written.as_ref().map(|_| text);
    assert_eq!(encoded(&Bounded::<&str, 4>(text)), written, "{text}");
    assert_eq!(
        encoded(&Bounded::<String, 4>(text.into())),
        written,
        "{text}"
    );
    assert_eq!(
        whole::<Bounded<&str, 4>>(&bytes).as_ref().map(|b| b.0),
        read,
        "{text}"
    );
    assert_eq!(
        whole::<Bounded<String, 4>>(&bytes)
            .as_ref()
            .map(|b| b.0.as_str()),
        read,
        "{text}"
    );
    assert_eq!(
        whole::<Bounded<Box<str>, 4>>(&bytes)
            .as_ref()
            .map(|b| &*b.0),
        read,
        "{text}"
    );
}

#[test]
fn a_limit_counts_utf16_units() {
    let over = Err(Kind::TooLong { len: 5, max: 4 });
    limit_of_four("", Ok(()));
    limit_of_four("abcd", Ok(()));
    limit_of_four("éééé", Ok(()));
    limit_of_four("€€€€", Ok(()));
    limit_of_four("\u{1f600}\u{1f600}", Ok(()));
    limit_of_four("abcde", over);
    limit_of_four("ééééé", Err(Kind::TooLong { len: 5, max: 4 }));
    limit_of_four("a\u{1f600}\u{1f600}", Err(Kind::TooLong { len: 5, max: 4 }));
}

#[test]
fn a_text_without_a_bound_holds_32767_units() {
    for text in ["a".repeat(32_767), "€".repeat(32_767)] {
        round_trip(&text, &wire_form(&text));
        round_trip(&text.as_str(), &wire_form(&text));
    }
    let over = Kind::TooLong {
        len: 32_768,
        max: 32_767,
    };
    for text in ["a".repeat(32_768), "\u{1f600}".repeat(16_384)] {
        let bytes = wire_form(&text);
        assert_eq!(encoded(&text).as_ref(), Err(&over));
        assert_eq!(encoded(text.as_str()).as_ref(), Err(&over));
        assert_eq!(
            encoded(&Box::<str>::from(text.as_str())).as_ref(),
            Err(&over)
        );
        assert_eq!(whole::<&str>(&bytes).as_ref(), Err(&over));
        assert_eq!(whole::<String>(&bytes).as_ref(), Err(&over));
        assert_eq!(whole::<Box<str>>(&bytes).as_ref(), Err(&over));
    }
}

#[test]
fn a_bound_above_the_default_replaces_it() {
    let text = "a".repeat(40_000);
    let bytes = wire_form(&text);
    round_trip(&Bounded::<String, 40_000>(text), &bytes);
}

#[test]
fn a_broken_text_is_refused() {
    let cases: [(Vec<u8>, Kind); 6] = [
        (vec![], Kind::UnexpectedEnd),
        (prefixed(5, b"abc"), Kind::UnexpectedEnd),
        (prefixed(-1, b"abc"), Kind::NegativeLength(-1)),
        (vec![0xff; 5], Kind::VarIntTooLong),
        (vec![1, 0xff], Kind::InvalidUtf8),
        (vec![3, 0xed, 0xa0, 0x80], Kind::InvalidUtf8),
    ];
    for (bytes, kind) in &cases {
        assert_eq!(whole::<&str>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
        assert_eq!(whole::<String>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
        assert_eq!(whole::<Box<str>>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
    }
}
