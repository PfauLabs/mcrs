use mcrs_minecraft_protocol::nbt::Budget;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{
    NameTable, NodeId, RootId, SHAPES_769, SHAPES_770, SHAPES_771, SHAPES_772, SHAPES_773,
    SHAPES_774, SHAPES_775, SHAPES_776, SHAPES_777, ShapeTable,
};
use mcrs_minecraft_item_shape_codec::{Saved, SavedSeed};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_protocol::nbt::NbtTag;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids as clientbound_ids;
use mcrs_minecraft_protocol_serverbound::packet_ids as serverbound_ids;
use serde::de::DeserializeSeed;
use serde_json::value::RawValue;

use crate::unknown_names::{
    CARRIERS, Carrier, Case, Client, FIXTURE, NATIVE, Stack, component_type, compound, cursor_item,
    hover_text, named, nbt_of, predicates_of, registry, sent,
};

const COMPONENT_TYPES: &str = "minecraft:data_component_type";
const PREDICATE_TYPES: &str = "minecraft:data_component_predicate_type";
const LOCK: &str = "minecraft:lock";
const SLOT: i16 = 36;

const STATED_LOSSES: [(&str, RangeInclusive<i32>); 10] = [
    ("minecraft:attribute_modifiers#0", 769..=770),
    ("minecraft:blocks_attacks#0", 770..=774),
    ("minecraft:can_break.predicates.", 769..=769),
    (
        "minecraft:can_break.predicates.minecraft:potion_contents#",
        770..=776,
    ),
    ("minecraft:consumable#0", 769..=776),
    ("minecraft:damage_resistant#0", 769..=774),
    ("minecraft:instrument#0", 769..=776),
    ("minecraft:pot_decorations#0", 769..=776),
    ("minecraft:profile#0", 769..=772),
    ("minecraft:provides_banner_patterns#0", 770..=774),
];

fn stated(rows: &[(&str, RangeInclusive<i32>)], path: &str, client: i32) -> bool {
    rows.iter().any(|(row, clients)| {
        let at_path = if row.ends_with(['.', '#']) {
            path.starts_with(row)
        } else {
            path == *row
        };
        at_path && clients.contains(&client)
    })
}

const STATED_CHANGES: [(&str, RangeInclusive<i32>); 8] = [
    ("minecraft:copper_sword.minecraft:tool", 769..=769),
    ("minecraft:equippable#", 769..=770),
    (
        "minecraft:lock.predicates.minecraft:custom_data#",
        769..=769,
    ),
    ("minecraft:mace.minecraft:tool", 769..=769),
    ("minecraft:provides_trim_material#0", 770..=776),
    ("minecraft:tool#0", 769..=769),
    ("minecraft:trim#0", 769..=776),
    ("minecraft:wolf_armor.minecraft:equippable", 769..=770),
];

struct Sampled {
    path: String,
    case: Case,
    lacked_from: BTreeSet<i32>,
}

fn has(client: i32, table: &str, key: &str) -> bool {
    let native = registry(NATIVE, table);
    native.is_empty() || registry(client, table).iter().any(|held| held == key)
}

fn lacking(component: &str, root: NodeId, value: &NbtTag) -> BTreeSet<i32> {
    let mut walked = value.clone();
    let named = named(root, &mut walked).unwrap_or_else(|| panic!("{component} walks: {value:?}"));
    let typed = match value {
        NbtTag::Compound(map) => map.get_string("id"),
        _ => None,
    };
    let typed_table = match component {
        "minecraft:entity_data" => Some(NameTable::EntityType),
        "minecraft:block_entity_data" => Some(NameTable::BlockEntityType),
        _ => None,
    };
    (769..NATIVE)
        .filter(|&client| {
            let component_lacked = named.components.iter().any(|kind| {
                let name = &registry(NATIVE, COMPONENT_TYPES)[usize::from(kind.0)];
                !has(client, COMPONENT_TYPES, name)
            });
            let name_lacked = named.names.iter().any(|(table, name)| {
                let full = mcrs_minecraft_resource::ResourceLocation::read(name)
                    .map_or_else(|_| name.clone(), |name| name.to_string());
                !has(client, &table.registry().to_string(), &full)
            });
            let typed_lacked = typed_table
                .zip(typed)
                .is_some_and(|(table, id)| !has(client, &table.registry().to_string(), id));
            let predicate_lacked = predicates_of(value).is_some_and(|predicates| {
                matches!(predicates, NbtTag::Compound(map)
                    if map.child_tags.iter().any(|(kind, _)| !has(client, PREDICATE_TYPES, kind)))
            });
            !has(client, COMPONENT_TYPES, component)
                || predicate_lacked
                || component_lacked
                || name_lacked
                || typed_lacked
        })
        .collect()
}

fn sampled(path: String, component: &str, value: NbtTag) -> Sampled {
    let root = SHAPES
        .component_root(component_type(component))
        .expect("a component has a root");
    let lacked_from = lacking(component, root, &value);
    Sampled {
        path,
        case: Case {
            component: component.to_owned(),
            name: component.to_owned(),
            table: NameTable::DataComponentType,
            path: component.to_owned(),
            stack: Stack::of(component, value),
            predicates: None,
        },
        lacked_from,
    }
}

static SAMPLES: LazyLock<Vec<Sampled>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for (component, samples) in &FIXTURE.samples {
        for (at, sample) in samples.iter().enumerate() {
            if let Some(nbt) = &sample.nbt {
                all.push(sampled(format!("{component}#{at}"), component, nbt_of(nbt)));
            }
        }
    }
    for (predicate, samples) in &FIXTURE.predicates {
        for (at, sample) in samples.iter().enumerate() {
            if let Some(nbt) = &sample.nbt {
                let path = format!("{}.predicates.{predicate}#{at}", sample.kind);
                all.push(sampled(path, &sample.kind, nbt_of(nbt)));
            }
        }
    }
    all
});

fn saved_form(component: &str, value: &RawValue) -> Option<NbtTag> {
    let names = report_names().unwrap();
    let kind = component_type(component);
    let mut bytes = Vec::new();
    let seed = SavedSeed::new(SHAPES, kind, names, &mut bytes)?;
    seed.deserialize(&mut serde_json::Deserializer::from_str(value.get()))
        .unwrap_or_else(|error| panic!("the default of {component} reads: {error}"));
    let saved = Saved::at_root(SHAPES, RootId::Component(kind), &bytes, names)?;
    to_nbt_tag(&saved).ok()
}

static DEFAULTS: LazyLock<Vec<Sampled>> = LazyLock::new(|| {
    let path = "../../../../assets/mcrs/protocol_translation/778/item_defaults.json";
    let text = std::fs::read(path).unwrap();
    let items: BTreeMap<String, BTreeMap<String, Box<RawValue>>> =
        serde_json::from_slice(&text).unwrap();
    let mut seen = BTreeSet::new();
    let mut all = Vec::new();
    for (item, components) in &items {
        for (component, value) in components {
            if !seen.insert((component.clone(), value.get())) {
                continue;
            }
            if !DataComponentType::read(component).is_some_and(DataComponentType::is_persistent) {
                continue;
            }
            let Some(tag) = saved_form(component, value) else {
                continue;
            };
            all.push(sampled(format!("{item}.{component}"), component, tag));
        }
    }
    all
});

static LOCKED: LazyLock<Vec<Sampled>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for (predicate, samples) in &FIXTURE.predicates {
        for (at, sample) in samples.iter().enumerate() {
            let Some(value) = sample.nbt.as_deref().map(nbt_of) else {
                continue;
            };
            let Some(predicates) = predicates_of(&value) else {
                continue;
            };
            let path = format!("{LOCK}.predicates.{predicate}#{at}");
            let mut locked = sampled(path, &sample.kind, value);
            locked.case.predicates = Some(predicates);
            all.push(locked);
        }
    }
    all
});

pub(crate) fn client_shapes(protocol: i32) -> &'static ShapeTable<'static> {
    match protocol {
        769 => &SHAPES_769,
        770 => &SHAPES_770,
        771 => &SHAPES_771,
        772 => &SHAPES_772,
        773 => &SHAPES_773,
        774 => &SHAPES_774,
        775 => &SHAPES_775,
        776 => &SHAPES_776,
        _ => &SHAPES_777,
    }
}

pub(crate) fn cursor_and_creative(protocol: i32) -> (i32, i32) {
    macro_rules! ids {
        ($version:ident) => {
            (
                clientbound_ids::$version::play_clientbound::SET_CURSOR_ITEM,
                serverbound_ids::$version::play_serverbound::SET_CREATIVE_MODE_SLOT,
            )
        };
    }
    match protocol {
        769 => ids!(v769),
        770 => ids!(v770),
        771 => ids!(v771),
        772 => ids!(v772),
        773 => ids!(v773),
        774 => ids!(v774),
        775 => ids!(v775),
        776 => ids!(v776),
        _ => ids!(v777),
    }
}

fn returned(client: &mut Client, protocol: i32, sent: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let (cursor, creative) = cursor_and_creative(protocol);
    let before = client.counters();
    let written = client
        .translate(sent)
        .map_err(|fault| format!("down fault {:?}", fault.kind))?;
    if client.lost_since(&before) {
        return Ok(None);
    }
    let stack = written
        .iter()
        .find_map(|record| {
            let mut body = &record[..];
            (VarInt::decode(&mut body).ok()?.0 == cursor).then_some(body)
        })
        .ok_or("no cursor item")?;
    let mut body = SLOT.to_be_bytes().to_vec();
    match protocol {
        769 => body.extend_from_slice(stack),
        _ => add_lengths(
            client_shapes(protocol),
            stack,
            &mut body,
            &mut Budget::default(),
        )
        .map_err(|error| format!("the client stack does not read: {error:?}"))?,
    }
    let got = client
        .receive(creative, body)
        .map_err(|fault| format!("up fault {:?}", fault.kind))?;
    let [(_, body)] = got.as_slice() else {
        return Err(format!("{} packets go up", got.len()));
    };
    let mut native = Vec::new();
    strip_lengths(&SHAPES, &body[2..], &mut native, &mut Budget::default())
        .map_err(|error| format!("the server stack does not read: {error:?}"))?;
    Ok(Some(native))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Carried(Carrier),
    Hovered,
    InBlockEntity,
}

const WAYS: [Way; 5] = [
    Way::Carried(Carrier::Wire),
    Way::Carried(Carrier::Container),
    Way::Carried(Carrier::Lock),
    Way::Hovered,
    Way::InBlockEntity,
];

fn wrapped(way: Way, case: &Case) -> Option<Case> {
    let stack = match way {
        Way::Carried(_) => return None,
        Way::Hovered => Stack::of("minecraft:custom_name", hover_text(&case.stack)),
        Way::InBlockEntity => {
            let items = NbtTag::from(vec![case.stack.nbt(Some(0))]);
            let chest = compound(vec![
                ("id", NbtTag::from("minecraft:chest".to_owned())),
                ("Items", items),
            ]);
            Stack::of("minecraft:block_entity_data", chest)
        }
    };
    Some(Case {
        component: case.component.clone(),
        name: case.name.clone(),
        table: case.table,
        path: case.path.clone(),
        stack,
        predicates: None,
    })
}

fn round_trips<'s>(cases: impl Iterator<Item = &'s Sampled>, clients: &[i32]) -> Vec<String> {
    let cases: Vec<&Sampled> = cases.collect();
    let mut wrong = Vec::new();
    for &protocol in clients {
        let mut client = Client::new(protocol);
        for sampled in &cases {
            if sampled.lacked_from.contains(&protocol) {
                continue;
            }
            let mut found = BTreeSet::new();
            for way in WAYS {
                let carrier = match way {
                    Way::Carried(carrier) => carrier,
                    Way::Hovered | Way::InBlockEntity => Carrier::Wire,
                };
                if (sampled.case.predicates.is_some() && way != Way::Carried(Carrier::Lock))
                    || (carrier == Carrier::Lock && sampled.case.component == LOCK)
                {
                    continue;
                }
                let wrapped = wrapped(way, &sampled.case);
                let Some(sent) = sent(carrier, wrapped.as_ref().unwrap_or(&sampled.case)) else {
                    continue;
                };
                let mut original = sent.body.as_slice();
                VarInt::decode(&mut original).unwrap();
                match returned(&mut client, protocol, &sent.body) {
                    Ok(Some(native)) if carrier == Carrier::Lock && locked(&native).1.is_none() => {
                        wrong.push(format!("{protocol} {} the lock is gone", sampled.path));
                        false
                    }
                    Ok(Some(native)) if !same_stack(way, &native, original) => {
                        found.insert(format!("{way:?} {} != {}", hex(&native), hex(original)))
                    }
                    Ok(_) => false,
                    Err(problem) => found.insert(format!("{way:?} {problem}")),
                };
            }
            if stated(&STATED_CHANGES, &sampled.path, protocol) == found.is_empty() {
                wrong.push(format!("{protocol} {} {found:?}", sampled.path));
            }
        }
    }
    wrong
}

fn same_stack(way: Way, left: &[u8], right: &[u8]) -> bool {
    match way {
        Way::Carried(Carrier::Lock) | Way::Hovered => locked(left) == locked(right),
        _ => left == right,
    }
}

fn locked(mut stack: &[u8]) -> (Vec<i32>, Option<NbtTag>) {
    let header: Vec<i32> = (0..5)
        .map_while(|_| VarInt::decode(&mut stack).ok().map(|value| value.0))
        .collect();
    let lock = NbtTag::decode(&mut stack).ok();
    (header, lock.map(canonical))
}

fn canonical(tag: NbtTag) -> NbtTag {
    match tag {
        NbtTag::List(list) => NbtTag::List(list.into_iter().map(canonical).collect()),
        NbtTag::Compound(map) => {
            let mut entries: Vec<(String, NbtTag)> = map
                .child_tags
                .into_iter()
                .map(|(key, child)| {
                    let child = match canonical(child) {
                        NbtTag::List(mut list)
                            if matches!(
                                key.as_str(),
                                "minecraft:can_break" | "minecraft:can_place_on"
                            ) && list.len() == 1 =>
                        {
                            list.remove(0)
                        }
                        other => other,
                    };
                    (String::from(key), child)
                })
                .collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            compound(
                entries
                    .iter()
                    .map(|(key, child)| (key.as_str(), child.clone()))
                    .collect(),
            )
        }
        other => other,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn losses<'s>(cases: impl Iterator<Item = &'s Sampled>, clients: &[i32]) -> Vec<String> {
    let cases: Vec<&Sampled> = cases.collect();
    let mut wrong = Vec::new();
    for &protocol in clients {
        let mut client = Client::new(protocol);
        for sampled in &cases {
            if sampled.lacked_from.contains(&protocol) {
                continue;
            }
            let mut found = BTreeSet::new();
            for carrier in CARRIERS {
                if protocol < carrier.first_client()
                    || (sampled.case.predicates.is_some() && carrier != Carrier::Lock)
                    || (carrier == Carrier::Lock && sampled.case.component == LOCK)
                {
                    continue;
                }
                let Some(sent) = sent(carrier, &sampled.case) else {
                    continue;
                };
                let before = client.counters();
                let problem = match client.translate(&sent.body) {
                    Err(fault) => Some(format!("fault {:?}", fault.kind)),
                    Ok(_) if client.lost_since(&before) => Some("loss".to_owned()),
                    Ok(_) => None,
                };
                if let Some(problem) = problem {
                    found.insert(format!("{carrier:?} {problem}"));
                }
            }
            if stated(&STATED_LOSSES, &sampled.path, protocol) == found.is_empty() {
                wrong.push(format!("{protocol} {} {found:?}", sampled.path));
            }
        }
    }
    wrong
}

#[track_caller]
fn assert_none(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} rows differ from the stated losses:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn a_component_that_a_client_has_reaches_it_with_no_loss() {
    let picked = ["minecraft:consumable", "minecraft:death_protection"];
    assert_none(losses(
        SAMPLES
            .iter()
            .filter(|sampled| picked.contains(&sampled.case.component.as_str())),
        &[769, 773, 777],
    ));
}

#[test]
fn a_locked_value_comes_back_from_each_client() {
    let clients: Vec<i32> = (769..NATIVE).collect();
    let picked = SAMPLES.iter().filter(|sampled| {
        [
            "container#",
            "attack_animation#",
            "trim",
            "pot_decorations#",
        ]
        .iter()
        .any(|picked| sampled.path.contains(picked))
    });
    assert_none(round_trips(picked.chain(LOCKED.iter()), &clients));
}

mod exhaustive {
    use super::{DEFAULTS, LOCKED, NATIVE, SAMPLES, assert_none, losses, round_trips};

    #[test]
    fn each_sample_and_default_comes_back_from_each_client() {
        let clients: Vec<i32> = (769..NATIVE).collect();
        let cases = SAMPLES.iter().chain(DEFAULTS.iter()).chain(LOCKED.iter());
        assert_none(round_trips(cases, &clients));
    }

    #[test]
    fn each_sample_and_default_reaches_each_client_with_no_loss() {
        let clients: Vec<i32> = (769..NATIVE).collect();
        assert_none(losses(SAMPLES.iter().chain(DEFAULTS.iter()), &clients));
    }
}

#[derive(Clone, Copy)]
struct Refusal {
    name: &'static str,
    component: &'static str,
    clean: &'static str,
    path: &'static [&'static str],
    key: &'static str,
    bad: &'static str,
    drops: bool,
    lost: u64,
}

const REFUSALS: [Refusal; 6] = [
    Refusal {
        name: "component",
        component: LOCK,
        clean: r#"{"components":{"minecraft:max_stack_size":16}}"#,
        path: &["components"],
        key: "minecraft:damage",
        bad: r#""x""#,
        drops: false,
        lost: 1,
    },
    Refusal {
        name: "predicates key",
        component: LOCK,
        clean: r#"{"predicates":{"minecraft:custom_data":"{a:1}"}}"#,
        path: &["predicates"],
        key: "minecraft:damage",
        bad: r#""x""#,
        drops: false,
        lost: 1,
    },
    Refusal {
        name: "lock entry",
        component: LOCK,
        clean: r#"{"components":{"minecraft:max_stack_size":16}}"#,
        path: &[],
        key: "items",
        bad: "5",
        drops: true,
        lost: 1,
    },
    Refusal {
        name: "stack in block entity data",
        component: "minecraft:block_entity_data",
        clean: r#"{"id":"minecraft:chest","Items":[{"Slot":0,"id":"minecraft:apple","count":1,"components":{"minecraft:max_stack_size":16}}]}"#,
        path: &["Items", "components"],
        key: "minecraft:damage",
        bad: r#""x""#,
        drops: false,
        lost: 1,
    },
    Refusal {
        name: "lenient range of a sound",
        component: "minecraft:block_entity_data",
        clean: r#"{"id":"minecraft:chest","Items":[{"Slot":0,"id":"minecraft:apple","count":1,"components":{"minecraft:consumable":{"sound":{"sound_id":"minecraft:entity.generic.eat"}}}}]}"#,
        path: &["Items", "components", "minecraft:consumable", "sound"],
        key: "range",
        bad: r#""far""#,
        drops: false,
        lost: 0,
    },
    Refusal {
        name: "lenient duration of a stew effect",
        component: "minecraft:block_entity_data",
        clean: r#"{"id":"minecraft:chest","Items":[{"Slot":0,"id":"minecraft:apple","count":1,"components":{"minecraft:suspicious_stew_effects":[{"id":"minecraft:speed"}]}}]}"#,
        path: &["Items", "components", "minecraft:suspicious_stew_effects"],
        key: "duration",
        bad: r#""long""#,
        drops: false,
        lost: 0,
    },
];

fn json_tag(json: &str) -> NbtTag {
    free_nbt(&mut serde_json::Deserializer::from_str(json)).unwrap()
}

fn spoiled(mut tag: NbtTag, refusal: Refusal) -> NbtTag {
    let mut at = &mut tag;
    for name in refusal.path {
        let NbtTag::Compound(map) = at else {
            panic!("{}: no compound above {name}", refusal.name);
        };
        at = &mut map
            .child_tags
            .iter_mut()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("{}: no {name}", refusal.name))
            .1;
        if let NbtTag::List(list) = at {
            at = &mut list[0];
        }
    }
    let NbtTag::Compound(map) = at else {
        panic!("{}: no compound", refusal.name);
    };
    map.insert(refusal.key, json_tag(refusal.bad));
    tag
}

fn cursor_stack(client: &mut Client, protocol: i32, stack: &Stack) -> Vec<u8> {
    let (cursor, _) = cursor_and_creative(protocol);
    let written = client.translate(&cursor_item(stack)).unwrap();
    written
        .iter()
        .find_map(|record| {
            let mut body = &record[..];
            (VarInt::decode(&mut body).unwrap().0 == cursor).then(|| body.to_vec())
        })
        .unwrap()
}

fn spoiled_stack(stack: &[u8], refusal: Refusal) -> Vec<u8> {
    let (start, tag) = (0..stack.len())
        .filter(|&start| stack[start] == 10)
        .find_map(|start| {
            let mut rest = &stack[start..];
            let tag = NbtTag::decode(&mut rest).ok()?;
            rest.is_empty().then_some((start, tag))
        })
        .unwrap();
    let mut out = stack[..start].to_vec();
    spoiled(tag, refusal).encode(&mut out).unwrap();
    out
}

fn created(client: &mut Client, protocol: i32, stack: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let (_, creative) = cursor_and_creative(protocol);
    let mut body = SLOT.to_be_bytes().to_vec();
    match protocol {
        769 => body.extend_from_slice(stack),
        _ => add_lengths(
            client_shapes(protocol),
            stack,
            &mut body,
            &mut Budget::default(),
        )
        .unwrap(),
    }
    client.receive(creative, body).unwrap()
}

#[test]
fn a_refused_value_goes_with_its_smallest_holder() {
    let mut wrong = Vec::new();
    for protocol in 769..NATIVE {
        for refusal in REFUSALS {
            let name = refusal.name;
            let clean = json_tag(refusal.clean);
            let sent = Stack::of(refusal.component, clean.clone());
            let kept = if refusal.drops {
                Stack::bare(&sent.id)
            } else {
                sent.clone()
            };
            let bad = Stack::of(refusal.component, spoiled(clean, refusal));
            let mut client = Client::new(protocol);
            let want = cursor_stack(&mut client, protocol, &kept);
            let before = client.counters();
            let got = cursor_stack(&mut client, protocol, &bad);
            let lost = client.counters().since(&before);
            if (&got, lost.degraded, lost.pruned) != (&want, refusal.lost, 0) {
                wrong.push(format!(
                    "{protocol} down {name}: same {}, degraded {}, pruned {}",
                    got == want,
                    lost.degraded,
                    lost.pruned
                ));
            }
            let carried = cursor_stack(&mut client, protocol, &sent);
            let want = created(&mut client, protocol, &want);
            let before = client.counters();
            let got = created(&mut client, protocol, &spoiled_stack(&carried, refusal));
            let lost = client.counters().since(&before);
            if (&got, lost.degraded, lost.pruned) != (&want, 0, refusal.lost) {
                wrong.push(format!(
                    "{protocol} up {name}: same {}, degraded {}, pruned {}",
                    got == want,
                    lost.degraded,
                    lost.pruned
                ));
            }
        }
    }
    assert_none(wrong);
}
