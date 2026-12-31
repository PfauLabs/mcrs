use std::collections::BTreeMap;

use mcrs_minecraft_nbt::{BigEndian, Budget};
use mcrs_minecraft_nbt_serde::{
    List, LongVec, Longs, Slot, from_file, from_file_in_place, from_network, from_network_in_place,
};
use serde_derive::Deserialize;

use crate::support::hex;

#[derive(Debug, Default, Deserialize)]
struct Reused {
    #[serde(default)]
    words: LongVec,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    inner: Slot<Inner>,
}

#[derive(Debug, Default, Deserialize)]
struct Inner {
    n: i32,
}

type Seen = (Vec<i64>, Vec<String>, Option<i32>);

fn seen(value: &Reused) -> Seen {
    let inner = value.inner.get().map(|inner| inner.n);
    (value.words.0.clone(), value.names.clone(), inner)
}

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|&text| text.to_owned()).collect()
}

const FULL: &str = "0c 0005 776f726473 00000002 0000000000000001 0000000000000002 \
     09 0005 6e616d6573 08 00000002 0001 61 0001 62 \
     0a 0005 696e6e6572 03 0001 6e 00000007 00";
const REPEATED: &str = "0a 0005 696e6e6572 03 0001 6e 00000007 00 \
     0a 0005 696e6e6572 03 0001 6e 00000008 00";
const SHORTER: &str = "0c 0005 776f726473 00000001 0000000000000009 \
     09 0005 6e616d6573 08 00000001 0001 63";
const REFUSED: &str = "0c 0005 776f726473 00000001 0000000000000009 \
     09 0005 6e616d6573 03 00000001 00000001";

#[test]
fn a_reused_value_holds_only_what_the_last_input_gives() {
    let full = hex(&format!("0a {FULL} 00"));
    let unlimited = || Budget::unlimited();
    for (entries, value) in [
        (FULL, Some((vec![1, 2], texts(&["a", "b"]), Some(7)))),
        ("", Some((vec![], vec![], None))),
        (SHORTER, Some((vec![9], texts(&["c"]), None))),
        (REPEATED, Some((vec![], vec![], Some(8)))),
        (REFUSED, None),
    ] {
        let network = hex(&format!("0a {entries} 00"));
        let file = hex(&format!("0a 0000 {entries} 00"));
        let mut place = from_network(&mut &full[..], &mut unlimited()).expect("the full value");
        let mut placed = from_network(&mut &full[..], &mut unlimited()).expect("the full value");
        let again = from_network_in_place(&mut &network[..], &mut unlimited(), &mut place);
        let again_file = from_file_in_place(&file, &mut unlimited(), &mut placed);
        for read in [
            from_network(&mut &network[..], &mut unlimited()).ok(),
            from_file(&file, &mut unlimited()).ok(),
            again.ok().map(|()| std::mem::take(&mut place)),
            again_file.ok().map(|()| placed),
        ] {
            assert_eq!(read.as_ref().map(seen), value, "{entries}");
        }
        from_network_in_place(&mut &full[..], &mut unlimited(), &mut place).expect("a value");
        assert_eq!(seen(&place), (vec![1, 2], texts(&["a", "b"]), Some(7)));
    }
}

#[derive(Debug, Deserialize)]
struct Lent<'a, L> {
    items: L,
    #[serde(borrow, default = "no_words")]
    words: Longs<'a>,
}

fn no_words() -> Longs<'static> {
    let empty: &[[u8; 8]] = &[];
    Longs(BigEndian::from(empty))
}

#[test]
fn a_borrowed_list_reports_a_malformed_element_at_the_read() {
    let items = |list: &str| format!("09 0005 6974656d73 {list}");
    let one = items("08 00000001 0001 61");
    let words = "0c 0005 776f726473 00000001 0000000000000007";
    let ints = "0b 0005 776f726473 00000001 00000007";
    for (entries, value) in [
        (format!("{one} {words}"), Some((texts(&["a"]), vec![7]))),
        (one.clone(), Some((texts(&["a"]), vec![]))),
        (items("00 00000000"), Some((vec![], vec![]))),
        (
            format!("{one} {}", items("08 00000002 0001 62 0001 63")),
            Some((texts(&["b", "c"]), vec![])),
        ),
        (items("08 00000002 0001 61 0001 ff"), None),
        (items("01 00000001 01"), None),
        (format!("{one} {ints}"), None),
        (String::new(), None),
    ] {
        let bytes = hex(&format!("0a {entries} 00"));
        let read = from_network::<Lent<List<&str>>>(&mut &bytes[..], &mut Budget::unlimited()).ok();
        let read = read.map(|lent| {
            let items: Vec<_> = lent.items.iter().map(str::to_owned).collect();
            assert_eq!(lent.items.len(), items.len(), "{entries}");
            assert_eq!(lent.items.is_empty(), items.is_empty(), "{entries}");
            (items, lent.words.0.iter().collect::<Vec<i64>>())
        });
        assert_eq!(read, value, "{entries}");
    }
}

#[test]
fn a_text_whose_written_form_is_too_long_is_refused() {
    type Names = BTreeMap<String, String>;
    for (zeros, held) in [(32767_u16, true), (32768, false)] {
        let zeros = [&zeros.to_be_bytes()[..], &vec![0; zeros.into()]].concat();
        let value = [&b"\x08\0\x01a"[..], &zeros, &[0]].concat();
        let key = [&[8][..], &zeros, &[0, 0, 0]].concat();
        for entries in [value, key] {
            let network = [&[10][..], &entries].concat();
            let file = [&[10, 0, 0][..], &entries].concat();
            let read = from_network::<Names>(&mut &*network, &mut Budget::unlimited());
            assert_eq!(read.is_ok(), held);
            assert_eq!(
                from_file::<Names>(&file, &mut Budget::unlimited()).is_ok(),
                held
            );
        }
    }
}
