use std::fs;
use std::io::Cursor;
use std::sync::LazyLock;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures::same;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_item_stack_saved::read_saved_template;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_stack_wire::WireTemplate;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use rand::RngExt;
use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;

use crate::plain_golden::wire_read;
use crate::plain_golden::wire_write;
use crate::shaped::SampleFile;
use crate::shaped::component;
use crate::shaped::names;
use crate::shaped::workspace;
use mcrs_minecraft_fixtures::unhex;

const ITERATIONS: usize = 256;
const ITEMS: [&str; 4] = [
    "minecraft:stone",
    "minecraft:diamond_sword",
    "minecraft:apple",
    "minecraft:bundle",
];

#[derive(Clone, Copy)]
enum Nest {
    One,
    List(usize),
    Slots,
    Sides,
}

const NESTED: [(&str, Nest); 6] = [
    ("minecraft:use_remainder", Nest::One),
    ("minecraft:sulfur_cube_content", Nest::One),
    ("minecraft:bundle_contents", Nest::List(4)),
    ("minecraft:charged_projectiles", Nest::List(3)),
    ("minecraft:pot_decorations", Nest::Sides),
    ("minecraft:container", Nest::Slots),
];

const SIDES: [&str; 4] = ["back", "left", "right", "front"];

struct Pool {
    samples: Vec<(ComponentType, Vec<Vec<u8>>)>,
    persistent: Vec<ComponentType>,
}

static POOL: LazyLock<Pool> = LazyLock::new(|| {
    let file: SampleFile = serde_json::from_str(
        &fs::read_to_string(workspace("docs/spec/fixtures/item-component-samples.json"))
            .expect("the fixture exists"),
    )
    .expect("the fixture has its schema");
    let mut samples = Vec::new();
    let mut persistent = Vec::new();
    for (name, rows) in &file.samples {
        let component = component(name);
        let values: Vec<Vec<u8>> = rows
            .iter()
            .map(|row| {
                wire_read(component, &unhex(&row.wire))
                    .unwrap_or_else(|error| panic!("{name} {}: {error:?}", row.wire))
            })
            .collect();
        let Some(first) = values.first() else {
            continue;
        };
        if Saved::new(SHAPES, component, first, names()).is_some() {
            persistent.push(component);
        }
        samples.push((component, values));
    }
    Pool {
        samples,
        persistent,
    }
});

struct Gen {
    rng: StdRng,
}

impl Gen {
    fn new(seed: u64) -> Self {
        Gen {
            rng: StdRng::seed_from_u64(seed),
        }
    }

    fn item(&mut self) -> Kind {
        let name = *ITEMS
            .choose(&mut self.rng)
            .expect("the items are not empty");
        let location = ResourceLocation::read(name).expect("the item name is valid");
        Kind(
            names()
                .id(NameTable::Item, location)
                .unwrap_or_else(|| panic!("{name} is an item")),
        )
    }

    fn stack(&mut self) -> ItemTemplate {
        let count = Count::new(self.rng.random_range(1..=99)).expect("the count is not zero");
        ItemTemplate::new(self.item(), count)
    }

    fn template(&mut self, depth: u8) -> ItemTemplate {
        let mut template = self.stack();
        self.patch(&mut template, depth, &POOL.persistent);
        template
    }

    fn slot(&mut self, depth: u8) -> ItemTemplate {
        let mut slot = self.stack();
        let all: Vec<ComponentType> = POOL.samples.iter().map(|(kind, _)| *kind).collect();
        self.patch(&mut slot, depth, &all);
        slot
    }

    fn patch(&mut self, stack: &mut ItemTemplate, depth: u8, kinds: &[ComponentType]) {
        let added = self.rng.random_range(0..=6);
        let removed = self.rng.random_range(0..=3);
        let chosen: Vec<ComponentType> = kinds
            .sample(&mut self.rng, added + removed)
            .copied()
            .collect();
        for (index, kind) in chosen.into_iter().enumerate() {
            let entry = if index < added {
                PatchEntry::Value(UndecodedWireValue::new(kind, self.value(kind, depth)))
            } else {
                PatchEntry::Removal(kind)
            };
            stack.put_entry(entry);
        }
    }

    fn value(&mut self, kind: ComponentType, depth: u8) -> Vec<u8> {
        if self.rng.random_bool(0.5)
            && let Some(value) = self.nested(kind, depth)
        {
            return value;
        }
        let (_, samples) = POOL
            .samples
            .iter()
            .find(|(sampled, _)| *sampled == kind)
            .expect("the kind has samples");
        samples
            .choose(&mut self.rng)
            .expect("the kind has a sample")
            .clone()
    }

    fn saved_template(&mut self, depth: u8) -> NbtTag {
        let template = self.template(depth);
        NbtTag::Compound(
            write_saved(&template, names())
                .unwrap_or_else(|error| panic!("saved form of {template:?}: {error:?}")),
        )
    }

    fn nested(&mut self, kind: ComponentType, depth: u8) -> Option<Vec<u8>> {
        let depth = depth.checked_sub(1)?;
        let (_, nest) = NESTED.iter().find(|(name, _)| component(name) == kind)?;
        let saved = match *nest {
            Nest::One => self.saved_template(depth),
            Nest::List(max) => {
                let n = self.rng.random_range(0..=max);
                NbtTag::List((0..n).map(|_| self.saved_template(depth)).collect())
            }
            Nest::Sides => {
                let mut sides = NbtCompound::new();
                for side in SIDES {
                    if self.rng.random_bool(0.5) {
                        sides.put(side, self.saved_template(depth));
                    }
                }
                NbtTag::Compound(sides)
            }
            Nest::Slots => {
                let n: i32 = self.rng.random_range(0..=5);
                let mut slots = Vec::new();
                for slot in 0..n {
                    if slot + 1 == n || self.rng.random_bool(0.6) {
                        let mut entry = NbtCompound::new();
                        entry.put("slot", NbtTag::Int(slot));
                        entry.put("item", self.saved_template(depth));
                        slots.push(NbtTag::Compound(entry));
                    }
                }
                NbtTag::List(slots)
            }
        };
        let mut value = Vec::new();
        read_saved_bytes(kind, &saved, names(), &mut value)
            .unwrap_or_else(|error| panic!("{saved:?}: {error:?}"))
            .expect("a nested kind has a saved form");
        Some(value)
    }
}

fn stack_round_trips(slot: &ItemTemplate) {
    let frame = WireStack::write(Some(slot), names())
        .unwrap_or_else(|error| panic!("encode {slot:?}: {error:?}"));
    let mut input = frame.bytes();
    let unchecked = WireStack::decode(&mut input)
        .unwrap_or_else(|error| panic!("read {:02x?} without names: {error}", frame.bytes()));
    assert!(input.is_empty(), "{} trailing bytes", input.len());
    let mut out = Vec::new();
    unchecked.encode(&mut out).expect("a Vec takes every byte");
    assert_eq!(
        out,
        frame.bytes(),
        "the wire form keeps the bytes of {slot:?}"
    );
    let back = unchecked
        .read_not_empty(names())
        .unwrap_or_else(|error| panic!("check {:02x?} of {slot:?}: {error:?}", frame.bytes()));
    assert_eq!(&back, slot, "wire stack round trip");
}

fn saved_of(template: &ItemTemplate) -> NbtCompound {
    write_saved(template, names())
        .unwrap_or_else(|error| panic!("saved form of {template:?}: {error:?}"))
}

fn json_of(template: &ItemTemplate) -> String {
    serde_json::to_string(&NbtTag::Compound(saved_of(template))).expect("the saved form is JSON")
}

fn from_json(json: &str) -> ItemTemplate {
    let tag: NbtTag = serde_json::from_str(json).expect("the written JSON reads back");
    read_saved_template(&tag, names())
        .unwrap_or_else(|error| panic!("template from JSON {json}: {error:?}"))
}

fn template_round_trips(template: &ItemTemplate) {
    let saved = saved_of(template);
    let back =
        read_saved(&saved, names()).unwrap_or_else(|error| panic!("read {saved:?}: {error:?}"));
    assert_eq!(saved_of(&back), saved, "saved round trip");

    let json = json_of(template);
    let once = from_json(&json);
    let tag =
        |json: &str| serde_json::from_str::<NbtTag>(json).expect("the written JSON reads back");
    assert!(
        same(&tag(&json_of(&once)), &tag(&json)),
        "template JSON round trip of {json}"
    );
    assert_eq!(from_json(&json_of(&once)), once, "template JSON is stable");

    let mut nbt = Vec::new();
    mcrs_minecraft_nbt_serde::to_bytes_unnamed(&NbtTag::Compound(saved.clone()), &mut nbt)
        .expect("the saved form is NBT");
    let tag: NbtTag = mcrs_minecraft_nbt_serde::from_bytes_unnamed(Cursor::new(&nbt))
        .unwrap_or_else(|error| panic!("NBT {nbt:02x?} of {template:?}: {error}"));
    let back = read_saved_template(&tag, names())
        .unwrap_or_else(|error| panic!("read {tag:?}: {error:?}"));
    assert_eq!(
        NbtTag::Compound(saved_of(&back)),
        tag,
        "stack NBT round trip"
    );

    let wire = WireTemplate::write(template, names())
        .unwrap_or_else(|error| panic!("template to wire {template:?}: {error:?}"));
    let mut bytes = Vec::new();
    wire.encode(&mut bytes).expect("a Vec takes every byte");
    let mut input = bytes.as_slice();
    let back = WireTemplate::decode(&mut input)
        .unwrap_or_else(|error| panic!("template from wire {bytes:02x?}: {error}"))
        .read(names())
        .unwrap_or_else(|error| panic!("check template {bytes:02x?}: {error:?}"));
    assert!(input.is_empty());
    assert_eq!(&back, template, "template wire round trip");
}

fn check_kind(kind: ComponentType, iterations: usize) {
    let mut generator = Gen::new(u64::from(kind.0));
    for _ in 0..iterations {
        let value = generator.value(kind, 2);
        let wire = wire_write(kind, &value)
            .unwrap_or_else(|error| panic!("{kind:?}: write {value:02x?}: {error:?}"));
        assert_eq!(
            wire_read(kind, &wire).as_ref(),
            Ok(&value),
            "{kind:?}: wire round trip"
        );
        if POOL.persistent.contains(&kind) {
            let mut template = generator.stack();
            template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
                kind,
                value.clone(),
            )));
            template_round_trips(&template);
        }
        let mut slot = generator.slot(1);
        slot.put_entry(PatchEntry::Value(UndecodedWireValue::new(kind, value)));
        stack_round_trips(&slot);
    }
}

mod exhaustive {
    use super::POOL;

    #[test]
    fn random_values_of_every_kind_round_trip() {
        for (kind, _) in &POOL.samples {
            super::check_kind(*kind, super::ITERATIONS);
        }
    }
}

#[test]
fn random_stacks_round_trip_on_the_wire_and_in_json_and_nbt() {
    let mut generator = Gen::new(0x5107);
    for _ in 0..ITERATIONS {
        stack_round_trips(&generator.slot(2));
        template_round_trips(&generator.template(2));
    }
}

#[test]
fn an_inline_holder_without_its_value_and_an_unknown_holder_or_effect_id_fail() {
    for (kind, wire) in [
        ("minecraft:instrument", "00"),
        ("minecraft:instrument", "ff01"),
        ("minecraft:death_protection", "0105"),
    ] {
        assert!(
            wire_read(component(kind), &unhex(wire)).is_err(),
            "{kind} {wire}"
        );
    }
}
