use mcrs_minecraft_nbt::Budget;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{
    Cut, Fate, IdForm, IdNames, NameIds, NameTable, NodeId, Patch, RootId, Shape, ShapeError,
    ShapeTable, Token, WireCheck, WireSink,
};
use mcrs_minecraft_item_shape_codec::{
    Saved, SavedSeed, SavedSink, TextPlace, read_wire, saved_root, walk_saved, walk_stack,
    write_wire,
};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::frame::{
    FrameTransform, PacketFrame, Subjects, TransformFault, TransformSelector, Translated,
};
use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_protocol::{ConnectionState, Decode, Encode, PacketSide, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::configuration_clientbound;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_layout::{Layouts, Walker, layouts};
use mcrs_minecraft_protocol_translation::{Hop, Selector, Transform, TranslationBuffers};
use mcrs_minecraft_protocol_translation_core::{Counters, Schema};
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::value::RawValue;

use crate::allocation::{level_configuration, mixed_biome_chunk_with};
use crate::capture::{CAPTURE, records_of, split};
use crate::copies::LOGIN;
use crate::pipeline::{Pipeline, var_int};
use crate::prepared::older_profiles;
use crate::shared_form::joined;
use crate::wire_names;

pub(crate) const NATIVE: i32 = 778;
const VALUE_LEVEL: u32 = 3;
const DATA_NAMES: usize = 1024;
pub(crate) const STICK: &str = "minecraft:stick";
const CUSTOM_DATA: &str = "minecraft:custom_data";
pub(crate) const LOCK: &str = "minecraft:lock";
const ITEM_MODEL: &str = "minecraft:item_model";
const CUSTOM_NAME: &str = "minecraft:custom_name";
pub(crate) const CONTAINER: &str = "minecraft:container";
const PREDICATE_TYPES: &str = "minecraft:data_component_predicate_type";
const COMPONENT_TYPES: &str = "minecraft:data_component_type";
const SUB_PREDICATE_TYPES: &str = "minecraft:item_sub_predicate_type";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Carrier {
    Wire,
    Container,
    Lock,
    Hover,
    Dialog,
    BlockEntity,
}

pub(crate) const CARRIERS: [Carrier; 6] = [
    Carrier::Wire,
    Carrier::Container,
    Carrier::Lock,
    Carrier::Hover,
    Carrier::Dialog,
    Carrier::BlockEntity,
];

impl Carrier {
    pub(crate) fn first_client(self) -> i32 {
        match self {
            Carrier::Dialog => 771,
            _ => 769,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Fixture {
    pub(crate) samples: BTreeMap<String, Vec<Sample>>,
    pub(crate) predicates: BTreeMap<String, Vec<PredicateSample>>,
}

#[derive(Deserialize)]
pub(crate) struct Sample {
    pub(crate) nbt: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct PredicateSample {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) nbt: Option<String>,
}

#[derive(Clone, Copy, Debug)]
enum At {
    Entry(usize),
    TypedId,
}

struct Position {
    component: String,
    value: NbtTag,
    table: NameTable,
    at: At,
}

pub(crate) fn nbt_of(hex: &str) -> NbtTag {
    let bytes = unhex(hex);
    NbtTag::decode(&mut &bytes[..]).expect("a sample is network NBT")
}

pub(crate) struct Entries {
    pub(crate) seen: Vec<NameTable>,
    pub(crate) names: Vec<(NameTable, String)>,
    pub(crate) components: Vec<ComponentType>,
    replace: Option<(usize, String)>,
}

impl SavedSink for Entries {
    fn keeps(&mut self, _: NameTable, _: mcrs_minecraft_nbt::TagRef<'_>) -> bool {
        true
    }

    fn stack(&mut self, _: Option<&str>, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &str) -> Option<mcrs_minecraft_nbt::TagString> {
        None
    }

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, kind: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        self.components.push(kind);
        Ok(())
    }

    fn text(&mut self, _: &mut NbtTag, _: TextPlace) -> Result<(), ShapeError> {
        Ok(())
    }

    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        if let Some((at, replacement)) = &self.replace
            && *at == self.seen.len()
        {
            *name = NbtTag::from(replacement.clone());
        }
        self.seen.push(table);
        if let NbtTag::String(name) = name {
            self.names.push((table, name.to_string()));
        }
        Ok(())
    }
}

pub(crate) fn component_type(name: &str) -> ComponentType {
    let at = registry(NATIVE, "minecraft:data_component_type")
        .iter()
        .position(|key| key == name)
        .unwrap_or_else(|| panic!("{name} is a native component"));
    ComponentType(u16::try_from(at).unwrap())
}

pub(crate) struct Named {
    pub(crate) names: Vec<(NameTable, String)>,
    pub(crate) components: Vec<ComponentType>,
}

pub(crate) fn named(root: NodeId, value: &mut NbtTag) -> Option<Named> {
    let mut sink = Entries {
        seen: Vec::new(),
        names: Vec::new(),
        components: Vec::new(),
        replace: None,
    };
    walk_saved(SHAPES, root, value, report_names().unwrap(), &mut sink).ok()?;
    Some(Named {
        names: sink.names,
        components: sink.components,
    })
}

pub(crate) fn entries(
    component: &str,
    value: &mut NbtTag,
    replace: Option<(usize, String)>,
) -> Vec<NameTable> {
    let root = SHAPES
        .component_root(component_type(component))
        .expect("a component has a root");
    let mut sink = Entries {
        seen: Vec::new(),
        names: Vec::new(),
        components: Vec::new(),
        replace,
    };
    walk_saved(SHAPES, root, value, report_names().unwrap(), &mut sink)
        .unwrap_or_else(|error| panic!("the sample of {component} walks: {error:?}"));
    sink.seen
}

fn typed_root(component: &str) -> Option<NameTable> {
    let root = SHAPES.component_root(component_type(component))?;
    match SHAPES.node(root)? {
        Shape::TypedNbt(table) => Some(*table),
        _ => None,
    }
}

pub(crate) static FIXTURE: LazyLock<Fixture> = LazyLock::new(|| {
    let text = std::fs::read("../../../../docs/spec/fixtures/item-component-samples.json").unwrap();
    serde_json::from_slice(&text).unwrap()
});

static POSITIONS: LazyLock<Vec<Position>> = LazyLock::new(|| {
    let samples = FIXTURE.samples.iter().flat_map(|(component, samples)| {
        samples
            .iter()
            .filter_map(move |sample| Some((component.clone(), sample.nbt.as_ref()?)))
    });
    let predicates = FIXTURE
        .predicates
        .values()
        .flatten()
        .filter_map(|sample| Some((sample.kind.clone(), sample.nbt.as_ref()?)));
    let mut positions = Vec::new();
    for (component, nbt) in samples.chain(predicates) {
        let mut value = nbt_of(nbt);
        for (at, table) in entries(&component, &mut value, None)
            .into_iter()
            .enumerate()
        {
            positions.push(Position {
                component: component.clone(),
                value: value.clone(),
                table,
                at: At::Entry(at),
            });
        }
        if let Some(table) = typed_root(&component) {
            positions.push(Position {
                component,
                value,
                table,
                at: At::TypedId,
            });
        }
    }
    positions
});

pub(crate) static SAMPLES: LazyLock<BTreeMap<String, NbtTag>> = LazyLock::new(|| {
    FIXTURE
        .samples
        .iter()
        .filter_map(|(component, samples)| {
            let nbt = samples.iter().find_map(|sample| sample.nbt.as_ref())?;
            Some((component.clone(), nbt_of(nbt)))
        })
        .collect()
});

static STICK_DEFAULTS: LazyLock<BTreeMap<String, Box<RawValue>>> = LazyLock::new(|| {
    let path = "../../../../assets/mcrs/protocol_translation/778/item_defaults.json";
    let text = std::fs::read(path).unwrap();
    let mut items: BTreeMap<String, BTreeMap<String, Box<RawValue>>> =
        serde_json::from_slice(&text).unwrap();
    items.remove(STICK).unwrap()
});

type Registries = BTreeMap<String, Vec<String>>;

pub(crate) static REGISTRIES: LazyLock<BTreeMap<i32, Registries>> = LazyLock::new(|| {
    (769..=NATIVE)
        .map(|protocol| {
            let names = wire_names::of(Schema::of(protocol).unwrap(), "registries.json");
            (protocol, names.clone())
        })
        .collect()
});

pub(crate) fn registry(protocol: i32, name: &str) -> &'static [String] {
    let registries = &REGISTRIES[&protocol];
    let renamed = || {
        registries
            .get(SUB_PREDICATE_TYPES)
            .filter(|_| name == PREDICATE_TYPES)
    };
    registries
        .get(name)
        .or_else(renamed)
        .map_or(&[], Vec::as_slice)
}

fn source_only(client: i32, table: NameTable) -> Vec<&'static str> {
    let name = table.registry().to_string();
    let held: BTreeSet<&str> = registry(client, &name).iter().map(String::as_str).collect();
    registry(NATIVE, &name)
        .iter()
        .map(String::as_str)
        .filter(|key| !held.contains(key))
        .collect()
}

fn boundary_name(client: i32, table: NameTable) -> Option<&'static str> {
    let lacked = source_only(client, table);
    let above: BTreeSet<&str> = registry(client + 1, &table.registry().to_string())
        .iter()
        .map(String::as_str)
        .collect();
    lacked
        .iter()
        .find(|key| above.contains(*key))
        .or_else(|| lacked.first())
        .copied()
}

static DATA: LazyLock<Vec<String>> = LazyLock::new(|| {
    (0..DATA_NAMES)
        .map(|at| format!("mcrs:data_{at}"))
        .collect()
});

pub(crate) struct ClientNames(i32);

impl ClientNames {
    fn list(&self, table: NameTable) -> &'static [String] {
        let name = table.registry().to_string();
        if REGISTRIES[&NATIVE].contains_key(&name) {
            registry(self.0, &name)
        } else {
            &DATA
        }
    }
}

impl NameIds for ClientNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let name = name.to_string();
        let at = self.list(table).iter().position(|key| *key == name);
        match at {
            Some(at) => u16::try_from(at).ok(),
            None => (!REGISTRIES[&NATIVE].contains_key(&table.registry().to_string())).then_some(0),
        }
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        report_names().unwrap().tag_id(table, name)
    }
}

impl IdNames for ClientNames {
    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let key = self.list(table).get(usize::from(id))?;
        ResourceLocation::read(key).ok()
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        report_names().unwrap().tag_name(table, id)
    }
}

pub(crate) fn compound(entries: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in entries {
        compound.insert(name, value);
    }
    NbtTag::Compound(compound)
}

pub(crate) fn string(value: &str) -> NbtTag {
    NbtTag::from(value.to_owned())
}

#[derive(Clone)]
pub(crate) struct Stack {
    pub(crate) id: String,
    pub(crate) components: Vec<(String, NbtTag)>,
    pub(crate) removed: Vec<String>,
}

impl Stack {
    pub(crate) fn of(component: &str, value: NbtTag) -> Self {
        Self {
            id: STICK.to_owned(),
            components: vec![(component.to_owned(), value)],
            removed: Vec::new(),
        }
    }

    pub(crate) fn bare(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            components: Vec::new(),
            removed: Vec::new(),
        }
    }

    pub(crate) fn patch(&self) -> Option<NbtTag> {
        if self.components.is_empty() && self.removed.is_empty() {
            return None;
        }
        let mut patch = NbtCompound::new();
        for (component, value) in &self.components {
            patch.insert(component, value.clone());
        }
        for component in &self.removed {
            patch.insert(format!("!{component}"), compound(Vec::new()));
        }
        Some(NbtTag::Compound(patch))
    }

    pub(crate) fn nbt(&self, slot: Option<i8>) -> NbtTag {
        let mut entries = Vec::new();
        if let Some(slot) = slot {
            entries.push(("Slot", NbtTag::Byte(slot)));
        }
        entries.extend([("id", string(&self.id)), ("count", NbtTag::Int(1))]);
        if let Some(patch) = self.patch() {
            entries.push(("components", patch));
        }
        compound(entries)
    }

    pub(crate) fn wire(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        VarInt(1).encode(&mut out).unwrap();
        VarInt(native_id("minecraft:item", &self.id)?)
            .encode(&mut out)
            .unwrap();
        VarInt(i32::try_from(self.components.len()).unwrap())
            .encode(&mut out)
            .unwrap();
        VarInt(i32::try_from(self.removed.len()).unwrap())
            .encode(&mut out)
            .unwrap();
        for (component, value) in &self.components {
            let kind = component_type(component);
            VarInt(i32::from(kind.0)).encode(&mut out).unwrap();
            if component == LOCK || component == CUSTOM_DATA {
                value.encode(&mut out).unwrap();
            } else {
                wire_value(kind, value, &mut out)?;
            }
        }
        for component in &self.removed {
            VarInt(i32::from(component_type(component).0))
                .encode(&mut out)
                .unwrap();
        }
        Some(out)
    }
}

fn wire_value(kind: ComponentType, tag: &NbtTag, out: &mut Vec<u8>) -> Option<()> {
    let names = report_names().unwrap();
    let mut value = Vec::new();
    let seed = SavedSeed::new(SHAPES, kind, names, &mut value)?;
    serde::de::DeserializeSeed::deserialize(seed, TagDeserializer(tag.clone())).ok()?;
    write_wire(&SHAPES, kind, &value, names, out).ok()
}

fn native_id(name: &str, key: &str) -> Option<i32> {
    let at = registry(NATIVE, name)
        .iter()
        .position(|other| other == key)?;
    i32::try_from(at).ok()
}

pub(crate) struct Case {
    pub(crate) component: String,
    pub(crate) name: String,
    pub(crate) table: NameTable,
    pub(crate) path: String,
    pub(crate) stack: Stack,
    pub(crate) predicates: Option<NbtTag>,
}

fn path_to(tag: TagRef<'_>, name: &str, path: &mut String) -> bool {
    let wanted = |key: &str| key.strip_prefix('!').unwrap_or(key) == name;
    match tag {
        TagRef::String(value) => wanted(&value.as_str()),
        TagRef::List(list) => list.iter().enumerate().any(|(at, child)| {
            let kept = path.len();
            write!(path, "[{at}]").unwrap();
            let found = path_to(child, name, path);
            if !found {
                path.truncate(kept);
            }
            found
        }),
        TagRef::Compound(map) => map.iter().any(|(key, child)| {
            let kept = path.len();
            write!(path, ".{key}").unwrap();
            let found = wanted(&key.as_str()) || path_to(child, name, path);
            if !found {
                path.truncate(kept);
            }
            found
        }),
        _ => false,
    }
}

pub(crate) fn predicates_of(value: TagRef<'_>) -> Option<NbtTag> {
    match value {
        TagRef::Compound(map) => map.get("predicates").map(TagRef::to_tag),
        TagRef::List(list) => list.iter().find_map(predicates_of),
        _ => None,
    }
}

fn placed(position: &Position, name: &str) -> Case {
    let mut value = position.value.clone();
    match position.at {
        At::Entry(at) => {
            entries(&position.component, &mut value, Some((at, name.to_owned())));
        }
        At::TypedId => {
            if let NbtTag::Compound(map) = &mut value {
                map.insert("id", string(name));
            }
        }
    }
    let mut path = position.component.clone();
    path_to(value.view(), name, &mut path);
    Case {
        component: position.component.clone(),
        name: name.to_owned(),
        table: position.table,
        path,
        predicates: predicates_of(value.view()),
        stack: Stack::of(&position.component, value),
    }
}

fn keyed(pick: impl Fn(NameTable) -> Vec<&'static str>) -> Vec<Case> {
    let case = |component: &str, table, name: &str, path: &str, stack| Case {
        component: component.to_owned(),
        name: name.to_owned(),
        table,
        path: path.to_owned(),
        stack,
        predicates: None,
    };
    let mut cases = Vec::new();
    for name in pick(NameTable::Item) {
        cases.push(case("id", NameTable::Item, name, "id", Stack::bare(name)));
    }
    for name in pick(NameTable::DataComponentType) {
        if let Some(value) = SAMPLES.get(name) {
            cases.push(case(
                "key",
                NameTable::DataComponentType,
                name,
                "components",
                Stack::of(name, value.clone()),
            ));
        }
        let mut removal = Stack::bare(STICK);
        removal.removed.push(name.to_owned());
        cases.push(case(
            "removal",
            NameTable::DataComponentType,
            name,
            "components.!",
            removal,
        ));
    }
    for name in pick(NameTable::DataComponentPredicateType) {
        let mut predicate = case(
            "predicate",
            NameTable::DataComponentPredicateType,
            name,
            "predicates",
            Stack::bare(STICK),
        );
        predicate.predicates = Some(compound(vec![(name, compound(Vec::new()))]));
        cases.push(predicate);
    }
    cases
}

pub(crate) fn lock_of(case: &Case) -> NbtTag {
    let mut lock = NbtCompound::new();
    if case.stack.id != STICK {
        lock.insert("items", NbtTag::from(vec![string(&case.stack.id)]));
    }
    if let Some(predicates) = &case.predicates {
        lock.insert("predicates", predicates.clone());
    } else if let Some(patch) = case.stack.patch() {
        lock.insert("components", patch);
    }
    NbtTag::Compound(lock)
}

pub(crate) fn hover_text(stack: &Stack) -> NbtTag {
    let mut hover = stack.nbt(None);
    if let NbtTag::Compound(entries) = &mut hover {
        entries.insert("action", string("show_item"));
    }
    compound(vec![("text", string("x")), ("hover_event", hover)])
}

pub(crate) struct Sent {
    pub(crate) packet: &'static str,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn sent(carrier: Carrier, case: &Case) -> Option<Sent> {
    let mut body = Vec::new();
    let (packet, id) = match carrier {
        Carrier::Wire | Carrier::Container | Carrier::Lock => {
            let stack = match carrier {
                Carrier::Wire => case.stack.clone(),
                Carrier::Container => {
                    let held = compound(vec![
                        ("slot", NbtTag::Int(0)),
                        ("item", case.stack.nbt(None)),
                    ]);
                    Stack::of(CONTAINER, NbtTag::from(vec![held]))
                }
                _ => Stack::of(LOCK, lock_of(case)),
            };
            body = stack.wire()?;
            ("set_cursor_item", play_clientbound::SET_CURSOR_ITEM)
        }
        Carrier::Hover => {
            hover_text(&case.stack).encode(&mut body).unwrap();
            false.encode(&mut body).unwrap();
            ("system_chat", play_clientbound::SYSTEM_CHAT)
        }
        Carrier::Dialog => {
            let element = compound(vec![
                ("type", string("minecraft:item")),
                ("item", case.stack.nbt(None)),
            ]);
            let dialog = compound(vec![
                ("type", string("minecraft:notice")),
                ("title", string("t")),
                ("body", element),
            ]);
            VarInt(0).encode(&mut body).unwrap();
            dialog.encode(&mut body).unwrap();
            ("show_dialog", play_clientbound::SHOW_DIALOG)
        }
        Carrier::BlockEntity => {
            0i64.encode(&mut body).unwrap();
            VarInt(native_id("minecraft:block_entity_type", "minecraft:chest")?)
                .encode(&mut body)
                .unwrap();
            let items = NbtTag::from(vec![case.stack.nbt(Some(0))]);
            compound(vec![("Items", items)]).encode(&mut body).unwrap();
            ("block_entity_data", play_clientbound::BLOCK_ENTITY_DATA)
        }
    };
    let mut framed = Vec::new();
    VarInt(id).encode(&mut framed).unwrap();
    framed.extend(body);
    Some(Sent {
        packet,
        body: framed,
    })
}

pub(crate) struct Client {
    protocol: i32,
    layouts: &'static Layouts,
    transform: Transform,
    buffers: TranslationBuffers,
}

impl Client {
    pub(crate) fn new(protocol: i32) -> Self {
        let profile = older_profiles()
            .find(|profile| profile.protocol() == protocol)
            .unwrap();
        Self {
            protocol,
            layouts: layouts(protocol).unwrap(),
            transform: joined(profile, 0),
            buffers: TranslationBuffers::default(),
        }
    }

    pub(crate) fn translate(&mut self, packet: &[u8]) -> Result<Vec<Vec<u8>>, TransformFault> {
        let mut records = BytesMut::new();
        let translated =
            self.transform
                .outbound(packet, Subjects::Any, &mut records, &mut self.buffers)?;
        self.transform.take_outbound_fact();
        self.transform.take_outbound_fact();
        let queued = match translated {
            Translated::Unchanged => vec![packet.to_vec()],
            Translated::Written => records_of(&records)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect(),
        };
        let mut sent = Vec::new();
        for record in queued {
            if split(&record).0 >= 0 {
                sent.push(record);
                continue;
            }
            let mut written = BytesMut::new();
            let translated = self
                .transform
                .frame(&record, &mut written, &mut self.buffers)?;
            match translated {
                Translated::Unchanged => sent.push(record),
                Translated::Written => {
                    sent.extend(records_of(&written).into_iter().map(<[u8]>::to_vec));
                }
            }
        }
        Ok(sent)
    }

    pub(crate) fn receive(
        &mut self,
        id: i32,
        body: Vec<u8>,
    ) -> Result<Vec<(i32, Vec<u8>)>, TransformFault> {
        let frame = PacketFrame {
            id,
            body: Bytes::from(body),
        };
        let mut out = Vec::new();
        let translated = self
            .transform
            .inbound(&frame, &mut out, &mut self.buffers)?;
        Ok(match translated {
            Translated::Unchanged => vec![(id, frame.body.to_vec())],
            Translated::Written => out
                .into_iter()
                .map(|frame| (frame.id, frame.body.to_vec()))
                .collect(),
        })
    }

    pub(crate) fn counters(&self) -> Counters {
        self.transform.counters().unwrap_or_default()
    }

    pub(crate) fn lost_since(&self, before: &Counters) -> bool {
        let after = self.transform.counters().unwrap_or_default();
        let loss = after.since(before);
        loss != Counters {
            translated: loss.translated,
            ..Counters::default()
        }
    }
}

struct Output<'c> {
    protocol: i32,
    layouts: &'c Layouts,
    name: &'c str,
    table: NameTable,
    values: usize,
    patched: usize,
    items: usize,
    kept: bool,
    found: Vec<(Kind, String)>,
}

impl<'c> Output<'c> {
    fn new(protocol: i32, layouts: &'c Layouts, name: &'c str, table: NameTable) -> Self {
        Self {
            protocol,
            layouts,
            name,
            table,
            values: 0,
            patched: 0,
            items: 0,
            kept: false,
            found: Vec::new(),
        }
    }

    fn value_of(&mut self, table: NameTable) {
        self.values += usize::from(table == self.table);
    }

    fn unknown(&mut self, table: NameTable, name: &str) {
        let registry_name = table.registry().to_string();
        let full = ResourceLocation::read(name).map(|name| name.to_string());
        let known = full.is_ok_and(|full| {
            !REGISTRIES[&NATIVE].contains_key(&registry_name)
                || registry(self.protocol, &registry_name).contains(&full)
        });
        if !known {
            self.leak(format!("sends {name} of {registry_name}"));
        }
    }

    fn leak(&mut self, message: String) {
        self.found.push((Kind::Leak, message));
    }

    fn unreadable(&mut self, message: String) {
        self.found.push((Kind::Unreadable, message));
    }

    fn scan(&mut self, tag: TagRef<'_>) {
        let name = self.name;
        let is_name = |text: &str| text.strip_prefix('!').unwrap_or(text) == name;
        match tag {
            TagRef::String(value) if is_name(&value.as_str()) => {
                self.kept = true;
                self.leak(format!("sends the name {name}"));
            }
            TagRef::List(list) => list.iter().for_each(|child| self.scan(child)),
            TagRef::Compound(map) => {
                for (key, child) in map.iter() {
                    let key = key.as_str();
                    if is_name(&key) {
                        self.kept = true;
                        self.leak(format!("sends the key {name}"));
                    }
                    if key == "id"
                        && self.protocol <= 772
                        && matches!(
                            self.table,
                            NameTable::EntityType | NameTable::BlockEntityType
                        )
                        && matches!(child, TagRef::String(_))
                    {
                        self.values += 1;
                    }
                    if key == "sound_id" {
                        self.value_of(NameTable::SoundEvent);
                    }
                    if !matches!(
                        &*key,
                        CUSTOM_DATA
                            | "custom_data"
                            | "payload"
                            | "sound_id"
                            | ITEM_MODEL
                            | "model"
                            | "asset_id"
                    ) {
                        self.scan(child);
                    }
                }
            }
            _ => {}
        }
    }

    fn hovers(&mut self, tag: TagRef<'_>) {
        match tag {
            TagRef::List(list) => list.iter().for_each(|child| self.hovers(child)),
            TagRef::Compound(map) => {
                if map.get_str("action").as_deref() == Some("show_item") {
                    self.saved_stack(map.get("contents").unwrap_or(tag));
                }
                if map.get_str("type").as_deref() == Some("minecraft:item")
                    && let Some(item) = map.get("item")
                {
                    self.saved_stack(item);
                }
                for (key, child) in map.iter() {
                    if key != CUSTOM_DATA {
                        self.hovers(child);
                    }
                }
            }
            _ => {}
        }
    }

    fn saved_stack(&mut self, stack: TagRef<'_>) {
        let names = ClientNames(self.protocol);
        let mut stack = stack.to_tag();
        let table = self.layouts.stacks;
        if let Err(error) = walk_stack(table, &mut stack, &names, &mut Sink(self)) {
            self.unreadable(format!("sends a stack that does not read: {error:?}"));
        }
    }

    fn nbt(&mut self, tag: TagRef<'_>) {
        self.scan(tag);
        self.hovers(tag);
    }

    fn id(&mut self, table: NameTable, id: i32) {
        self.value_of(table);
        self.items += usize::from(table == NameTable::Item);
        let names = ClientNames(self.protocol);
        let name = u16::try_from(id).ok().and_then(|id| names.name(table, id));
        match name {
            Some(name) if name == self.name => {
                self.kept = true;
                self.leak(format!("sends the id of {}", self.name));
            }
            Some(_) => {}
            None => self.unreadable(format!("sends id {id} of {}", table.registry())),
        }
    }

    fn component(&mut self, kind: ComponentType, mut wire: &[u8], seen: Walked) {
        let table = self.layouts.stacks;
        let lookup = ClientNames(self.protocol);
        let Some(key) =
            registry(self.protocol, "minecraft:data_component_type").get(usize::from(kind.0))
        else {
            return;
        };
        let mut value = Vec::new();
        if key == CUSTOM_DATA || key == ITEM_MODEL || seen.patched {
            return;
        }
        let whole = wire;
        let persistent = DataComponentType::read(key).is_some_and(DataComponentType::is_persistent);
        if key == LOCK {
            match NbtTag::decode(&mut &*whole) {
                Ok(tag) => {
                    let root = table.root_node(ITEM_PREDICATE_ROOT).unwrap();
                    self.saved_value(table, root, key, tag, seen.counted);
                }
                Err(error) => {
                    self.unreadable(format!("sends a {key} that does not read: {error:?}"));
                }
            }
            return;
        }
        if let Err(error) = read_wire(
            &table,
            kind,
            &mut wire,
            VALUE_LEVEL,
            &lookup,
            &mut value,
            &mut Budget::default(),
        ) {
            let nbt = whole.first() == Some(&10);
            let unsupported = matches!(error, ShapeError::BadShape(_)) && (seen.items || nbt);
            if persistent && !unsupported {
                self.unreadable(format!("sends a {key} that does not read: {error:?}"));
            }
            if nbt && let Ok(tag) = NbtTag::decode(&mut &*whole) {
                self.nbt(tag.view());
            }
            return;
        }
        let saved = Saved::at_root(table, RootId::Component(kind), &value, &lookup);
        let Some(Ok(tag)) = saved.filter(|_| persistent).map(|saved| to_nbt_tag(&saved)) else {
            if persistent {
                self.unreadable(format!("sends a {key} that has no saved form"));
            }
            return;
        };
        let root = table.component_root(kind).unwrap();
        self.saved_value(table, root, key, tag, seen.counted);
    }

    fn saved_value(
        &mut self,
        table: ShapeTable,
        root: NodeId,
        key: &str,
        mut tag: NbtTag,
        counted: bool,
    ) {
        let lookup = ClientNames(self.protocol);
        let before = self.values;
        self.nbt(tag.view());
        let values = if counted { before } else { self.values };
        if let Err(error) = walk_saved(table, root, &mut tag, &lookup, &mut Sink(self)) {
            self.unreadable(format!("sends a {key} that does not walk: {error:?}"));
        }
        self.values = values;
    }

    fn wire_stack(&mut self, input: &mut &[u8]) {
        let var = |input: &mut &[u8]| VarInt::decode(input).unwrap().0;
        if var(input) <= 0 {
            return;
        }
        let item = var(input);
        self.id(NameTable::Item, item);
        let table = self.layouts.stacks;
        if let Err(error) = table.patch(input, 0, &mut Ids(self)) {
            self.unreadable(format!("sends a patch that does not read: {error:?}"));
        }
    }

    fn packet(&mut self, name: &str, mut body: &[u8]) {
        let read = |input: &mut &[u8]| NbtTag::decode(input).unwrap();
        match name {
            "set_cursor_item" => self.wire_stack(&mut body),
            "system_chat" => {
                let text = read(&mut body);
                self.nbt(text.view());
            }
            "show_dialog" => {
                VarInt::decode(&mut body).unwrap();
                let dialog = read(&mut body);
                self.nbt(dialog.view());
            }
            "block_entity_data" => {
                body = &body[8..];
                let kind = VarInt::decode(&mut body).unwrap().0;
                let kinds = registry(self.protocol, "minecraft:block_entity_type");
                if usize::try_from(kind).map_or(true, |at| at >= kinds.len()) {
                    self.unreadable(format!("sends block entity type {kind}"));
                }
                let tag = read(&mut body);
                self.scan(tag.view());
                if let NbtTag::Compound(map) = &tag
                    && let Some(items) = map.get_list("Items")
                {
                    for item in items.iter() {
                        self.saved_stack(item);
                        self.hovers(item);
                    }
                }
            }
            other => self.unreadable(format!("has no reader for {other}")),
        }
    }
}

struct Walked {
    patched: bool,
    counted: bool,
    items: bool,
}

struct Ids<'o, 'c>(&'o mut Output<'c>);

impl<'a> WireSink<'a> for Ids<'_, '_> {
    type Mark = ();

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        _form: IdForm,
        _token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.0.id(table, id);
        Ok(id)
    }

    fn component(&mut self, raw: i32, _token: Token<'a>) -> Result<Patch, ShapeError> {
        self.0.patched += 1;
        self.0.id(NameTable::DataComponentType, raw);
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, _component: ComponentType) -> bool {
        true
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<Fate, ShapeError> {
        let start = *input;
        let patched = self.0.patched;
        let values = self.0.values;
        let items = self.0.items;
        let fate = walk.value(root, input, level, self)?;
        let seen = Walked {
            patched: self.0.patched != patched,
            counted: self.0.values != values,
            items: self.0.items != items,
        };
        let wire = &start[..start.len() - input.len()];
        self.0.component(component, wire, seen);
        Ok(fate)
    }

    fn hold(&mut self, _count: Token<'a>) -> Result<(), ShapeError> {
        Ok(())
    }

    fn recount(&mut self, _mark: (), _count: u32) -> Result<(), ShapeError> {
        Ok(())
    }

    fn cut(&mut self, _from: &'a [u8], _to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        Ok(())
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        let tag = token_tag(token)?;
        self.0.nbt(tag.view());
        Ok(())
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<Fate, ShapeError> {
        let mut tag = token_tag(nbt)?;
        self.0.nbt(tag.view());
        let table = self.0.layouts.stacks;
        if let Some(root) = saved_root(table, table, node) {
            let names = ClientNames(self.0.protocol);
            walk_saved(table, root, &mut tag, &names, &mut Sink(self.0))?;
        }
        Ok(Fate::Kept)
    }
}

fn token_tag(token: Token<'_>) -> Result<NbtTag, ShapeError> {
    let mut bytes = &token.at[..token.at.len() - token.rest.len()];
    NbtTag::decode(&mut bytes).map_err(|_| ShapeError::Malformed)
}

struct Sink<'o, 'c>(&'o mut Output<'c>);

impl SavedSink for Sink<'_, '_> {
    fn keeps(&mut self, _: NameTable, _: mcrs_minecraft_nbt::TagRef<'_>) -> bool {
        true
    }

    fn stack(&mut self, _: Option<&str>, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &str) -> Option<mcrs_minecraft_nbt::TagString> {
        None
    }

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, _: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        self.0.value_of(table);
        if let NbtTag::String(name) = name {
            self.0.unknown(table, name);
        }
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag, _: TextPlace) -> Result<(), ShapeError> {
        self.0.hovers(text.view());
        Ok(())
    }

    fn set_losses(&mut self, _: u64) {
        self.0
            .unreadable("sends a component map entry that does not read".to_string());
    }
}

fn values_of(packet: &str, input: &[u8], case: &Case) -> usize {
    let native = layouts(NATIVE).unwrap();
    let mut read = Output::new(NATIVE, native, &case.name, case.table);
    read.packet(packet, split(input).1);
    read.values
}

fn keeps_meaning(protocol: i32, case: &Case) -> bool {
    match case.path.as_str() {
        "components.!" => STICK_DEFAULTS.get(&case.name).is_none_or(|value| {
            serde_json::from_str::<BTreeMap<String, IgnoredAny>>(value.get())
                .is_ok_and(|entries| entries.is_empty())
        }),
        "minecraft:equippable.shearing_sound" => protocol < 771,
        path => path.starts_with("minecraft:tooltip_display.hidden_components"),
    }
}

#[derive(Default)]
struct Report {
    failures: BTreeMap<Gap, Vec<String>>,
    setup: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Gap {
    kind: Kind,
    registry: String,
    path: String,
    carrier: Carrier,
    client: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Uncounted,
    Leak,
    Unreadable,
    Fault,
}

fn normalized(path: &str, name: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
        rest = rest.trim_start_matches(|digit: char| digit.is_ascii_digit());
    }
    out.push_str(rest);
    if let Some(head) = out.strip_suffix(name)
        && head.ends_with('.')
    {
        out = format!("{head}N");
    }
    let mut out = out.replace("minecraft:", "");
    for (from, to) in [
        ("pot_decorations.back.", "pot_decorations.*."),
        ("pot_decorations.right.", "pot_decorations.*."),
        ("map_decorations.a.", "map_decorations.*."),
        ("map_decorations.b.", "map_decorations.*."),
    ] {
        out = out.replace(from, to);
    }
    out
}

impl Report {
    fn run(&mut self, client: &mut Client, carrier: Carrier, case: &Case) {
        let Some(input) = sent(carrier, case) else {
            if case.component != "removal" {
                self.setup
                    .push(format!("{carrier:?} {} {}", case.path, case.name));
            }
            return;
        };
        let before = client.transform.counters().unwrap_or_default();
        let translated = client.translate(&input.body);
        let lost = client.lost_since(&before);
        let mut output = Output::new(client.protocol, client.layouts, &case.name, case.table);
        let records = translated.unwrap_or_else(|error| {
            output
                .found
                .push((Kind::Fault, format!("ends with {error:?}")));
            Vec::new()
        });
        let schema = Schema::of(client.protocol).unwrap();
        let names = &wire_names::of(schema, "packets.json")["play/clientbound"];
        for record in &records {
            let (id, body) = split(record);
            let name = usize::try_from(id).ok().and_then(|at| names.get(at));
            if name.and_then(|name| name.strip_prefix("minecraft:")) != Some(input.packet) {
                output.unreadable(format!("sends packet {id} {name:?}"));
                continue;
            }
            if let Some(layout) =
                client
                    .layouts
                    .packet(ConnectionState::Game, PacketSide::Clientbound, id)
                && let Err(error) =
                    Walker::new(client.layouts.stacks, |_| {}).body(&layout.layout, body)
            {
                output.unreadable(format!("sends a bad {}: {error}", input.packet));
                continue;
            }
            output.packet(input.packet, body);
        }
        let direct = case.table == NameTable::SoundEvent
            && records
                .iter()
                .any(|record| holds(record, case.name.as_bytes()));
        if !output.kept
            && !direct
            && !lost
            && !keeps_meaning(client.protocol, case)
            && !(carrier == Carrier::Lock
                && case.predicates.is_some()
                && !REGISTRIES[&client.protocol].contains_key(PREDICATE_TYPES))
            && output.found.is_empty()
            && output.values < values_of(input.packet, &input.body, case)
        {
            let message = "loses the name with no counter".to_owned();
            output.found.push((Kind::Uncounted, message));
        }
        if let Some(kind) = output.found.iter().map(|(kind, _)| *kind).max() {
            let mut found: Vec<String> = output.found.into_iter().map(|(_, text)| text).collect();
            found.sort();
            found.dedup();
            let message = format!(
                "client {} {carrier:?} {} {} {} {}: {}",
                client.protocol,
                case.component,
                case.table.registry(),
                case.path,
                case.name,
                found.join("; ")
            );
            let registry = case.table.registry().to_string();
            let gap = Gap {
                kind,
                registry: registry.replace("minecraft:", ""),
                path: normalized(&case.path, &case.name),
                carrier,
                client: client.protocol,
            };
            self.failures.entry(gap).or_default().push(message);
        }
    }

    fn check(self, every_row_occurs: bool) {
        let listed: BTreeSet<Gap> = GAPS
            .iter()
            .flat_map(|(kind, registry, path, carriers, clients)| {
                carriers.iter().flat_map(move |carrier| {
                    let first = carrier.first_client().max(*clients.start());
                    (first..=*clients.end()).map(move |client| Gap {
                        kind: *kind,
                        registry: (*registry).to_owned(),
                        path: (*path).to_owned(),
                        carrier: *carrier,
                        client,
                    })
                })
            })
            .collect();
        let mut messages: Vec<String> = self
            .failures
            .iter()
            .filter(|(gap, _)| gap.kind == Kind::Fault || !listed.contains(gap))
            .map(|(gap, failures)| format!("{gap:?} ({} cases): {}", failures.len(), failures[0]))
            .collect();
        if every_row_occurs {
            messages.extend(
                listed
                    .iter()
                    .filter(|gap| !self.failures.contains_key(gap))
                    .map(|gap| format!("the listed gap {gap:?} no longer occurs")),
            );
        }
        messages.extend(self.setup.iter().map(|setup| format!("no input: {setup}")));
        assert!(messages.is_empty(), "{}", messages.join("\n"));
    }
}

type Row = (
    Kind,
    &'static str,
    &'static str,
    &'static [Carrier],
    RangeInclusive<i32>,
);

const W: Carrier = Carrier::Wire;
const CO: Carrier = Carrier::Container;
const L: Carrier = Carrier::Lock;
const H: Carrier = Carrier::Hover;
const D: Carrier = Carrier::Dialog;
const B: Carrier = Carrier::BlockEntity;

const GAPS: &[Row] = &[
    (
        Kind::Leak,
        "block_entity_type",
        "block_entity_data.id",
        &[W, CO, H, D, B],
        769..=772,
    ),
    (
        Kind::Leak,
        "block_entity_type",
        "block_entity_data.id",
        &[L],
        769..=772,
    ),
    (
        Kind::Leak,
        "entity_type",
        "entity_data.id",
        &[W, CO, H, D, B],
        769..=772,
    ),
    (Kind::Leak, "entity_type", "entity_data.id", &[L], 769..=772),
    (
        Kind::Uncounted,
        "entity_type",
        "equippable.allowed_entities[]",
        &[W, CO],
        769..=769,
    ),
];

fn cases(pick: impl Fn(NameTable) -> Vec<&'static str>) -> impl Iterator<Item = Case> {
    let placed: Vec<Case> = POSITIONS
        .iter()
        .flat_map(|position| {
            pick(position.table)
                .into_iter()
                .map(move |name| placed(position, name))
        })
        .collect();
    keyed(&pick).into_iter().chain(placed)
}

fn run(protocol: i32, pick: impl Fn(NameTable) -> Vec<&'static str>) -> Report {
    let mut report = Report::default();
    let mut client = Client::new(protocol);
    for case in cases(pick) {
        for carrier in CARRIERS {
            if protocol < carrier.first_client() {
                continue;
            }
            report.run(&mut client, carrier, &case);
        }
    }
    report
}

fn run_older(pick: impl Fn(i32, NameTable) -> Vec<&'static str> + Sync) -> Report {
    let pick = &pick;
    std::thread::scope(|scope| {
        let clients: Vec<_> = (769..NATIVE)
            .map(|protocol| scope.spawn(move || run(protocol, |table| pick(protocol, table))))
            .collect();
        let mut report = Report::default();
        for client in clients {
            let found = client.join().unwrap();
            for (gap, failures) in found.failures {
                report.failures.entry(gap).or_default().extend(failures);
            }
            report.setup.extend(found.setup);
        }
        report
    })
}

#[test]
fn no_name_that_an_older_client_lacks_leaves_the_translator() {
    let report = run_older(|client, table| boundary_name(client, table).into_iter().collect());
    report.check(false);
}

const TAKES_COMPONENT_TESTS: i32 = 774;

fn configured(protocol: i32, entries: &[(&str, NbtTag)]) -> Vec<(String, NbtTag)> {
    let profile = older_profiles()
        .find(|profile| profile.protocol() == protocol)
        .unwrap();
    let mut client = Client::new(protocol);
    client.transform = Selector::default().select(profile).unwrap();
    for record in CAPTURE.iter() {
        if record.clientbound && record.state == LOGIN {
            client.translate(&record.packet).unwrap();
        }
    }
    let mut packet = Vec::new();
    VarInt(configuration_clientbound::REGISTRY_DATA)
        .encode(&mut packet)
        .unwrap();
    let data = ClientboundRegistryData {
        registry: ResourceLocation::parse("minecraft:enchantment").unwrap(),
        entries: entries
            .iter()
            .map(|(id, data)| Entry {
                id: ResourceLocation::parse(id).unwrap(),
                data: Some(Cow::Borrowed(data)),
            })
            .collect(),
    };
    data.encode(&mut packet).unwrap();
    let mut records = client.translate(&packet).unwrap();
    let mut finish = Vec::new();
    VarInt(configuration_clientbound::FINISH_CONFIGURATION)
        .encode(&mut finish)
        .unwrap();
    records.extend(client.translate(&finish).unwrap());
    let schema = Schema::of(protocol).unwrap();
    let names = &wire_names::of(schema, "packets.json")["configuration/clientbound"];
    let body = records
        .iter()
        .map(|record| split(record))
        .find(|(id, _)| names[usize::try_from(*id).unwrap()] == "minecraft:registry_data")
        .unwrap()
        .1;
    ClientboundRegistryData::decode(&mut &body[..])
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| (entry.id.to_string(), entry.data.unwrap().into_owned()))
        .collect()
}

fn lacked_tests(client: i32) -> Vec<&'static str> {
    let older: BTreeSet<&str> = registry(client, PREDICATE_TYPES)
        .iter()
        .chain(
            (client >= TAKES_COMPONENT_TESTS)
                .then(|| registry(client, COMPONENT_TYPES))
                .into_iter()
                .flatten(),
        )
        .map(String::as_str)
        .collect();
    let native: BTreeSet<&str> = registry(NATIVE, PREDICATE_TYPES)
        .iter()
        .chain(registry(NATIVE, COMPONENT_TYPES))
        .map(String::as_str)
        .filter(|name| !older.contains(name))
        .collect();
    native.into_iter().collect()
}

#[test]
fn a_registry_body_loses_each_test_that_an_older_client_cannot_name() {
    let damage = || {
        let range = compound(vec![("durability", NbtTag::Int(3))]);
        ("minecraft:damage", range)
    };
    for protocol in 769..NATIVE {
        let lacked = lacked_tests(protocol);
        let entries: Vec<(&str, NbtTag)> = lacked
            .iter()
            .map(|name| {
                let tests = compound(vec![(*name, compound(Vec::new())), damage()]);
                (*name, compound(vec![("predicates", tests)]))
            })
            .collect();
        let got = configured(protocol, &entries);
        let kept = compound(vec![("predicates", compound(vec![damage()]))]);
        let expected: Vec<(String, NbtTag)> = lacked
            .iter()
            .map(|name| ((*name).to_owned(), kept.clone()))
            .collect();
        assert_eq!(got, expected, "client {protocol}");
    }
}

mod exhaustive {
    use super::*;

    #[test]
    fn no_source_only_name_leaves_the_translator_in_any_position() {
        let report = run_older(source_only);
        report.check(true);
    }
}

fn probe(client: i32) -> NbtTag {
    let names = [
        NameTable::Item,
        NameTable::DataComponentType,
        NameTable::EntityType,
        NameTable::SoundEvent,
        NameTable::MobEffect,
        NameTable::Block,
        NameTable::Attribute,
    ]
    .into_iter()
    .filter_map(|table| boundary_name(client, table))
    .map(string)
    .collect::<Vec<_>>();
    compound(vec![
        ("id", names[0].clone()),
        ("probe", NbtTag::from(names)),
    ])
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn custom_data_and_a_custom_click_payload_leave_byte_equal() {
    let mut failures = Vec::new();
    for protocol in 769..NATIVE {
        let mut client = Client::new(protocol);
        let value = probe(protocol);
        let mut bytes = Vec::new();
        value.encode(&mut bytes).unwrap();
        let case = Case {
            component: CUSTOM_DATA.to_owned(),
            name: String::new(),
            table: NameTable::Item,
            path: CUSTOM_DATA.to_owned(),
            stack: Stack::of(CUSTOM_DATA, value.clone()),
            predicates: None,
        };
        for carrier in CARRIERS {
            if protocol < carrier.first_client() {
                continue;
            }
            let input = sent(carrier, &case).unwrap();
            let records = client.translate(&input.body).unwrap();
            if !records.iter().any(|record| holds(record, &bytes[1..])) {
                failures.push(format!("client {protocol} {carrier:?} changes custom_data"));
            }
        }
        if protocol < 771 {
            continue;
        }
        let click = compound(vec![
            ("action", string("custom")),
            ("id", string("mcrs:probe")),
            ("payload", value),
        ]);
        let text = compound(vec![("text", string("x")), ("click_event", click)]);
        let mut packet = Vec::new();
        VarInt(play_clientbound::SYSTEM_CHAT)
            .encode(&mut packet)
            .unwrap();
        text.encode(&mut packet).unwrap();
        false.encode(&mut packet).unwrap();
        if !client
            .translate(&packet)
            .unwrap()
            .iter()
            .any(|record| holds(record, &bytes[1..]))
        {
            failures.push(format!("client {protocol} changes a custom click payload"));
        }
        let case = Case {
            stack: Stack::of(CUSTOM_NAME, text),
            ..case
        };
        for carrier in [Carrier::Hover, Carrier::BlockEntity] {
            let input = sent(carrier, &case).unwrap();
            let records = client.translate(&input.body).unwrap();
            if !records.iter().any(|record| holds(record, &bytes[1..])) {
                failures.push(format!(
                    "client {protocol} {carrier:?} changes a payload in a custom name"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn nbt_bytes(tag: &NbtTag) -> Vec<u8> {
    let mut bytes = Vec::new();
    tag.encode(&mut bytes).unwrap();
    bytes
}

fn replaced(haystack: &[u8], needle: &[u8], with: &[u8]) -> Vec<u8> {
    let at = haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    let rest = &haystack[at + needle.len()..];
    [&haystack[..at], with, rest].concat()
}

fn predicated(kind: &str, value: NbtTag) -> [Stack; 3] {
    let holder = compound(vec![("predicates", compound(vec![(kind, value)]))]);
    let can_break = Stack::of("minecraft:can_break", holder.clone());
    let held = compound(vec![
        ("slot", NbtTag::Int(0)),
        ("item", can_break.nbt(None)),
    ]);
    let container = Stack::of(CONTAINER, NbtTag::from(vec![held]));
    [can_break, container, Stack::of(LOCK, holder)]
}

pub(crate) fn cursor_item(stack: &Stack) -> Vec<u8> {
    let mut packet = Vec::new();
    VarInt(play_clientbound::SET_CURSOR_ITEM)
        .encode(&mut packet)
        .unwrap();
    packet.extend(stack.wire().unwrap());
    packet
}

fn lock_entry(kind: &str, value: &NbtTag) -> Vec<u8> {
    let bytes = nbt_bytes(&compound(vec![(kind, value.clone())]));
    bytes[1..bytes.len() - 1].to_vec()
}

fn predicate_entry(protocol: i32, kind: &str, value: &NbtTag) -> Vec<u8> {
    let types = REGISTRIES[&protocol]
        .get(PREDICATE_TYPES)
        .unwrap_or_else(|| &REGISTRIES[&protocol][SUB_PREDICATE_TYPES]);
    let id = types.iter().position(|name| name == kind).unwrap();
    let mut entry = var_int(i32::try_from(id).unwrap());
    entry.extend(nbt_bytes(value));
    entry
}

#[test]
fn a_block_predicate_of_a_potion_reaches_each_older_client() {
    let potion = "minecraft:swiftness";
    let [potions, marker] = ["minecraft:potion_contents", "minecraft:damage"];
    let newer = compound(vec![("potions", string(potion))]);
    let older = string(potion);
    let damage = compound(vec![("durability", NbtTag::Int(3))]);
    let [can_break, container, lock] = predicated(potions, newer.clone());
    let [can_break_data, container_data, lock_data] = predicated(marker, damage.clone());
    let rows = [
        ("can_break", can_break, can_break_data, false),
        ("container", container, container_data, false),
        ("lock", lock, lock_data, true),
    ];
    for protocol in 769..NATIVE {
        let mut client = Client::new(protocol);
        let mut translate = |stack: &Stack| client.translate(&cursor_item(stack)).unwrap();
        for (row, stack, control, named) in &rows {
            let records = translate(stack);
            let mut expected = translate(control);
            let kept = *named || protocol > 769;
            let value = if protocol < 777 { &older } else { &newer };
            if kept {
                let (data, entry) = if *named {
                    (lock_entry(marker, &damage), lock_entry(potions, value))
                } else {
                    (
                        predicate_entry(protocol, marker, &damage),
                        predicate_entry(protocol, potions, value),
                    )
                };
                for record in &mut expected {
                    *record = replaced(record, &data, &entry);
                }
            }
            assert_eq!(records, expected, "client {protocol} {row}");
            let holds_potion = records
                .iter()
                .any(|record| holds(record, potion.as_bytes()));
            assert_eq!(holds_potion, kept, "client {protocol} {row}");
        }
    }
}

#[test]
fn a_source_only_item_in_a_chunk_does_not_reach_the_newest_older_client() {
    let name = boundary_name(777, NameTable::Item).unwrap();
    let item = Stack::bare(name).nbt(Some(0));
    let mut block_entities = var_int(1);
    block_entities.extend([0, 0, 0]);
    block_entities.extend(var_int(
        native_id("minecraft:block_entity_type", "minecraft:chest").unwrap(),
    ));
    let items = compound(vec![("Items", NbtTag::from(vec![item]))]);
    block_entities.extend(nbt_bytes(&items));
    let session = Selector::default().session(Hop::V777).unwrap();
    let mut pipeline = Pipeline::configured(session, &level_configuration());
    pipeline.pump(&mixed_biome_chunk_with(&block_entities));
    let [(_, chunk)] = &pipeline.sent()[..] else {
        panic!("one chunk");
    };
    assert!(holds(chunk, b"Items"));
    assert!(!holds(chunk, name.as_bytes()));
}
