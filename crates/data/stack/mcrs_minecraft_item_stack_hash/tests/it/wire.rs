use std::io::Cursor;
use std::num::NonZeroU8;

use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack::UndecodedValue;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures::COMPONENT_TYPES;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_item_stack_fixtures::IndexedNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_hash::HashError;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::HashedStack;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_stack_wire::WireTemplate;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_item_stack_wire::read_wire_not_empty;
use mcrs_minecraft_item_stack_wire::write_wire;
use mcrs_minecraft_item_stack_wire::write_wire_not_empty;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_nbt::NbtQuotaExceeded;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::with_nbt_budget;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_snbt::parse_tag;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_test_alloc::allocations;
use serde::Deserialize;

use crate::common::component;
use crate::common::golden_cases;
use crate::common::same_component;
use crate::common::stack;
use crate::common::unhex;
use crate::common::var_int;
use crate::common::with_damage;
use crate::common::with_enchantments;
use crate::common::with_saved;
use crate::common::with_saved_named;
use crate::common::with_unbreakable;
use crate::common::without;
use mcrs_minecraft_item_stack_fixtures::same;

const NO_PROTOTYPES: &[Prototype] = &[];
const AIR: u16 = 0;
const STONE: u16 = 1;

struct ItemsOnly;

impl NameLookup for ItemsOnly {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        (table == NameTable::Item).then(|| IndexedNames.id(table, name))?
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        (table == NameTable::Item).then(|| IndexedNames.name(table, id))?
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn wire(stack: Option<&ItemTemplate>) -> Vec<u8> {
    let mut output = Vec::new();
    write_wire(stack, &IndexedNames, &mut output).expect("the test stack has a wire form");
    output
}

fn wire_with_length(stack: Option<&ItemTemplate>) -> Vec<u8> {
    WireStackWithLength::write(stack, &IndexedNames)
        .expect("the test stack has a wire form")
        .bytes()
        .to_vec()
}

fn read_wire_with_length(
    input: &mut &[u8],
    names: &IndexedNames,
) -> Result<Option<ItemTemplate>, WireError> {
    WireStackWithLength::decode(input)
        .map_err(|error| frame_error(&error))?
        .read(names)
}

fn frame_error(error: &mcrs_minecraft_wire::Error) -> WireError {
    match error.kind() {
        ErrorKind::Other(other) => other
            .downcast_ref::<WireError>()
            .expect("the frame gives a wire error")
            .clone(),
        kind => {
            assert!(
                matches!(kind, ErrorKind::UnexpectedEnd),
                "the frame gives {kind:?}"
            );
            WireError::UnexpectedEnd
        }
    }
}

fn read_all<T>(
    bytes: &[u8],
    read: impl Fn(&mut &[u8], &IndexedNames) -> Result<T, WireError>,
) -> Result<T, WireError> {
    let mut input = bytes;
    let value = read(&mut input, &IndexedNames)?;
    assert!(input.is_empty(), "{} bytes are left", input.len());
    Ok(value)
}

fn modifiers(template: ItemTemplate) -> ItemTemplate {
    let saved = parse_tag(
        r#"[{type:"minecraft:attack_damage",id:"minecraft:base",amount:6.0d,operation:"add_value",slot:"mainhand",display:{type:"hidden"}}]"#,
    )
    .expect("the test input is valid SNBT");
    with_saved_named(
        template,
        DataComponentType::AttributeModifiers,
        &saved,
        &IndexedNames,
    )
}

fn tooltip(template: ItemTemplate) -> ItemTemplate {
    let saved = parse_tag(
        r#"{hide_tooltip:1b,hidden_components:["minecraft:damage","minecraft:max_stack_size"]}"#,
    )
    .expect("the test input is valid SNBT");
    with_saved_named(
        template,
        DataComponentType::TooltipDisplay,
        &saved,
        &IndexedNames,
    )
}

fn one_entry_cases() -> Vec<(&'static str, ItemTemplate, &'static str, &'static str)> {
    let stone = || stack(STONE, 1);
    vec![
        (
            "max_stack_size",
            with_saved(stone(), DataComponentType::MaxStackSize, &NbtTag::Int(16)),
            "01",
            "10",
        ),
        (
            "max_damage",
            with_saved(stone(), DataComponentType::MaxDamage, &NbtTag::Int(1561)),
            "02",
            "990c",
        ),
        ("damage", with_damage(stone(), 7), "03", "07"),
        ("unbreakable", with_unbreakable(stone()), "04", ""),
        (
            "item_model",
            with_saved(
                stone(),
                DataComponentType::ItemModel,
                &NbtTag::String("minecraft:stone".into()),
            ),
            "0a",
            "0f 6d696e6563726166743a73746f6e65",
        ),
        (
            "rarity",
            with_saved(
                stone(),
                DataComponentType::Rarity,
                &NbtTag::String("epic".into()),
            ),
            "0c",
            "03",
        ),
        (
            "enchantments",
            with_enchantments(stone(), &[(33, 5), (40, 255)]),
            "0d",
            "02 21 05 28 ff01",
        ),
        (
            "attribute_modifiers",
            modifiers(stone()),
            "10",
            "01 00 0e 6d696e6563726166743a62617365 4018000000000000 00 01 01",
        ),
        ("tooltip_display", tooltip(stone()), "12", "01 02 03 01"),
        (
            "repair_cost",
            with_saved(stone(), DataComponentType::RepairCost, &NbtTag::Int(3)),
            "13",
            "03",
        ),
        (
            "food",
            read_component("food", unhex("04 3fe66667 01")),
            "17",
            "04 3fe66667 01",
        ),
        (
            "tool",
            read_component(
                "tool",
                unhex(
                    "02 00 1a 6d696e6563726166743a6d696e6561626c652f7069636b617865 01 41000000 01 01
                     03 00 01 00 00 40200000 00 00",
                ),
            ),
            "1c",
            "02 00 1a 6d696e6563726166743a6d696e6561626c652f7069636b617865 01 41000000 01 01
             03 00 01 00 00 40200000 00 00",
        ),
        (
            "map_decorations",
            read_component("map_decorations", unhex("0a 00")),
            "31",
            "0a 00",
        ),
    ]
}

#[test]
fn each_decoded_type_writes_the_bytes_of_the_specification_and_reads_back() {
    for (name, stack, type_id, component) in one_entry_cases() {
        let component = unhex(component);
        let bare = [unhex("01 01 01 00"), unhex(type_id), component.clone()].concat();
        let length = u8::try_from(component.len()).expect("the test components are short");
        let prefixed = [
            unhex("01 01 01 00"),
            unhex(type_id),
            vec![length],
            component,
        ]
        .concat();

        assert_eq!(hex(&wire(Some(&stack))), hex(&bare), "{name}");
        assert_eq!(
            hex(&wire_with_length(Some(&stack))),
            hex(&prefixed),
            "{name}"
        );
        assert_eq!(
            read_all(&bare, read_wire),
            Ok(Some(stack.clone())),
            "{name}"
        );
        assert_eq!(
            read_all(&bare, read_wire_not_empty).as_ref(),
            Ok(&stack),
            "{name}"
        );
        assert_eq!(
            read_all(&prefixed, read_wire_with_length),
            Ok(Some(stack)),
            "{name}"
        );
    }
}

#[test]
fn removals_follow_the_values_and_the_empty_stack_is_one_byte() {
    let stack = without(
        without(
            with_damage(stack(STONE, 2), 7),
            DataComponentType::RepairCost,
        ),
        DataComponentType::MaxStackSize,
    );
    let bare = unhex("02 01 01 02 03 07 01 13");
    let prefixed = unhex("02 01 01 02 03 01 07 01 13");
    assert_eq!(hex(&wire(Some(&stack))), hex(&bare));
    assert_eq!(hex(&wire_with_length(Some(&stack))), hex(&prefixed));
    assert_eq!(read_all(&bare, read_wire), Ok(Some(stack.clone())));
    assert_eq!(
        read_all(&prefixed, read_wire_with_length),
        Ok(Some(stack.clone()))
    );
    let other_order = unhex("02 01 01 02 03 07 13 01");
    let other_order_prefixed = unhex("02 01 01 02 03 01 07 13 01");
    assert_eq!(read_all(&other_order, read_wire), Ok(Some(stack.clone())));
    assert_eq!(
        read_all(&other_order_prefixed, read_wire_with_length),
        Ok(Some(stack))
    );

    assert_eq!(wire(None), [0]);
    assert_eq!(wire_with_length(None), [0]);
    assert_eq!(wire(Some(&self::stack(AIR, 1))), [0]);
    assert_eq!(read_all(&[0], read_wire), Ok(None));
    assert_eq!(read_all(&[0], read_wire_with_length), Ok(None));
    assert_eq!(read_all(&unhex("01 00 01 00 03 07"), read_wire), Ok(None));

    let air_with_patch = unhex("01 00 01 00 03 07");
    let mut input = air_with_patch.as_slice();
    assert_eq!(
        read_wire_not_empty(&mut input, &IndexedNames),
        Err(WireError::EmptyStack)
    );
    assert!(
        input.is_empty(),
        "the reader reads the patch before the error"
    );
}

#[test]
fn a_repeated_enchantment_on_the_wire_keeps_the_last_level() {
    type Read = fn(&mut &[u8], &IndexedNames) -> Result<Option<ItemTemplate>, WireError>;
    let cases: [(&str, Read); 2] = [
        ("01 01 01 00 0d 02 21 01 21 03", read_wire),
        ("01 01 01 00 0d 05 02 21 01 21 03", read_wire_with_length),
    ];
    let single = ItemStack::normalize(
        with_enchantments(stack(STONE, 1), &[(33, 3)]),
        NO_PROTOTYPES,
    );
    let reordered = ItemStack::normalize(
        with_enchantments(stack(STONE, 1), &[(40, 2), (33, 3)]),
        NO_PROTOTYPES,
    );
    let swapped = ItemStack::normalize(
        with_enchantments(stack(STONE, 1), &[(33, 3), (40, 2)]),
        NO_PROTOTYPES,
    );
    let single_view = StackWithTable::new(&single, NO_PROTOTYPES);
    let single_held: Enchantments<'_> = Holds::get(&single_view).expect("an enchantments value");
    for (bytes, read) in cases {
        let template = read_all(&unhex(bytes), read)
            .expect("the repeated id reads")
            .expect("a stone");
        let stack = ItemStack::normalize(template, NO_PROTOTYPES);
        let view = StackWithTable::new(&stack, NO_PROTOTYPES);
        let held: Enchantments<'_> = Holds::get(&view).expect("an enchantments value");
        let sharpness = Id::checked(33, 1 << 16).expect("an id in range");
        assert_eq!(held.level(sharpness), NonZeroU8::new(3), "{bytes}");
        assert!(
            same_value(&view, &single_view),
            "{bytes}: equal to the single entry"
        );
        assert_eq!(held.iter().count(), single_held.iter().count(), "{bytes}");
    }
    let reordered_view = StackWithTable::new(&reordered, NO_PROTOTYPES);
    let swapped_view = StackWithTable::new(&swapped, NO_PROTOTYPES);
    assert!(
        same_value(&reordered_view, &swapped_view),
        "equality ignores the order of the entries"
    );
}

fn same_value(
    left: &StackWithTable<'_, [Prototype]>,
    right: &StackWithTable<'_, [Prototype]>,
) -> bool {
    let left: Option<Raw<'_>> = Holds::get(left);
    let right: Option<Raw<'_>> = Holds::get(right);
    left.zip(right)
        .is_some_and(|(left, right)| ValueView::same(left.0, right.0))
}

struct Raw<'a>(ValueRef<'a>);

impl<'a> Typed<'a> for Raw<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Enchantments.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        Some(Self(value))
    }
}

#[test]
fn the_count_of_each_wire_form_follows_the_table_of_the_count_rules() {
    let empty = Err(WireError::EmptyStack);
    let over = Err(WireError::CountOutOfRange);
    let cases: [(&str, i32, Result<Option<u8>, WireError>); 8] = [
        ("00", 0, Ok(None)),
        ("ffffffff0f", -1, Ok(None)),
        ("01", 1, Ok(Some(1))),
        ("63", 99, Ok(Some(99))),
        ("64", 100, over.clone()),
        ("ff01", 255, over.clone()),
        ("8002", 256, over.clone()),
        ("ffffffff07", i32::MAX, over),
    ];
    for (count, raw, expected) in cases {
        let bytes = [unhex(count), unhex("01 00 00")].concat();
        let mut input = bytes.as_slice();
        let frame = WireStack::decode(&mut input).expect("a count does not change the bounds");
        let end = if raw > 0 {
            bytes.len()
        } else {
            count.len() / 2
        };
        assert_eq!(frame.bytes(), &bytes[..end], "{count}");
        assert_eq!(frame.count(), raw, "{count}");
        let count_of = |stack: Option<ItemTemplate>| stack.map(|stack| stack.count.get());
        assert_eq!(frame.read(&IndexedNames).map(count_of), expected, "{count}");
        let mut input = bytes.as_slice();
        assert_eq!(
            read_wire(&mut input, &IndexedNames).map(count_of),
            expected,
            "{count}"
        );
        let mut input = bytes.as_slice();
        let read = read_wire_with_length(&mut input, &IndexedNames).map(count_of);
        assert_eq!(read, expected, "{count}");
        let mut input = bytes.as_slice();
        let not_empty =
            read_wire_not_empty(&mut input, &IndexedNames).map(|stack| Some(stack.count.get()));
        let expected = expected.and_then(|count| count.map(Some).ok_or(WireError::EmptyStack));
        assert_eq!(not_empty, expected, "{count}");
    }

    let mut output = vec![0xaa];
    assert_eq!(
        write_wire_not_empty(&stack(AIR, 1), &IndexedNames, &mut output),
        empty
    );

    let written =
        WireStack::write(Some(&stack(STONE, 7)), &IndexedNames).expect("stone has a name");
    assert_eq!(written.bytes(), unhex("07 01 00 00"));
    assert_eq!(written.count(), 7);
    assert_eq!(
        written
            .read_not_empty(&IndexedNames)
            .map(|stack| stack.count.get()),
        Ok(7)
    );
    let air = WireStack::write(Some(&stack(AIR, 1)), &IndexedNames).expect("air has a name");
    assert_eq!(air, WireStack::EMPTY);
}

#[test]
fn the_count_of_an_item_template_in_the_wire_form_is_1_to_99() {
    let bad = Err(WireError::BadShape(component(
        DataComponentType::BundleContents,
    )));
    let cases: [(&str, Result<(), WireError>); 8] = [
        ("00", bad.clone()),
        ("ffffffff0f", bad.clone()),
        ("01", Ok(())),
        ("63", Ok(())),
        ("64", bad.clone()),
        ("ff01", bad.clone()),
        ("8002", bad.clone()),
        ("ffffffff07", bad),
    ];
    for (count, expected) in cases {
        let value = [unhex("01 01"), unhex(count), unhex("00 00")].concat();
        let bytes = stone_with("bundle_contents", &value);
        let read = read_all(&bytes, read_wire).map(|stack| {
            assert!(stack.is_some(), "a stone");
        });
        assert_eq!(read, expected, "{count}");
    }
}

#[test]
fn an_item_template_on_the_wire_is_the_item_then_the_count_then_the_patch() {
    let written = WireTemplate::write(&stack(STONE, 7), &IndexedNames).expect("stone has a name");
    assert_eq!(written.bytes(), unhex("01 07 00 00"));
    assert_eq!(
        WireTemplate::write(&stack(AIR, 1), &IndexedNames),
        Err(WireError::EmptyStack)
    );
    let read = |bytes: &str| -> Result<u8, WireError> {
        let bytes = unhex(bytes);
        let mut input = bytes.as_slice();
        let template = WireTemplate::decode(&mut input).map_err(|error| frame_error(&error))?;
        assert!(input.is_empty(), "{} bytes are left", input.len());
        template
            .read(&IndexedNames)
            .map(|template| template.count.get())
    };
    let cases: [(&str, Result<u8, WireError>); 6] = [
        ("01 07 00 00", Ok(7)),
        ("01 63 00 00", Ok(99)),
        ("01 00 00 00", Err(WireError::CountOutOfRange)),
        ("01 64 00 00", Err(WireError::CountOutOfRange)),
        ("01 ffffffff0f 00 00", Err(WireError::CountOutOfRange)),
        ("00 01 00 00", Err(WireError::EmptyStack)),
    ];
    for (bytes, expected) in cases {
        assert_eq!(read(bytes), expected, "{bytes}");
    }
}

fn saved(snbt: &str) -> NbtCompound {
    parse_compound(snbt).expect("the test input is valid SNBT")
}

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

type Read = fn(&mut &[u8], &IndexedNames) -> Result<Option<ItemTemplate>, WireError>;

fn error_reads() -> [(&'static str, Read, WireError); 16] {
    let bare: Read = read_wire;
    let prefixed: Read = read_wire_with_length;
    [
        ("01", bare, WireError::UnexpectedEnd),
        ("01 01 ffffffff0f 00", bare, WireError::Malformed),
        ("01 e807 00 00", bare, WireError::UnknownItem(1000)),
        ("01 01 01 00 7a", bare, WireError::UnknownComponentType(122)),
        (
            "01 01 01 00 3c 0a00",
            bare,
            WireError::BadShape(ComponentType(60)),
        ),
        (
            "01 01 01 00 2b 05",
            bare,
            WireError::UnknownWireEntry {
                component: ComponentType(43),
                table: NameTable::BlockTransformer,
            },
        ),
        (
            "01 01 01 00 06 63",
            bare,
            WireError::BadShape(component(DataComponentType::CustomName)),
        ),
        (
            "01 01 02 00 03 07 03 08",
            bare,
            WireError::RepeatedComponentType(ComponentType(3)),
        ),
        (
            "01 01 01 00 03 02 07 00",
            prefixed,
            WireError::BadLength(ComponentType(3)),
        ),
        (
            "01 01 01 00 0c 04",
            bare,
            WireError::BadShape(component(DataComponentType::Rarity)),
        ),
        (
            "01 01 01 00 0d 01 21 00",
            bare,
            WireError::BadShape(component(DataComponentType::Enchantments)),
        ),
        (
            "01 01 01 00 35 01 01 00 00 00",
            bare,
            WireError::UnknownWireEntry {
                component: component(DataComponentType::PotionContents),
                table: NameTable::Potion,
            },
        ),
        (
            "01 01 01 00 37 01 03 05",
            bare,
            WireError::UnknownWireEntry {
                component: component(DataComponentType::SuspiciousStewEffects),
                table: NameTable::MobEffect,
            },
        ),
        (
            "01 01 01 00 0d 03 01 09 01",
            prefixed,
            WireError::UnknownWireEntry {
                component: component(DataComponentType::Enchantments),
                table: NameTable::Enchantment,
            },
        ),
        (
            "01 01 01 00 47 8002 00",
            bare,
            WireError::BadShape(component(DataComponentType::Fireworks)),
        ),
        (
            "01 01 01 00 6d 00",
            bare,
            WireError::BadShape(component(DataComponentType::PaintingVariant)),
        ),
    ]
}

#[test]
fn each_error_names_the_rule_that_the_input_breaks() {
    for (bytes, read, expected) in error_reads() {
        let bytes = unhex(bytes);
        assert_eq!(
            read(&mut bytes.as_slice(), &IndexedNames),
            Err(expected.clone()),
            "{expected:?}"
        );
    }

    let mut entity_data = WriteAdaptor::new(Vec::new());
    NbtTag::Compound(saved("{x:1}"))
        .serialize(&mut entity_data)
        .expect("the compound has a network form");
    let saved_only = stack(STONE, 1).with_entry(PatchEntry::Unknown(UndecodedValue {
        name: ResourceLocationBuf::read("minecraft:entity_data").expect("an identifier"),
        bytes: entity_data.into_inner().into_boxed_slice(),
    }));
    let writes: [(ItemTemplate, WireError); 2] = [
        (stack(999, 1), WireError::UnnamedId(NameTable::Item)),
        (saved_only, WireError::SavedValueOnly),
    ];
    for (stack, expected) in writes {
        let written = write_wire(Some(&stack), &IndexedNames, &mut Vec::new());
        assert_eq!(written, Err(expected.clone()), "{expected:?}");
    }
    let repaired = with_saved(
        stack(STONE, 1),
        DataComponentType::RepairCost,
        &NbtTag::Int(1),
    );
    assert_eq!(
        write_wire(Some(&repaired), &ItemsOnly, &mut Vec::new()),
        Ok(())
    );

    let wire_only = read_all(
        &unhex("01 01 01 00 42 10 00 00 03 61 3a 62 00 08 00 01 61 41 20 00 00 01"),
        read_wire_with_length,
    )
    .expect("an inline jukebox song with a length prefix")
    .expect("a stone");
    assert_eq!(
        write_saved(&wire_only, &IndexedNames),
        Err(SavedError::WireValueOnly(ComponentType(66)))
    );
}

#[derive(Deserialize)]
struct PlainGolden {
    values: Vec<PlainValue>,
}

#[derive(Deserialize)]
struct PlainValue {
    kind: String,
    nbt: Option<String>,
    wire: Option<String>,
}

const DECODED_PLAIN: [&str; 32] = [
    "max_stack_size",
    "max_damage",
    "damage",
    "unbreakable",
    "repair_cost",
    "rarity",
    "attack_animation",
    "interact_animation",
    "map_id",
    "map_decorations",
    "profile",
    "dyed_color",
    "custom_model_data",
    "enchantment_glint_override",
    "block_state",
    "lodestone_tracker",
    "trim",
    "potion_contents",
    "custom_data",
    "suspicious_stew_effects",
    "ominous_bottle_amplifier",
    "instrument",
    "charged_projectiles",
    "bundle_contents",
    "firework_explosion",
    "fireworks",
    "banner_patterns",
    "container",
    "bees",
    "container_loot",
    "stored_enchantments",
    "painting/variant",
];

fn block_state_entries(bytes: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let (count, mut rest) = bytes.split_first().expect("a block state has a count");
    let mut take = || {
        let (length, tail) = rest.split_first().expect("a string has a length");
        let (text, tail) = tail.split_at(usize::from(*length));
        rest = tail;
        text.to_vec()
    };
    let mut entries: Vec<(Vec<u8>, Vec<u8>)> = (0..*count).map(|_| (take(), take())).collect();
    assert!(
        rest.is_empty(),
        "the block state has no bytes after its entries"
    );
    entries.sort();
    entries
}

fn assert_same_component(kind: &str, written: &[u8], expected: &[u8], header: usize) {
    if kind == "block_state" {
        assert_eq!(hex(&written[..header]), hex(&expected[..header]), "{kind}");
        assert_eq!(
            block_state_entries(&written[header..]),
            block_state_entries(&expected[header..]),
            "{kind}"
        );
        return;
    }
    if !["map_decorations", "container_loot"].contains(&kind) {
        assert_eq!(hex(written), hex(expected), "{kind}");
        return;
    }
    let tree = |bytes: &[u8]| {
        let mut reader = NbtReadHelper::new(Cursor::new(bytes));
        let tag = NbtTag::deserialize(&mut reader).expect("the component is one NBT value");
        assert_eq!(
            reader.position().expect("a cursor knows its position"),
            u64::try_from(bytes.len()).expect("a buffer length fits in 64 bits"),
            "{kind}: the component has no bytes after its NBT value"
        );
        tag
    };
    let (written_header, written_tree) = written.split_at(header);
    let (expected_header, expected_tree) = expected.split_at(header);
    assert_eq!(hex(written_header), hex(expected_header), "{kind}");
    assert_eq!(written_tree.len(), expected_tree.len(), "{kind}");
    assert!(
        same(&tree(written_tree), &tree(expected_tree)),
        "{kind}: wrote {}, expected {}",
        hex(written_tree),
        hex(expected_tree)
    );
}

#[test]
fn the_wire_components_that_the_game_wrote_read_to_the_saved_value_and_write_back() {
    let golden: PlainGolden =
        serde_json::from_str(&fixture("item_plain").text()).expect("the golden is JSON");
    let mut decoded = 0;
    let mut kept = 0;
    for value in &golden.values {
        let Some(type_id) = COMPONENT_TYPES.iter().position(|path| *path == value.kind) else {
            continue;
        };
        let (Some(nbt), Some(component)) = (&value.nbt, &value.wire) else {
            continue;
        };
        let type_id = u8::try_from(type_id).expect("the type ids are below 128");
        let component = unhex(component);
        let header = [unhex("01 01 01 00"), vec![type_id]].concat();
        let length = var_int(component.len());
        let prefixed = [header.clone(), length.clone(), component.clone()].concat();
        let bare = [header.clone(), component].concat();
        if !DECODED_PLAIN.contains(&value.kind.as_str()) {
            let names = report_names().expect("the reports load");
            let read = WireStackWithLength::decode(&mut prefixed.as_slice())
                .map_err(|error| frame_error(&error))
                .and_then(|stack| stack.read(names))
                .expect("the game wrote it");
            let written = WireStackWithLength::write(read.as_ref(), names)
                .expect("a stack that reads writes");
            assert_same_component(
                &value.kind,
                written.bytes(),
                &prefixed,
                header.len() + length.len(),
            );
            let mut input = bare.as_slice();
            let from_bare = read_wire(&mut input, names);
            assert_eq!(
                (from_bare, input.len()),
                (Ok(read.clone()), 0),
                "{}",
                value.kind
            );
            let mut written = Vec::new();
            write_wire(read.as_ref(), names, &mut written).expect("a stack that reads writes");
            assert_same_component(&value.kind, &written, &bare, header.len());
            kept += 1;
            continue;
        }
        let read = read_all(&prefixed, read_wire_with_length).expect("the game wrote it");
        assert_same_component(
            &value.kind,
            &wire_with_length(read.as_ref()),
            &prefixed,
            header.len() + length.len(),
        );

        let tag = NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(unhex(nbt))))
            .expect("the golden holds one NBT value");
        let mut patch = NbtCompound::new();
        patch.put(&format!("minecraft:{}", value.kind), tag);
        let mut saved = saved(r#"{id:"minecraft:stone"}"#);
        saved.put("components", NbtTag::Compound(patch));
        let from_saved =
            read_saved(&saved, &IndexedNames).expect("the game saved a valid component");
        if value.kind == "lodestone_tracker" && read != Some(from_saved.clone()) {
            assert_same_component(&value.kind, &wire(Some(&from_saved)), &bare, header.len());
            decoded += 1;
            continue;
        }
        if value.kind == "block_state" {
            assert_same_component(&value.kind, &wire(Some(&from_saved)), &bare, header.len());
            decoded += 1;
            continue;
        }
        if value.kind == "profile" {
            let from_bare = read_all(&bare, read_wire).expect("the game wrote it");
            assert!(
                [read.as_ref(), from_bare.as_ref()]
                    .into_iter()
                    .all(|held| held.is_some_and(|held| same_component(held, &from_saved))),
                "profile"
            );
            assert_same_component(&value.kind, &wire(read.as_ref()), &bare, header.len());
            decoded += 1;
            continue;
        }
        assert_eq!(
            read_all(&bare, read_wire),
            Ok(Some(from_saved.clone())),
            "{}",
            value.kind
        );
        assert_eq!(read, Some(from_saved), "{}", value.kind);
        assert_same_component(&value.kind, &wire(read.as_ref()), &bare, header.len());
        decoded += 1;
    }
    assert_eq!((decoded, kept), (113, 73));
}

#[derive(Deserialize)]
struct DecodeGolden {
    decodes: Vec<PlainDecode>,
    decode_errors: Vec<PlainDecodeError>,
}

#[derive(Deserialize)]
struct PlainDecode {
    kind: String,
    wire: String,
    json: String,
}

#[derive(Deserialize)]
struct PlainDecodeError {
    kind: String,
    wire: String,
}

fn with_one_component(kind: &str, component: &str) -> Vec<u8> {
    let type_id = COMPONENT_TYPES
        .iter()
        .position(|path| *path == kind)
        .expect("the kind has a type id");
    let type_id = u8::try_from(type_id).expect("the type ids are below 128");
    [unhex("01 01 01 00"), vec![type_id], unhex(component)].concat()
}

const STORED_ENCHANTMENTS_KIND: &str = "stored_enchantments";

const PAINTING_KIND: &str = "painting/variant";

const SHAPED_KINDS: [(&str, DataComponentType); 6] = [
    ("bees", DataComponentType::Bees),
    ("charged_projectiles", DataComponentType::ChargedProjectiles),
    ("bundle_contents", DataComponentType::BundleContents),
    ("profile", DataComponentType::Profile),
    ("container", DataComponentType::Container),
    ("fireworks", DataComponentType::Fireworks),
];

fn shaped_kind(kind: &str) -> Option<DataComponentType> {
    SHAPED_KINDS
        .iter()
        .find(|(path, _)| *path == kind)
        .map(|(_, key)| *key)
}

#[test]
fn a_container_drops_the_empty_slots_at_its_end() {
    let cases = [
        ("02 01 8808 01 00 00 00", "01 01 8808 01 00 00"),
        (
            "02 01 8808 01 00 00 01 8808 01 00 00",
            "02 01 8808 01 00 00 01 8808 01 00 00",
        ),
        ("03 00 01 8808 01 00 00 00", "02 00 01 8808 01 00 00"),
        ("02 00 00", "00"),
    ];
    for (input, expected) in cases {
        let read = read_all(&with_one_component("container", input), read_wire)
            .expect("a valid container")
            .expect("a stone");
        assert_eq!(
            hex(&wire(Some(&read))),
            hex(&with_one_component("container", expected)),
            "{input}"
        );
    }
}

#[test]
fn the_own_wire_forms_that_the_game_decoded_read_to_its_saved_form_and_write_back() {
    let golden: DecodeGolden =
        serde_json::from_str(&fixture("item_plain").text()).expect("the golden is JSON");

    let mut decoded = 0;
    for case in &golden.decodes {
        if shaped_kind(&case.kind).is_none()
            && case.kind != STORED_ENCHANTMENTS_KIND
            && case.kind != PAINTING_KIND
        {
            continue;
        }
        let bare = with_one_component(&case.kind, &case.wire);
        let read = read_all(&bare, read_wire)
            .expect("the game decoded it")
            .expect("a stone");
        let from_json = read_saved(
            &saved(&format!(
                r#"{{id:"minecraft:stone",components:{{"minecraft:{}":{}}}}}"#,
                case.kind, case.json
            )),
            &IndexedNames,
        )
        .expect("the game wrote a valid saved form");
        let written_back = if read == from_json {
            wire(Some(&from_json))
        } else {
            bare
        };
        assert_eq!(hex(&wire(Some(&read))), hex(&written_back), "{}", case.wire);
        let written = write_saved(&read, &IndexedNames).expect("the component has a saved form");
        assert_eq!(
            read_saved(&written, &IndexedNames),
            Ok(from_json),
            "{}",
            case.wire
        );
        decoded += 1;
    }
    assert_eq!(decoded, 7);

    let mut rejected = 0;
    for case in &golden.decode_errors {
        if case.kind == STORED_ENCHANTMENTS_KIND {
            let bare = with_one_component(&case.kind, &case.wire);
            assert_eq!(
                read_all(&bare, read_wire),
                Err(WireError::UnknownWireEntry {
                    component: component(DataComponentType::StoredEnchantments),
                    table: NameTable::Enchantment,
                }),
                "{}",
                case.wire
            );
            rejected += 1;
            continue;
        }
        if case.kind == PAINTING_KIND {
            let bare = with_one_component(&case.kind, &case.wire);
            assert_eq!(
                read_all(&bare, read_wire),
                Err(WireError::UnknownWireEntry {
                    component: component(DataComponentType::PaintingVariant),
                    table: NameTable::PaintingVariant,
                }),
                "{}",
                case.wire
            );
            rejected += 1;
            continue;
        }
        if let Some(shaped) = shaped_kind(&case.kind) {
            let bare = with_one_component(&case.kind, &case.wire);
            assert_eq!(
                read_all(&bare, read_wire),
                Err(WireError::BadShape(component(shaped))),
                "{}",
                case.wire
            );
            rejected += 1;
            continue;
        }
    }
    assert_eq!(rejected, 8);
}

#[test]
fn the_equippable_components_that_the_game_wrote_read_and_write_back_in_the_saved_and_the_wire_form()
 {
    let golden = fixture("item_registry_refs").text();
    let mut is_equippable = false;
    let mut nbt: Option<NbtTag> = None;
    let mut checked = 0;
    for line in golden.lines() {
        if let Some(sample) = line.strip_prefix("sample minecraft:") {
            is_equippable = sample.starts_with("equippable ");
            nbt = None;
        } else if !is_equippable {
            continue;
        } else if let Some(bytes) = line.strip_prefix("  nbt ") {
            let bytes = unhex(bytes);
            nbt = Some(
                NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(bytes)))
                    .expect("the golden holds one NBT value"),
            );
        } else if let Some(component) = line.strip_prefix("  wire ") {
            let nbt = nbt
                .take()
                .expect("the sample has its NBT before its wire form");
            let bare = with_one_component("equippable", component);
            let read = read_all(&bare, read_wire).expect("the game wrote it");
            assert_eq!(hex(&wire(read.as_ref())), hex(&bare), "{component}");

            let mut patch = NbtCompound::new();
            patch.put("minecraft:equippable", nbt);
            let mut stone = saved(r#"{id:"minecraft:stone"}"#);
            stone.put("components", NbtTag::Compound(patch.clone()));
            let from_saved =
                read_saved(&stone, &IndexedNames).expect("the game saved a valid component");
            assert_eq!(read, Some(from_saved.clone()), "{component}");

            let written =
                write_saved(&from_saved, &IndexedNames).expect("the component has a saved form");
            assert!(
                written
                    .get("components")
                    .is_some_and(|written| same(written, &NbtTag::Compound(patch))),
                "{component}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 5);
}

#[test]
fn the_frame_ends_each_recorded_stack_where_the_typed_read_ends_it() {
    for golden in golden_cases(GoldenSet::All) {
        let bytes = [with_one_component(golden.kind, &golden.wire), vec![0xff]].concat();
        let mut framed = bytes.as_slice();
        let frame = WireStack::decode(&mut framed).map_err(|error| frame_error(&error));
        assert!(frame.is_ok(), "{}: {frame:?}", golden.case);
        let mut typed = bytes.as_slice();
        let read = read_wire(&mut typed, &IndexedNames);
        assert!(read.is_ok(), "{}: {read:?}", golden.case);
        assert_eq!(framed, [0xff], "{}", golden.case);
        assert_eq!(typed, [0xff], "{}", golden.case);
    }
}

#[test]
fn the_records_and_holders_that_the_game_wrote_read_and_write_back_in_the_saved_and_the_wire_form()
{
    for golden in golden_cases(GoldenSet::Changed) {
        let case = golden.case;
        let kind = golden.kind;
        let nbt = NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(unhex(&golden.nbt))))
            .expect("the golden holds one NBT value");
        let bare = with_one_component(kind, &golden.wire);
        let read = read_all(&bare, read_wire).expect("the game wrote it");
        assert_eq!(hex(&wire(read.as_ref())), hex(&bare), "{case}");

        let mut patch = NbtCompound::new();
        patch.put(&format!("minecraft:{kind}"), nbt);
        let mut stone = saved(r#"{id:"minecraft:stone"}"#);
        stone.put("components", NbtTag::Compound(patch.clone()));
        let from_saved =
            read_saved(&stone, &IndexedNames).expect("the game saved a valid component");
        assert_eq!(read, Some(from_saved.clone()), "{case}");

        let written =
            write_saved(&from_saved, &IndexedNames).expect("the component has a saved form");
        assert!(
            written
                .get("components")
                .is_some_and(|written| same(written, &NbtTag::Compound(patch))),
            "{case}"
        );
    }
}

#[test]
fn a_partial_profile_with_a_name_and_a_uuid_differs_from_the_full_profile_it_saves_as() {
    let partial = read_all(
        &with_one_component(
            "profile",
            "00 01 05 5374657665 01 00000001 00000002 00000003 00000004 00 00 00 00 00",
        ),
        read_wire,
    )
    .expect("the stack is valid")
    .expect("a stone");
    let full = read_saved(
        &saved(r#"{id:"minecraft:stone",components:{"minecraft:profile":{id:[I;1,2,3,4],name:"Steve"}}}"#),
        &IndexedNames,
    )
    .expect("the profile is valid");

    assert_ne!(partial, full);
    let written = write_saved(&partial, &IndexedNames).expect("the profile has a saved form");
    assert_eq!(read_saved(&written, &IndexedNames), Ok(full));
}

#[derive(Clone, Copy)]
enum Form {
    Bare,
    LengthPrefixed,
}

#[test]
fn the_stacks_of_the_inventory_packets_read_and_write_back() {
    let golden = fixture("inventory_packets").text();
    let packet = |name: &str| -> Vec<u8> {
        let line = golden
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
            .expect("the golden has the packet");
        unhex(line)
    };
    let packets: [(&str, usize, usize, Form); 8] = [
        ("container_set_slot", 4, 1, Form::Bare),
        ("container_set_slot_empty", 4, 1, Form::Bare),
        ("container_set_content", 3, 47, Form::Bare),
        ("container_set_content_chest", 3, 64, Form::Bare),
        ("set_cursor_item", 0, 1, Form::Bare),
        ("set_player_inventory", 1, 1, Form::Bare),
        ("set_creative_mode_slot", 2, 1, Form::LengthPrefixed),
        ("set_creative_mode_slot_empty", 2, 1, Form::LengthPrefixed),
    ];
    let mut decoded = 0;
    for (name, header, stacks, form) in packets {
        let bytes = packet(name);
        let mut input = bytes.get(header..).expect("the packet has its header");
        for _ in 0..stacks {
            let before = input;
            let read = match form {
                Form::Bare => read_wire(&mut input, &IndexedNames),
                Form::LengthPrefixed => read_wire_with_length(&mut input, &IndexedNames),
            };
            let stack = read.unwrap_or_else(|error| panic!("{name}: {error}"));
            let consumed = before.len() - input.len();
            let (written, reread) = match form {
                Form::Bare => {
                    let written = wire(stack.as_ref());
                    let reread = read_all(&written, read_wire);
                    (written, reread)
                }
                Form::LengthPrefixed => {
                    let written = wire_with_length(stack.as_ref());
                    let reread = read_all(&written, read_wire_with_length);
                    (written, reread)
                }
            };
            let named = stack.as_ref().is_some_and(|stack| {
                stack.patch().iter().any(|entry| {
                    matches!(entry, PatchEntry::Value(value)
                        if value.component() == component(DataComponentType::CustomName))
                })
            });
            if name == "set_creative_mode_slot" || named {
                assert_eq!(written.len(), consumed, "{name}");
                assert_eq!(reread, Ok(stack), "{name}");
            } else {
                assert_eq!(hex(&written), hex(&before[..consumed]), "{name}");
            }
            decoded += 1;
        }
    }
    assert_eq!(decoded, 117);
}

fn hash(stack: &ItemTemplate) -> Result<Option<HashedStack>, HashError> {
    hash_stack(Some(stack), &IndexedNames, &mut HashScratch::default())
}

#[test]
fn a_lore_has_at_most_256_lines_in_each_form() {
    for (count, length) in [(256, "8002"), (257, "8102")] {
        let lines = vec![r#""a""#; count].join(",");
        let saved = saved(&format!(
            r#"{{id:"stone",components:{{"minecraft:lore":[{lines}]}}}}"#
        ));
        let mut wire = unhex(&format!("01 01 01 00 0b {length}"));
        for _ in 0..count {
            wire.extend(unhex("08 0001 61"));
        }

        let fits = count <= 256;
        let from_saved = read_saved(&saved, &IndexedNames);
        let from_wire = read_all(&wire, read_wire);
        assert_eq!(from_saved.is_ok(), fits, "{count}");
        assert_eq!(from_wire.is_ok(), fits, "{count}");
        if let (Ok(from_saved), Ok(from_wire)) = (from_saved, from_wire) {
            assert_eq!(Some(&from_saved), from_wire.as_ref());
            assert!(write_saved(&from_saved, &IndexedNames).is_ok());
            assert!(write_wire(Some(&from_saved), &IndexedNames, &mut Vec::new()).is_ok());
            assert!(hash(&from_saved).is_ok());
        }
    }
}

#[test]
fn a_writer_measures_the_depth_past_a_component_that_only_the_wire_form_holds() {
    let wire_only = read_all(&unhex("01 01 01 00 3c 03 0b 0a00"), read_wire_with_length)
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

#[test]
fn a_named_colour_equals_its_rgb_value_and_keeps_its_spelling() {
    let named_with = |color: &str| {
        read_saved(
            &saved(&format!(
                r#"{{id:"stone",components:{{"minecraft:custom_name":{{text:"x",color:"{color}"}}}}}}"#
            )),
            &IndexedNames,
        )
        .expect("the name reads")
    };
    let named = named_with("red");
    let rgb = named_with("#FF5555");
    fn value(bytes: &[u8]) -> ValueRef<'_> {
        ValueRef::new(&SHAPES, component(DataComponentType::CustomName), bytes)
            .expect("the custom name has a shape")
    }
    let (named_bytes, rgb_bytes) = (shaped_bytes(&named), shaped_bytes(&rgb));
    assert!(ValueView::same(value(&named_bytes), value(&rgb_bytes)));
    assert_ne!(hash(&named), hash(&rgb));
    let merged_named = ItemStack::normalize(named.clone(), NO_PROTOTYPES);
    let merged_rgb = ItemStack::normalize(rgb.clone(), NO_PROTOTYPES);
    assert!(merged_named.same_components(&merged_rgb));

    for (stack, spelling) in [(&named, "red"), (&rgb, "#FF5555")] {
        let written = write_saved(stack, &IndexedNames).expect("the name has a saved form");
        let Some(NbtTag::Compound(patch)) = written.get("components") else {
            panic!("the stack has a patch");
        };
        let Some(NbtTag::Compound(name)) = patch.get("minecraft:custom_name") else {
            panic!("the name is a map");
        };
        let color = name.get("color");
        assert_eq!(color, Some(&NbtTag::String(spelling.into())));

        let from_saved = read_saved(&written, &IndexedNames).expect("the written form reads");
        let from_wire = read_all(&wire(Some(stack)), read_wire)
            .expect("the written form reads")
            .expect("the stack is not empty");
        assert_eq!(hash(&from_saved), hash(stack), "{spelling}");
        assert_eq!(hash(&from_wire), hash(stack), "{spelling}");
    }
}

fn shaped_bytes(template: &ItemTemplate) -> Vec<u8> {
    template
        .patch()
        .iter()
        .find_map(|entry| match entry {
            PatchEntry::Value(value) => Some(value.bytes().to_vec()),
            _ => None,
        })
        .expect("the value is held as a shaped value")
}

#[test]
fn the_hidden_components_of_a_tooltip_display_are_a_set() {
    let hiding = |hidden: &str| {
        let saved = parse_tag(&format!("{{hidden_components:[{hidden}]}}"))
            .expect("the test input is valid SNBT");
        shaped_bytes(&with_saved_named(
            stack(STONE, 1),
            DataComponentType::TooltipDisplay,
            &saved,
            &IndexedNames,
        ))
    };
    fn value(bytes: &[u8]) -> ValueRef<'_> {
        ValueRef::new(&SHAPES, component(DataComponentType::TooltipDisplay), bytes)
            .expect("the tooltip display has a shape")
    }
    let (forward, backward, other) = (
        hiding(r#""minecraft:damage","minecraft:lore""#),
        hiding(r#""minecraft:lore","minecraft:damage""#),
        hiding(r#""minecraft:damage""#),
    );
    assert_ne!(forward, backward);
    assert!(ValueView::same(value(&forward), value(&backward)));
    assert!(!ValueView::same(value(&forward), value(&other)));
}

fn stone_with(kind: &str, value: &[u8]) -> Vec<u8> {
    let type_id = COMPONENT_TYPES
        .iter()
        .position(|path| *path == kind)
        .expect("the kind has a type id");
    let type_id = u8::try_from(type_id).expect("the type ids are below 128");
    [unhex("01 01 01 00"), vec![type_id], value.to_vec()].concat()
}

fn byte_array_under_a(length: usize) -> Vec<u8> {
    let declared = i32::try_from(length).expect("the test lengths fit in 32 bits");
    let mut nbt = vec![10, 7, 0, 1, b'a'];
    nbt.extend_from_slice(&declared.to_be_bytes());
    nbt.resize(nbt.len() + length, 0);
    nbt.push(0);
    stone_with("custom_data", &nbt)
}

fn container_of_two(length: usize) -> Vec<u8> {
    let template = [unhex("01 8808 01"), byte_array_under_a(length).split_off(2)].concat();
    stone_with("container", &[vec![2], template.clone(), template].concat())
}

#[test]
fn one_wire_stack_shares_one_nbt_budget_with_the_stacks_inside_it() {
    let cases = [
        (byte_array_under_a(2_097_148), true),
        (byte_array_under_a(2_097_149), false),
        (container_of_two(1_048_572), true),
        (container_of_two(1_048_573), false),
    ];
    let budget = NbtBudget {
        bytes: 2_097_152,
        tags: 262_144,
    };
    for (index, (bytes, passes)) in cases.iter().enumerate() {
        let read = with_nbt_budget(budget, || read_all(bytes, read_wire));
        if *passes {
            assert!(matches!(read, Ok(Ok(Some(_)))), "{index}");
        } else {
            assert_eq!(read, Err(NbtQuotaExceeded), "{index}");
        }
    }
}

fn decode_with_length(bytes: &[u8]) -> Result<Vec<u8>, WireError> {
    let mut input = bytes;
    let frame = WireStackWithLength::decode(&mut input).map_err(|error| frame_error(&error))?;
    assert!(input.is_empty(), "{} bytes are left", input.len());
    Ok(frame.bytes().to_vec())
}

#[test]
fn a_length_prefixed_frame_checks_each_value_against_the_shape_of_its_type() {
    let charge = ComponentType(7);
    let cases = [
        (
            with_one_component("minimum_attack_charge", "04 3f800000"),
            None,
        ),
        (
            with_one_component("minimum_attack_charge", "05 3f800000 00"),
            Some(WireError::BadLength(charge)),
        ),
        (
            with_one_component("minimum_attack_charge", "03 3f8000"),
            Some(WireError::BadLength(charge)),
        ),
        (
            with_one_component("damage", "01 8001"),
            Some(WireError::BadLength(ComponentType(3))),
        ),
        (
            with_one_component("use_effects", "06 02 00 3f800000"),
            Some(WireError::BadShape(ComponentType(5))),
        ),
        (
            unhex("01 01 01 00 7a 00"),
            Some(WireError::UnknownComponentType(122)),
        ),
        (
            with_one_component("max_stack_size", "03 10 aa bb"),
            Some(WireError::BadLength(ComponentType(1))),
        ),
        (unhex("01 00 00 00"), None),
    ];
    for (index, (bytes, error)) in cases.iter().enumerate() {
        let expected = error.clone().map_or_else(|| Ok(bytes.clone()), Err);
        assert_eq!(decode_with_length(bytes), expected, "{index}");
    }
}

#[test]
fn a_length_prefixed_frame_checks_the_range_of_a_decoded_value_only() {
    let cases = [
        (
            with_one_component("max_stack_size", "01 00"),
            Ok(Some(with_wire_bytes(stack(STONE, 1), 1, vec![0]))),
        ),
        (
            with_one_component("max_stack_size", "01 64"),
            Ok(Some(with_wire_bytes(stack(STONE, 1), 1, vec![0x64]))),
        ),
        (
            with_one_component("max_damage", "01 00"),
            Ok(Some(with_wire_bytes(stack(STONE, 1), 2, vec![0]))),
        ),
        (
            with_one_component("max_damage", "01 05"),
            Ok(Some(with_saved(
                stack(STONE, 1),
                DataComponentType::MaxDamage,
                &NbtTag::Int(5),
            ))),
        ),
        (unhex("01 00 00 00"), Ok(None)),
    ];
    for (index, (bytes, expected)) in cases.into_iter().enumerate() {
        let frame = WireStackWithLength::decode(&mut bytes.as_slice())
            .expect("the frame checks only the shape");
        assert_eq!(frame.read(&IndexedNames), expected, "{index}");
    }
}

#[test]
fn a_length_prefixed_frame_charges_its_values_to_the_nbt_budget_in_force() {
    let mut nbt = vec![10, 7, 0, 1, b'a', 0, 0, 0, 100];
    nbt.resize(nbt.len() + 100, 0);
    nbt.push(0);
    let length = u8::try_from(nbt.len()).expect("the value is shorter than 128 bytes");
    let bytes = stone_with("custom_data", &[vec![length], nbt].concat());
    let cases = [(1_024, true), (64, false)];
    for (limit, passes) in cases {
        let budget = NbtBudget {
            bytes: limit,
            tags: 262_144,
        };
        let decoded = with_nbt_budget(budget, || decode_with_length(&bytes));
        if passes {
            assert_eq!(decoded, Ok(Ok(bytes.clone())), "{limit}");
        } else {
            assert_eq!(decoded, Err(NbtQuotaExceeded), "{limit}");
        }
    }
}

#[test]
fn swing_animation_rejects_an_unknown_kind_on_wire() {
    for kind in ["attack_animation", "interact_animation"] {
        let bytes = with_one_component(kind, "0306");
        let read = read_all(&bytes, read_wire);
        assert!(
            read.is_err(),
            "an unknown kind of {kind} is refused, got {read:?}"
        );
    }
    let air_negative = unhex("01 00 01 00 28 01 ffffffff0f");
    assert_eq!(read_all(&air_negative, read_wire), Ok(None));
}

fn with_wire_bytes(mut stack: ItemTemplate, component: u16, bytes: Vec<u8>) -> ItemTemplate {
    stack.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(component),
        bytes,
    )));
    stack
}

fn read_component(kind: &str, value: Vec<u8>) -> ItemTemplate {
    read_all(&stone_with(kind, &value), read_wire)
        .expect("the value reads")
        .expect("a stone")
}

#[test]
fn a_shaped_entry_allocates_only_the_bytes_that_the_patch_holds() {
    let names = report_names().expect("the reports load");
    let one = unhex("01 01 01 00 01 40");
    let two = unhex("01 01 02 00 01 40 3c 0b 0a00");
    let count = |bytes: &[u8]| {
        let before = allocations();
        let read = read_wire(&mut &bytes[..], names);
        (read.is_ok(), allocations() - before)
    };
    count(&two);

    let (one_read, one_allocated) = count(&one);
    let (two_read, two_allocated) = count(&two);

    assert_eq!((one_read, two_read), (true, true));
    assert_eq!(two_allocated - one_allocated, 1);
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
fn stk_shp_038_a_repeated_key_of_a_block_state_keeps_the_last_value() {
    let bytes = stone_with("block_state", &[2, 1, b'a', 1, b'1', 1, b'a', 1, b'2']);
    let read = read_all(&bytes, read_wire)
        .expect("the wire form of a block state reads")
        .expect("the stack is not empty");
    let written = write_saved(&read, &IndexedNames).expect("the stack has a saved form");
    let Some(NbtTag::Compound(components)) = written.get("components") else {
        panic!("the stack has saved components");
    };
    let state = components
        .get("minecraft:block_state")
        .expect("the block state is saved");
    assert!(
        same(state, &NbtTag::Compound(saved(r#"{a:"2"}"#))),
        "{state:?}"
    );
}

fn assert_container_of_refused(bare: &[u8], label: &str) {
    let deeper = with_wire_bytes(
        stack(STONE, 1),
        DataComponentType::Container.id().number(),
        [vec![1], bare.to_vec()].concat(),
    );
    assert!(
        matches!(
            write_wire(Some(&deeper), &IndexedNames, &mut Vec::new()),
            Err(WireError::TooDeep | WireError::BadShape(_))
        ),
        "{label}"
    );
}
