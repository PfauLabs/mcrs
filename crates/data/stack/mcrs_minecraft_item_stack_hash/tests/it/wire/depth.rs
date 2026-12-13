use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack_fixtures::COMPONENT_TYPES;
use mcrs_minecraft_item_stack_fixtures::IndexedNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_item_stack_wire::write_wire;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_wire::Decode;
use serde::Deserialize;

use crate::common::stack;
use crate::common::var_int;
use mcrs_minecraft_fixtures::unhex;

use super::stack::{
    STONE, assert_container_of_refused, frame_error, hash, hex, read_all, read_wire_with_length,
    saved, stone_with, wire, wire_with_length, with_one_component, with_wire_bytes,
};

#[derive(Clone, Copy, Debug)]
enum Nesting {
    Bundle,
    Container,
}

impl Nesting {
    fn component(self) -> &'static str {
        match self {
            Self::Bundle => "bundle_contents",
            Self::Container => "container",
        }
    }

    fn wire_list(self) -> Vec<u8> {
        match self {
            Self::Bundle => vec![0x01],
            Self::Container => vec![0x01, 0x01],
        }
    }

    fn saved_list(self, item: NbtCompound) -> NbtTag {
        let element = match self {
            Self::Bundle => item,
            Self::Container => {
                let mut slot = NbtCompound::new();
                slot.put("slot", NbtTag::Int(0));
                slot.put("item", NbtTag::Compound(item));
                slot
            }
        };
        NbtTag::List(vec![NbtTag::Compound(element)])
    }

    fn json_list(self, item: &str) -> String {
        match self {
            Self::Bundle => format!("[{item}]"),
            Self::Container => format!(r#"[{{"slot":0,"item":{item}}}]"#),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Readers {
    All,
    WireOnly,
}

#[derive(Clone, Copy, Debug)]
struct Component {
    kind: &'static str,
    wire: &'static str,
    saved: &'static str,
}

#[derive(Debug)]
struct Chain {
    nesting: Nesting,
    levels: usize,
    innermost: Option<Component>,
}

impl Chain {
    fn wire(&self) -> (Vec<u8>, Vec<u8>) {
        let header = with_one_component(self.nesting.component(), "");
        let list = self.nesting.wire_list();
        let stone = match self.innermost {
            Some(component) => with_one_component(component.kind, component.wire),
            None => unhex("01 01 00 00"),
        };
        let nested = [header.clone(), list.clone()]
            .concat()
            .repeat(self.levels - 1);
        let body = [list, nested, stone].concat();
        let bare = [header.clone(), body.clone()].concat();
        let prefixed = [header, var_int(body.len()), body].concat();
        (bare, prefixed)
    }

    fn innermost_patch(&self) -> String {
        self.innermost
            .map(|component| format!(r#""minecraft:{}":{}"#, component.kind, component.saved))
            .unwrap_or_default()
    }

    fn saved(&self) -> NbtCompound {
        let mut item = saved(&format!(
            r#"{{id:"minecraft:stone",components:{{{}}}}}"#,
            self.innermost_patch()
        ));
        for _ in 0..self.levels {
            let mut components = NbtCompound::new();
            components.put(
                &format!("minecraft:{}", self.nesting.component()),
                self.nesting.saved_list(item),
            );
            item = saved(r#"{id:"minecraft:stone"}"#);
            item.put("components", NbtTag::Compound(components));
        }
        item
    }

    fn json(&self) -> String {
        let mut item = format!(
            r#"{{"id":"minecraft:stone","components":{{{}}}}}"#,
            self.innermost_patch()
        );
        for _ in 0..self.levels {
            item = format!(
                r#"{{"id":"minecraft:stone","components":{{"minecraft:{}":{}}}}}"#,
                self.nesting.component(),
                self.nesting.json_list(&item)
            );
        }
        item
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Expect {
    Valid,
    TooDeep,
}

struct Row {
    chain: Chain,
    readers: Readers,
    expect: Expect,
}

fn read_json(json: &str) -> Result<ItemTemplate, SavedError> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    let compound = NbtCompound::deserialize(&mut deserializer).expect("the chain is valid JSON");
    read_saved(&compound, &IndexedNames)
}

const TEXT_WITH_LIST: Component = Component {
    kind: "custom_name",
    wire: "0a 08 0004 74657874 0001 63 09 0005 6578747261 08 00000001 0001 64 00",
    saved: r#"{"text":"c","extra":["d"]}"#,
};

const TEXT_WITH_WRAPPER: Component = Component {
    kind: "custom_name",
    wire: "0a 08 0004 74657874 0001 61 09 0005 6578747261 0a 00000002 08 0000 0001 62 00 08 0004 74657874 0001 63 01 0004 626f6c64 01 00 00",
    saved: r#"{"text":"a","extra":["b",{"text":"c","bold":true}]}"#,
};

const MAX_STACK_SIZE: Component = Component {
    kind: "max_stack_size",
    wire: "40",
    saved: "64",
};

const UNBREAKABLE: Component = Component {
    kind: "unbreakable",
    wire: "",
    saved: "{}",
};

const LORE: Component = Component {
    kind: "lore",
    wire: "00",
    saved: "[]",
};

const CUSTOM_DATA: Component = Component {
    kind: "custom_data",
    wire: "0a 0a 0001 61 00 00",
    saved: r#"{"a":{}}"#,
};

const ENTITY_DATA: Component = Component {
    kind: "entity_data",
    wire: "0b 0a 0a 0001 61 0a 0001 62 00 00 00",
    saved: "",
};

const MIXED_LIST: Component = Component {
    kind: "custom_data",
    wire: "0a 09 0001 61 0a 00000002 03 0000 000186a0 00 08 0000 0001 78 00 00",
    saved: r#"{"a":[100000,"x"]}"#,
};

fn depth_rows() -> [Row; 14] {
    let row = |nesting, levels, innermost, readers, expect| Row {
        chain: Chain {
            nesting,
            levels,
            innermost,
        },
        readers,
        expect,
    };
    [
        row(Nesting::Bundle, 170, None, Readers::All, Expect::Valid),
        row(
            Nesting::Bundle,
            170,
            Some(MAX_STACK_SIZE),
            Readers::All,
            Expect::Valid,
        ),
        row(
            Nesting::Bundle,
            170,
            Some(LORE),
            Readers::All,
            Expect::TooDeep,
        ),
        row(
            Nesting::Bundle,
            170,
            Some(UNBREAKABLE),
            Readers::All,
            Expect::TooDeep,
        ),
        row(Nesting::Bundle, 171, None, Readers::All, Expect::TooDeep),
        row(Nesting::Container, 127, None, Readers::All, Expect::Valid),
        row(
            Nesting::Container,
            127,
            Some(CUSTOM_DATA),
            Readers::All,
            Expect::Valid,
        ),
        row(Nesting::Container, 128, None, Readers::All, Expect::TooDeep),
        row(
            Nesting::Container,
            127,
            Some(ENTITY_DATA),
            Readers::WireOnly,
            Expect::TooDeep,
        ),
        row(
            Nesting::Container,
            127,
            Some(MIXED_LIST),
            Readers::All,
            Expect::TooDeep,
        ),
        row(
            Nesting::Container,
            127,
            Some(TEXT_WITH_LIST),
            Readers::All,
            Expect::Valid,
        ),
        row(
            Nesting::Container,
            127,
            Some(TEXT_WITH_WRAPPER),
            Readers::All,
            Expect::TooDeep,
        ),
        row(
            Nesting::Bundle,
            100_000,
            None,
            Readers::WireOnly,
            Expect::TooDeep,
        ),
        row(
            Nesting::Container,
            100_000,
            None,
            Readers::WireOnly,
            Expect::TooDeep,
        ),
    ]
}

#[test]
fn each_reader_refuses_a_stack_deeper_than_512_nbt_levels() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(refuse_deep_stacks)
        .expect("the thread starts")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

fn refuse_deep_stacks() {
    for Row {
        chain,
        readers,
        expect,
    } in depth_rows()
    {
        let label = format!("{chain:?}");
        let (bare, prefixed) = chain.wire();
        let from_bare = read_all(&bare, read_wire);
        let from_prefixed = read_all(&prefixed, read_wire_with_length);
        let from_frame = WireStack::decode(&mut bare.as_slice())
            .map(drop)
            .map_err(|error| frame_error(&error));
        let from_saved =
            (readers == Readers::All).then(|| read_saved(&chain.saved(), &IndexedNames));
        let from_json = (readers == Readers::All).then(|| read_json(&chain.json()));
        let frame_expect = if expect == Expect::TooDeep {
            Err(WireError::TooDeep)
        } else {
            Ok(())
        };
        assert_eq!(from_frame, frame_expect, "{label}");
        if expect == Expect::TooDeep {
            for refused in [&from_bare, &from_prefixed] {
                assert!(
                    matches!(refused, Err(WireError::TooDeep | WireError::BadShape(_))),
                    "{label} {refused:?}"
                );
            }
            for from_saved in [from_saved, from_json].into_iter().flatten() {
                assert_eq!(from_saved, Err(SavedError::TooDeep), "{label}");
            }
            continue;
        }
        let read = from_bare
            .expect("the stack is not too deep")
            .expect("the stack is not air");
        assert_eq!(from_prefixed.as_ref(), Ok(&Some(read.clone())), "{label}");
        assert_eq!(from_saved, Some(Ok(read.clone())), "{label}");
        assert_eq!(from_json, Some(Ok(read.clone())), "{label}");
        assert_eq!(hex(&wire(Some(&read))), hex(&bare), "{label}");
        assert_eq!(
            hex(&wire_with_length(Some(&read))),
            hex(&prefixed),
            "{label}"
        );
        let written = write_saved(&read, &IndexedNames).expect("the stack has a saved form");
        assert_eq!(
            read_saved(&written, &IndexedNames).as_ref(),
            Ok(&read),
            "{label}"
        );
        assert!(hash(&read).is_ok_and(|hashed| hashed.is_some()), "{label}");

        assert_container_of_refused(&bare, &label);
    }

    for bundle_levels in [0, 1] {
        let mut undecoded = stone_with_component(
            "minecraft:entity_data",
            NbtTag::Compound(nested_compound(600)),
        );
        for _ in 0..bundle_levels {
            undecoded = stone_with_component(
                "minecraft:bundle_contents",
                Nesting::Bundle.saved_list(undecoded),
            );
        }
        assert_eq!(
            read_saved(&undecoded, &IndexedNames),
            Err(SavedError::TooDeep),
            "{bundle_levels}"
        );
    }

    for (levels, expected) in [(510, None), (511, Some(SavedError::TooDeep))] {
        let mut entity_data = nested_compound(levels);
        entity_data.put("id", NbtTag::String("minecraft:pig".into()));
        let saved_stack =
            stone_with_component("minecraft:entity_data", NbtTag::Compound(entity_data));
        assert_eq!(
            read_saved(&saved_stack, &IndexedNames).err(),
            expected,
            "{levels}"
        );
    }

    let mut custom_data_bytes = WriteAdaptor::new(Vec::new());
    NbtTag::Compound(nested_compound(511))
        .serialize(&mut custom_data_bytes)
        .expect("a tag writes to a vector");
    let custom_data = with_wire_bytes(
        stack(STONE, 1),
        DataComponentType::CustomData.id().number(),
        custom_data_bytes.into_inner(),
    );
    assert_eq!(
        write_saved(&custom_data, &IndexedNames),
        Err(SavedError::TooDeep)
    );
}

fn stone_with_component(name: &str, value: NbtTag) -> NbtCompound {
    let mut components = NbtCompound::new();
    components.put(name, value);
    let mut stone = saved(r#"{id:"minecraft:stone"}"#);
    stone.put("components", NbtTag::Compound(components));
    stone
}

fn nested_compound(levels: usize) -> NbtCompound {
    let mut compound = NbtCompound::new();
    for _ in 1..levels {
        let mut outer = NbtCompound::new();
        outer.put("a", NbtTag::Compound(compound));
        compound = outer;
    }
    compound
}

fn potion_with_hidden_effects(levels: usize) -> Vec<u8> {
    let mut value = vec![0, 0, 1, 0];
    for _ in 0..levels {
        value.extend([0, 0, 0, 0, 0, 1]);
    }
    value.extend([0, 0, 0, 0, 0, 0, 0]);
    stone_with("potion_contents", &value)
}

fn consumable_with_hidden_effects(levels: usize) -> Vec<u8> {
    let mut value = vec![
        0x3f, 0xcc, 0xcc, 0xcd, 1, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1,
    ];
    for _ in 0..levels {
        value.extend([0, 0, 0, 0, 0, 1]);
    }
    value.extend([0, 0, 0, 0, 0, 0, 0x3f, 0x80, 0, 0]);
    stone_with("consumable", &value)
}

#[test]
fn stk_shp_034_a_hidden_effect_of_a_consumable_counts_toward_the_depth() {
    let names = report_names().expect("the reports load");
    let reads: Vec<Result<bool, WireError>> = [100, 1_000]
        .into_iter()
        .map(|levels| {
            let bytes = consumable_with_hidden_effects(levels);
            read_wire(&mut bytes.as_slice(), names).map(|read| read.is_some())
        })
        .collect();
    assert_eq!(reads, vec![Ok(true), Err(WireError::TooDeep)]);
}

#[test]
fn stk_shp_042_a_hidden_effect_of_a_potion_nests_to_any_depth() {
    let reads: Vec<Result<bool, WireError>> = [0, 1, 63, 64, 65, 1_000, 10_000]
        .into_iter()
        .map(|levels| {
            read_all(&potion_with_hidden_effects(levels), read_wire).map(|read| read.is_some())
        })
        .collect();
    assert_eq!(reads, vec![Ok(true); 7]);
}

fn can_break_in_its_own_predicate(levels: usize) -> Vec<u8> {
    let can_break = COMPONENT_TYPES
        .iter()
        .position(|path| *path == "can_break")
        .and_then(|id| u8::try_from(id).ok())
        .expect("can_break has a one-byte id");
    let mut value = Vec::new();
    for _ in 0..levels {
        value.extend([1, 0, 0, 0, 1, can_break]);
    }
    value.extend([1, 0, 0, 0, 0, 0]);
    value.extend(std::iter::repeat_n(0, levels));
    stone_with("can_break", &value)
}

#[test]
fn a_block_predicate_inside_its_own_component_stops_at_the_depth_limit() {
    let reads: Vec<Result<bool, WireError>> = [0, 1, 10, 10_000]
        .into_iter()
        .map(|levels| {
            read_all(&can_break_in_its_own_predicate(levels), read_wire).map(|read| read.is_some())
        })
        .collect();
    assert_eq!(
        reads,
        vec![Ok(true), Ok(true), Ok(true), Err(WireError::TooDeep)]
    );
}

#[test]
fn a_writer_measures_the_depth_past_a_component_that_only_the_wire_form_holds() {
    let wire_only = read_all(&unhex("01 01 01 00 3d 03 0b 0a00"), read_wire_with_length)
        .expect("entity data with a length prefix")
        .expect("a stone");
    let deepest = Chain {
        nesting: Nesting::Container,
        levels: 127,
        innermost: None,
    };
    let deepest = read_all(&deepest.wire().0, read_wire)
        .expect("a stack of 512 levels")
        .expect("a stone");
    let slots = [vec![2], wire(Some(&wire_only)), wire(Some(&deepest))].concat();
    let outer = with_wire_bytes(
        stack(STONE, 1),
        DataComponentType::Container.id().number(),
        slots,
    );
    assert!(matches!(
        write_wire(Some(&outer), &IndexedNames, &mut Vec::new()),
        Err(WireError::TooDeep | WireError::BadShape(_))
    ));
}
