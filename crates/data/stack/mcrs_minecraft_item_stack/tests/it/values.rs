use std::fs;

use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::OpaqueComponent;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::read_saved_bytes;
use mcrs_minecraft_resource::ResourceLocation;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeMap;

use crate::common::unhex;
use crate::common::with_saved_named;
use crate::shaped::SampleFile;
use crate::shaped::VALUE_LEVEL;
use crate::shaped::component;
use crate::shaped::names;
use crate::shaped::workspace;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

fn count() -> Count {
    Count::new(1).expect("one is a count")
}

fn shaped_stack(component: ComponentType, value: Vec<u8>) -> ItemTemplate {
    ItemTemplate::new(Kind(0), count()).with_entry(PatchEntry::UndecodedWire(
        UndecodedWireValue::new(component, None, value),
    ))
}

fn prototypes(component: ComponentType, value: Option<&[u8]>) -> [Prototype; 1] {
    let opaque: Box<[OpaqueComponent]> = value
        .map(|value| OpaqueComponent {
            type_id: component.0,
            value: value.to_vec(),
        })
        .into_iter()
        .collect();
    [Prototype::with_opaque(Box::new([]), opaque)]
}

fn sample_values() -> Vec<(String, ComponentType, Vec<Vec<u8>>)> {
    let file: SampleFile = serde_json::from_str(
        &fs::read_to_string(workspace("docs/spec/fixtures/item-component-samples.json"))
            .expect("the fixture exists"),
    )
    .expect("the fixture has its schema");
    let mut types = Vec::new();
    for (name, samples) in &file.samples {
        let location = ResourceLocation::read(name).expect("the type name is valid");
        if BuiltinKey::from_location(location).is_some() {
            continue;
        }
        let component = component(name);
        let values = samples
            .iter()
            .map(|sample| {
                let wire = unhex(&sample.wire);
                let mut value = Vec::new();
                item_shape::read_wire(
                    &SHAPES,
                    component,
                    &mut wire.as_slice(),
                    VALUE_LEVEL,
                    names(),
                    &mut value,
                )
                .unwrap_or_else(|error| panic!("{name} {}: {error:?}", sample.wire));
                value
            })
            .collect();
        types.push((name.clone(), component, values));
    }
    types
}

fn same(held: Option<ValueRef<'_>>, expected: Option<&[u8]>, component: ComponentType) -> bool {
    match (held, expected) {
        (None, None) => true,
        (Some(held), Some(expected)) => ValueRef::new(&SHAPES, component, expected)
            .is_some_and(|expected| ValueView::same(held, expected)),
        _ => false,
    }
}

#[test]
fn a_byte_value_reads_from_the_patch_then_the_removal_then_the_prototype() {
    let types = sample_values();
    assert!(types.len() >= 74, "each of the 74 types has a sample");
    for (name, component, values) in &types {
        let value = values.first().expect("a type has a sample");
        let other = values.iter().find(|other| {
            matches!(
                (
                    ValueRef::new(&SHAPES, *component, other),
                    ValueRef::new(&SHAPES, *component, value),
                ),
                (Some(left), Some(right)) if !ValueView::same(left, right)
            )
        });
        let held = shaped_stack(*component, value.clone());
        let mut removed = ItemTemplate::new(Kind(0), count());
        removed.put_entry(PatchEntry::UndecodedRemoval(*component));
        let nothing = ItemTemplate::new(Kind(0), count());
        let with_base = prototypes(*component, Some(value));
        let without_base = prototypes(*component, None);
        let mut cases = vec![
            ("patch value", &held, &without_base, Some(value)),
            ("patch removal over base", &removed, &with_base, None),
            ("base only", &nothing, &with_base, Some(value)),
            ("nothing", &nothing, &without_base, None),
        ];
        let overriding = other.map(|other| shaped_stack(*component, other.clone()));
        if let (Some(overriding), Some(other)) = (&overriding, other) {
            cases.push(("patch over base", overriding, &with_base, Some(other)));
        }
        for (label, template, table, expected) in cases {
            let stack = StackWithTable::of_template(template, &table[..]);
            let expected = expected.map(Vec::as_slice);
            assert!(
                same(stack.value(*component), expected, *component),
                "{name} {label}"
            );
        }
    }
}

#[test]
fn normalize_drops_a_byte_entry_that_equals_the_prototype_and_keeps_the_others() {
    for (name, component, values) in &sample_values() {
        let value = values.first().expect("a type has a sample");
        let table = prototypes(*component, Some(value));
        let restated = ItemStack::normalize(shaped_stack(*component, value.clone()), &table[..]);
        assert!(restated.patch().is_empty(), "{name} restated");
        let other_value = values.iter().find(|other| {
            matches!(
                (
                    ValueRef::new(&SHAPES, *component, other),
                    ValueRef::new(&SHAPES, *component, value),
                ),
                (Some(left), Some(right)) if !ValueView::same(left, right)
            )
        });
        if let Some(other) = other_value {
            let changed = ItemStack::normalize(shaped_stack(*component, other.clone()), &table[..]);
            assert_eq!(changed.patch().len(), 1, "{name} changed");
        }
        let mut removal = ItemTemplate::new(Kind(0), count());
        removal.put_entry(PatchEntry::UndecodedRemoval(*component));
        let removed = ItemStack::normalize(removal, &table[..]);
        assert_eq!(removed.patch().len(), 1, "{name} removed");
    }
}

const QUIET_NAN: u32 = 0x7fc0_0000;
const NEGATIVE_NAN_WITH_PAYLOAD: u32 = 0xffc0_1234;
const SCALE: ComponentType = ComponentType(DataComponentType::PotionDurationScale.id().number());
const GLIDER: ComponentType = ComponentType(DataComponentType::Glider.id().number());

struct DurationScale(f32);

impl Serialize for DurationScale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f32(self.0)
    }
}

impl<'a> Typed<'a> for DurationScale {
    const TYPE: ComponentType = SCALE;

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Float(scale))) => Some(Self(scale)),
            _ => None,
        }
    }
}

impl TypedWrite<'_> for DurationScale {}

struct Glider;

impl Serialize for Glider {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_map(Some(0))?.end()
    }
}

impl<'a> Typed<'a> for Glider {
    const TYPE: ComponentType = GLIDER;

    fn read(value: ValueRef<'a>) -> Option<Self> {
        matches!(ValueView::of(value), Ok(ValueView::Leaf(Leaf::Unit))).then_some(Self)
    }
}

impl TypedWrite<'_> for Glider {}

#[test]
fn set_writes_a_scalar_and_a_unit_through_the_saved_seed() {
    let table = [Prototype::new(Box::new([]))];
    let stack = ItemStack::new(Kind(0), count())
        .set_typed(DurationScale(1.5), names(), &table[..])
        .expect("a scalar has a saved form")
        .set_typed(Glider, names(), &table[..])
        .expect("a unit has a saved form");
    let view = StackWithTable::new(&stack, &table[..]);
    let scale: Option<DurationScale> = view.get();
    assert_eq!(scale.map(|scale| scale.0), Some(1.5));
    let glider: Option<Glider> = view.get();
    assert!(glider.is_some());
    assert_eq!(stack.patch().len(), 2);
}

#[test]
fn set_of_the_prototype_value_leaves_no_patch_entry() {
    let first = ItemStack::new(Kind(0), count())
        .set_typed(
            DurationScale(1.5),
            names(),
            &[Prototype::new(Box::new([]))][..],
        )
        .expect("a scalar has a saved form");
    let bytes = match first.patch() {
        [PatchEntry::UndecodedWire(value)] => value.bytes().to_vec(),
        other => panic!("one byte entry: {other:?}"),
    };
    let table = prototypes(SCALE, Some(&bytes));
    let stack = first
        .set_typed(DurationScale(1.5), names(), &table[..])
        .expect("a scalar has a saved form");
    assert!(stack.patch().is_empty());
}

fn compared(left: ItemTemplate, right: ItemTemplate) -> [bool; 2] {
    let table = [Prototype::new(Box::new([]))];
    let left = ItemStack::normalize(left, &table[..]);
    let right = ItemStack::normalize(right, &table[..]);
    [left.same_components(&right), left.exact(&right)]
}

fn compound(entries: &[(&str, NbtTag)]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (key, value) in entries {
        compound.put(key, value.clone());
    }
    NbtTag::Compound(compound)
}

#[test]
fn stk_eq_005_and_006_compare_by_the_value_of_the_shape() {
    let food = |saturation: u32| {
        let mut bytes = unhex("04");
        bytes.extend(saturation.to_be_bytes());
        bytes.push(1);
        shaped_stack(component("minecraft:food"), bytes)
    };
    let custom_data = |entries: [(&str, i32); 2]| {
        let inner = compound(&entries.map(|(key, value)| (key, NbtTag::Int(value))));
        with_saved_named(
            ItemTemplate::new(Kind(0), count()),
            DataComponentType::CustomData,
            &compound(&[("x", inner), ("y", NbtTag::Byte(1))]),
            names(),
        )
    };
    let bee = |data: &[(&str, NbtTag)]| {
        let mut entity_data = vec![("id", NbtTag::String("minecraft:pig".into()))];
        entity_data.extend_from_slice(data);
        let occupant = compound(&[
            ("entity_data", compound(&entity_data)),
            ("ticks_in_hive", NbtTag::Int(0)),
            ("min_ticks_in_hive", NbtTag::Int(0)),
        ]);
        with_saved_named(
            ItemTemplate::new(Kind(0), count()),
            DataComponentType::Bees,
            &NbtTag::List(vec![occupant]),
            names(),
        )
    };
    let instrument = |description: NbtTag| {
        with_saved_named(
            ItemTemplate::new(Kind(0), count()),
            DataComponentType::Instrument,
            &compound(&[
                (
                    "sound_event",
                    NbtTag::String("minecraft:item.shears.snip".into()),
                ),
                ("use_duration", NbtTag::Float(1.0)),
                ("range", NbtTag::Float(2.0)),
                ("description", description),
            ]),
            names(),
        )
    };
    let plain = || NbtTag::String("horn".into());
    let cases = [
        (
            "two NaNs with other bits",
            food(QUIET_NAN),
            food(NEGATIVE_NAN_WITH_PAYLOAD),
            [true, true],
        ),
        (
            "a NaN and a number",
            food(QUIET_NAN),
            food(1.5_f32.to_bits()),
            [false, false],
        ),
        (
            "custom data in another key order",
            custom_data([("a", 1), ("b", 2)]),
            custom_data([("b", 2), ("a", 1)]),
            [true, true],
        ),
        (
            "bee entity data in another key order at any depth",
            bee(&[
                ("a", NbtTag::Int(1)),
                (
                    "b",
                    compound(&[("x", NbtTag::Int(1)), ("y", NbtTag::Float(0.5))]),
                ),
            ]),
            bee(&[
                (
                    "b",
                    compound(&[("y", NbtTag::Float(0.5)), ("x", NbtTag::Int(1))]),
                ),
                ("a", NbtTag::Int(1)),
            ]),
            [true, true],
        ),
        (
            "custom data of other keys",
            custom_data([("a", 1), ("b", 2)]),
            custom_data([("a", 1), ("c", 2)]),
            [false, false],
        ),
        (
            "an instrument with its text in two forms",
            instrument(plain()),
            instrument(compound(&[("text", plain())])),
            [true, true],
        ),
    ];
    for (name, left, right, expected) in cases {
        assert_eq!(compared(left, right), expected, "{name}");
    }
}

#[test]
fn a_tool_rule_takes_a_speed_above_zero_and_below_infinity_and_a_food_takes_a_nan() {
    let read = |component: &str, saved: &NbtTag| {
        read_saved_bytes(self::component(component), saved, names(), &mut Vec::new())
            .is_ok_and(|read| read.is_some())
    };
    let tool = |speed: f32| {
        let rule = compound(&[
            ("blocks", NbtTag::String("minecraft:stone".into())),
            ("speed", NbtTag::Float(speed)),
        ]);
        compound(&[("rules", NbtTag::List(vec![rule]))])
    };
    let cases = [
        ("speed 0", 0.0, false),
        ("speed -0", -0.0, false),
        ("speed -1", -1.0, false),
        ("speed NaN", f32::NAN, false),
        ("speed infinity", f32::INFINITY, false),
        ("speed -infinity", f32::NEG_INFINITY, false),
        ("the smallest speed", f32::from_bits(1), true),
        ("the largest speed", f32::MAX, true),
        ("speed 1.5", 1.5, true),
    ];
    for (name, speed, accepted) in cases {
        assert_eq!(read("minecraft:tool", &tool(speed)), accepted, "{name}");
    }
    let food = compound(&[
        ("nutrition", NbtTag::Int(0)),
        ("saturation", NbtTag::Float(f32::NAN)),
    ]);
    assert!(read("minecraft:food", &food));
}
