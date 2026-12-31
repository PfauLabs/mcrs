use std::collections::BTreeMap;
use std::marker::PhantomData;

use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{
    encode_wire_bytes, from_network, from_network_in_place, from_network_seed,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_derive::{Deserialize as InPlace, Serialize as Written};

#[derive(Clone, Debug, Default, PartialEq, Written, InPlace)]
struct Root {
    id: i32,
    #[serde(alias = "Name")]
    name: String,
    kept: Vec<Item>,
    #[serde(default)]
    level: Option<i64>,
    map: BTreeMap<String, Vec<i16>>,
    shape: Shape,
    shapes: Vec<Shape>,
}

#[derive(Clone, Debug, Default, PartialEq, Written, InPlace)]
struct Item {
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<u8>,
    data: Vec<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
enum Shape {
    #[default]
    None,
    One(i32),
    Two(i32, i32),
    Named {
        side: f32,
        name: String,
    },
}

impl Serialize for Shape {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Named<'a> {
            side: f32,
            name: &'a str,
        }
        match self {
            Self::None => serializer.serialize_str("None"),
            Self::One(value) => serializer.collect_map([("One", value)]),
            Self::Two(a, b) => serializer.collect_map([("Two", [a, b])]),
            Self::Named { side, name } => {
                serializer.collect_map([("Named", Named { side: *side, name })])
            }
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
struct Flat {
    id: i32,
    #[serde(flatten)]
    rest: BTreeMap<String, Any>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum Any {
    Number(f64),
    Text(String),
    List(Vec<Any>),
    Map(BTreeMap<String, Any>),
}

fn root() -> Root {
    let shapes = vec![
        Shape::One(3),
        Shape::Two(1, 2),
        Shape::Named {
            side: 0.5,
            name: "стол".to_owned(),
        },
    ];
    Root {
        id: 7,
        name: "minecraft:chest".to_owned(),
        kept: (0..3)
            .map(|index| Item {
                text: format!("item {index}"),
                count: (index != 1).then_some(index),
                data: (0..i64::from(index)).collect(),
            })
            .collect(),
        level: Some(-1),
        map: BTreeMap::from([("a".to_owned(), vec![1, 2]), ("bb".to_owned(), vec![])]),
        shape: Shape::Named {
            side: 1.5,
            name: "x".to_owned(),
        },
        shapes,
    }
}

type Outcome = (Result<String, String>, usize, Budget);

fn agree<T: DeserializeOwned + std::fmt::Debug>(bytes: &[u8]) -> bool {
    let limits = [
        Budget::unlimited(),
        Budget::default(),
        Budget {
            bytes: 500,
            tags: 60,
        },
    ];
    let mut read = false;
    for limit in limits {
        let outcome = |exact: bool| -> Outcome {
            let (mut rest, mut budget) = (bytes, limit);
            let value = if exact {
                from_network_seed(PhantomData::<T>, &mut rest, &mut budget)
            } else {
                from_network(&mut rest, &mut budget)
            };
            let value = value.map(|value| format!("{value:?}"));
            (value.map_err(|error| error.to_string()), rest.len(), budget)
        };
        let (first, exact) = (outcome(false), outcome(true));
        assert_eq!(first, exact, "{bytes:?}");
        read |= first.0.is_ok();
    }
    read
}

fn mutant(bytes: &[u8], random: &mut impl FnMut(usize) -> usize) -> Vec<u8> {
    let mut mutant = bytes.to_vec();
    let at = random(mutant.len());
    match random(5) {
        0 => mutant[at] ^= 1 << random(8),
        1 => mutant[at] = random(13) as u8,
        2 => drop(mutant.remove(at)),
        3 => {
            let from = random(mutant.len());
            let to = mutant.len().min(from + 1 + random(60));
            let piece = mutant[from..to].to_vec();
            drop(mutant.splice(at..at, piece));
        }
        _ => mutant.truncate(at),
    }
    mutant
}

#[test]
fn a_changed_value_reads_as_the_exact_reader_reads_it_and_leaves_no_old_data_in_place() {
    let mut bytes = Vec::new();
    encode_wire_bytes(&root(), &mut bytes).expect("the value has an NBT form");
    let name = bytes.windows(4).position(|name| name == b"name");
    let mut aliased = bytes.clone();
    aliased[name.expect("the name of the root")] = b'N';
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = move |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    let mut place = root();
    let mut reads = 0;
    for index in 0..4000 {
        let source = if index % 2 == 0 { &bytes } else { &aliased };
        let bytes = if index < 2 {
            source.clone()
        } else {
            mutant(source, &mut random)
        };
        reads += u32::from(agree::<Root>(&bytes));
        agree::<Flat>(&bytes);
        let fresh = from_network::<Root>(&mut &bytes[..], &mut Budget::default());
        let read = from_network_in_place(&mut &bytes[..], &mut Budget::default(), &mut place);
        assert_eq!(
            read.map_err(|error| error.to_string()),
            fresh
                .as_ref()
                .map(drop)
                .map_err(std::string::ToString::to_string)
        );
        assert_eq!(place, fresh.unwrap_or_default());
    }
    assert!(reads > 300, "{reads}");
}

#[derive(Debug, PartialEq, Deserialize)]
struct Nest(Vec<Nest>);

#[test]
fn nested_lists_with_false_counts_allocate_in_proportion_to_the_input() {
    let mut bytes = vec![9];
    for level in 0..500_i32 {
        bytes.push(9);
        bytes.extend((200_000 - 5 * (level + 1)).to_be_bytes());
    }
    bytes.resize(200_001, 0);
    let wide = Budget {
        bytes: 1 << 40,
        tags: 1 << 40,
    };
    for limit in [Budget::unlimited(), Budget::default(), wide] {
        for exact in [false, true] {
            let before = mcrs_test_alloc::process_totals();
            let (mut rest, mut budget) = (&bytes[..], limit);
            let read = if exact {
                from_network_seed(PhantomData::<Nest>, &mut rest, &mut budget)
            } else {
                from_network::<Nest>(&mut rest, &mut budget)
            };
            let allocated = mcrs_test_alloc::process_totals().bytes - before.bytes;
            assert!(read.is_err());
            assert!(allocated < 8 << 20, "{allocated} with {limit:?}");
        }
    }
}
