use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{
    Cut, IdForm, NameLookup, NameTable, NodeId, Patch, Shape, ShapeError, Token, WireCheck,
    WireSink,
};
use mcrs_minecraft_item_shape_codec::{
    Rejected, Saved, SavedPlace, SavedSeed, SavedSink, read_wire, walk_saved, walk_stack,
    write_wire,
};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_nbt::BinaryReadGuard;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{FrameTransform, Subjects, TransformFault, Translated};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{ConnectionState, Decode, Encode, PacketSide, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_field::{EntityDataValue, IdValue};
use mcrs_minecraft_protocol_layout::{Layouts, Walker, layouts};
use mcrs_minecraft_protocol_translation::{Transform, TranslationBuffers};
use mcrs_minecraft_protocol_translation_core::{Counters, Schema};
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;

use crate::capture::{records_of, split};
use crate::pipeline::spawn;
use crate::prepared::older_profiles;
use crate::shared_form::joined;
use crate::wire_names;

const NATIVE: i32 = 778;
const VALUE_LEVEL: u32 = 3;
const DATA_NAMES: usize = 1024;
const STICK: &str = "minecraft:stick";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const LOCK: &str = "minecraft:lock";
const CUSTOM_NAME: &str = "minecraft:custom_name";
const CONTAINER: &str = "minecraft:container";
const ENTITY: i32 = 9001;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Carrier {
    Wire,
    Container,
    Lock,
    Hover,
    CustomName,
    Dialog,
    BlockEntity,
    EntityData,
}

const CARRIERS: [Carrier; 8] = [
    Carrier::Wire,
    Carrier::Container,
    Carrier::Lock,
    Carrier::Hover,
    Carrier::CustomName,
    Carrier::Dialog,
    Carrier::BlockEntity,
    Carrier::EntityData,
];

#[derive(Deserialize)]
struct Fixture {
    samples: BTreeMap<String, Vec<Sample>>,
    predicates: BTreeMap<String, Vec<PredicateSample>>,
}

#[derive(Deserialize)]
struct Sample {
    nbt: Option<String>,
}

#[derive(Deserialize)]
struct PredicateSample {
    #[serde(rename = "type")]
    kind: String,
    nbt: Option<String>,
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

fn nbt_of(hex: &str) -> NbtTag {
    let bytes = unhex(hex);
    without_nbt_budget(|| NbtTag::decode(&mut &bytes[..])).expect("a sample is network NBT")
}

struct Entries {
    seen: Vec<NameTable>,
    replace: Option<(usize, String)>,
}

impl SavedSink for Entries {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        if let Some((at, replacement)) = &self.replace
            && *at == self.seen.len()
        {
            *name = NbtTag::String(replacement.clone());
        }
        self.seen.push(table);
        Ok(())
    }
}

fn component_type(name: &str) -> ComponentType {
    let at = registry(NATIVE, "minecraft:data_component_type")
        .iter()
        .position(|key| key == name)
        .unwrap_or_else(|| panic!("{name} is a native component"));
    ComponentType(u16::try_from(at).unwrap())
}

fn entries(
    component: &str,
    value: &mut NbtTag,
    replace: Option<(usize, String)>,
) -> Vec<NameTable> {
    let root = SHAPES
        .component_root(component_type(component))
        .expect("a component has a root");
    let mut sink = Entries {
        seen: Vec::new(),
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

static POSITIONS: LazyLock<Vec<Position>> = LazyLock::new(|| {
    let text = std::fs::read("../../../../docs/spec/fixtures/item-component-samples.json").unwrap();
    let fixture: Fixture = serde_json::from_slice(&text).unwrap();
    let samples = fixture
        .samples
        .into_iter()
        .flat_map(|(component, samples)| {
            samples
                .into_iter()
                .filter_map(move |sample| Some((component.clone(), sample.nbt?)))
        });
    let predicates = fixture
        .predicates
        .into_values()
        .flatten()
        .filter_map(|sample| Some((sample.kind, sample.nbt?)));
    let mut positions = Vec::new();
    for (component, nbt) in samples.chain(predicates) {
        let mut value = nbt_of(&nbt);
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

static SAMPLES: LazyLock<BTreeMap<String, NbtTag>> = LazyLock::new(|| {
    let text = std::fs::read("../../../../docs/spec/fixtures/item-component-samples.json").unwrap();
    let fixture: Fixture = serde_json::from_slice(&text).unwrap();
    fixture
        .samples
        .into_iter()
        .filter_map(|(component, samples)| {
            let nbt = samples.into_iter().find_map(|sample| sample.nbt)?;
            Some((component, nbt_of(&nbt)))
        })
        .collect()
});

type Registries = BTreeMap<String, Vec<String>>;

static REGISTRIES: LazyLock<BTreeMap<i32, Registries>> = LazyLock::new(|| {
    (769..=NATIVE)
        .map(|protocol| {
            let names = wire_names::of(Schema::of(protocol).unwrap(), "registries.json");
            (protocol, names.clone())
        })
        .collect()
});

fn registry(protocol: i32, name: &str) -> &'static [String] {
    REGISTRIES[&protocol].get(name).map_or(&[], Vec::as_slice)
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

struct ClientNames(i32);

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

impl NameLookup for ClientNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let name = name.to_string();
        let at = self.list(table).iter().position(|key| *key == name);
        match at {
            Some(at) => u16::try_from(at).ok(),
            None => (!REGISTRIES[&NATIVE].contains_key(&table.registry().to_string())).then_some(0),
        }
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let key = self.list(table).get(usize::from(id))?;
        ResourceLocation::read(key).ok()
    }
}

fn compound(entries: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in entries {
        compound.put(name, value);
    }
    NbtTag::Compound(compound)
}

fn string(value: &str) -> NbtTag {
    NbtTag::String(value.to_owned())
}

#[derive(Clone)]
struct Stack {
    id: String,
    components: Vec<(String, NbtTag)>,
    removed: Vec<String>,
}

impl Stack {
    fn of(component: &str, value: NbtTag) -> Self {
        Self {
            id: STICK.to_owned(),
            components: vec![(component.to_owned(), value)],
            removed: Vec::new(),
        }
    }

    fn bare(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            components: Vec::new(),
            removed: Vec::new(),
        }
    }

    fn patch(&self) -> Option<NbtTag> {
        if self.components.is_empty() && self.removed.is_empty() {
            return None;
        }
        let mut patch = NbtCompound::new();
        for (component, value) in &self.components {
            patch.put(component, value.clone());
        }
        for component in &self.removed {
            patch.put(&format!("!{component}"), compound(Vec::new()));
        }
        Some(NbtTag::Compound(patch))
    }

    fn nbt(&self, slot: Option<i8>) -> NbtTag {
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

    fn wire(&self) -> Option<Vec<u8>> {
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
    let _binary = BinaryReadGuard::enter();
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

struct Case {
    component: String,
    name: String,
    table: NameTable,
    path: String,
    stack: Stack,
    predicates: Option<NbtTag>,
}

fn path_to(tag: &NbtTag, name: &str, path: &mut String) -> bool {
    let wanted = |key: &str| key.strip_prefix('!').unwrap_or(key) == name;
    match tag {
        NbtTag::String(value) => wanted(value),
        NbtTag::List(list) => list.iter().enumerate().any(|(at, child)| {
            let kept = path.len();
            write!(path, "[{at}]").unwrap();
            let found = path_to(child, name, path);
            if !found {
                path.truncate(kept);
            }
            found
        }),
        NbtTag::Compound(map) => map.child_tags.iter().any(|(key, child)| {
            let kept = path.len();
            write!(path, ".{key}").unwrap();
            let found = wanted(key) || path_to(child, name, path);
            if !found {
                path.truncate(kept);
            }
            found
        }),
        _ => false,
    }
}

fn predicates_of(value: &NbtTag) -> Option<NbtTag> {
    match value {
        NbtTag::Compound(map) => map.get("predicates").cloned(),
        NbtTag::List(list) => list.iter().find_map(predicates_of),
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
                map.put("id", string(name));
            }
        }
    }
    let mut path = position.component.clone();
    path_to(&value, name, &mut path);
    Case {
        component: position.component.clone(),
        name: name.to_owned(),
        table: position.table,
        path,
        predicates: predicates_of(&value),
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

fn lock_of(case: &Case) -> NbtTag {
    let mut lock = NbtCompound::new();
    if case.stack.id != STICK {
        lock.put("items", NbtTag::List(vec![string(&case.stack.id)]));
    }
    if let Some(predicates) = &case.predicates {
        lock.put("predicates", predicates.clone());
    } else if let Some(patch) = case.stack.patch() {
        lock.put("components", patch);
    }
    NbtTag::Compound(lock)
}

fn hover_text(stack: &Stack) -> NbtTag {
    let mut hover = stack.nbt(None);
    if let NbtTag::Compound(entries) = &mut hover {
        entries.put("action", string("show_item"));
    }
    compound(vec![("text", string("x")), ("hover_event", hover)])
}

struct Sent {
    packet: &'static str,
    body: Vec<u8>,
}

fn sent(carrier: Carrier, case: &Case) -> Option<Sent> {
    let mut body = Vec::new();
    let (packet, id) = match carrier {
        Carrier::Wire | Carrier::Container | Carrier::Lock | Carrier::CustomName => {
            let stack = match carrier {
                Carrier::Wire => case.stack.clone(),
                Carrier::Container => {
                    let held = compound(vec![
                        ("slot", NbtTag::Int(0)),
                        ("item", case.stack.nbt(None)),
                    ]);
                    Stack::of(CONTAINER, NbtTag::List(vec![held]))
                }
                Carrier::Lock => Stack::of(LOCK, lock_of(case)),
                _ => Stack::of(CUSTOM_NAME, hover_text(&case.stack)),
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
            let items = NbtTag::List(vec![case.stack.nbt(Some(0))]);
            compound(vec![("Items", items)]).encode(&mut body).unwrap();
            ("block_entity_data", play_clientbound::BLOCK_ENTITY_DATA)
        }
        Carrier::EntityData => {
            VarInt(ENTITY).encode(&mut body).unwrap();
            body.push(8);
            VarInt(7).encode(&mut body).unwrap();
            body.extend(case.stack.wire()?);
            body.push(0xff);
            ("set_entity_data", play_clientbound::SET_ENTITY_DATA)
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

struct Client {
    protocol: i32,
    layouts: &'static Layouts,
    transform: Transform,
    buffers: TranslationBuffers,
}

impl Client {
    fn new(protocol: i32) -> Self {
        let profile = older_profiles()
            .find(|profile| profile.protocol() == protocol)
            .unwrap();
        let mut client = Self {
            protocol,
            layouts: layouts(protocol).unwrap(),
            transform: joined(profile, 0),
            buffers: TranslationBuffers::default(),
        };
        let mut add = Vec::new();
        VarInt(play_clientbound::ADD_ENTITY)
            .encode(&mut add)
            .unwrap();
        add.extend(spawn(ENTITY, EntityType::Item));
        client.translate(&add).unwrap();
        client
    }

    fn translate(&mut self, packet: &[u8]) -> Result<Vec<Vec<u8>>, TransformFault> {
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

    fn lost_since(&self, before: &Counters) -> bool {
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
    kept: bool,
    found: Vec<String>,
}

impl<'c> Output<'c> {
    fn new(protocol: i32, layouts: &'c Layouts, name: &'c str, table: NameTable) -> Self {
        Self {
            protocol,
            layouts,
            name,
            table,
            values: 0,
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
            self.found.push(format!("sends {name} of {registry_name}"));
        }
    }

    fn scan(&mut self, tag: &NbtTag) {
        let name = self.name;
        let is_name = |text: &str| text.strip_prefix('!').unwrap_or(text) == name;
        match tag {
            NbtTag::String(value) if is_name(value) => {
                self.kept = true;
                self.found.push(format!("sends the name {name}"));
            }
            NbtTag::List(list) => list.iter().for_each(|child| self.scan(child)),
            NbtTag::Compound(map) => {
                for (key, child) in &map.child_tags {
                    if is_name(key) {
                        self.kept = true;
                        self.found.push(format!("sends the key {name}"));
                    }
                    if key == "sound_id" {
                        self.value_of(NameTable::SoundEvent);
                    }
                    if !matches!(
                        key.as_str(),
                        CUSTOM_DATA | "custom_data" | "payload" | "sound_id"
                    ) {
                        self.scan(child);
                    }
                }
            }
            _ => {}
        }
    }

    fn hovers(&mut self, tag: &NbtTag) {
        match tag {
            NbtTag::List(list) => list.iter().for_each(|child| self.hovers(child)),
            NbtTag::Compound(map) => {
                if map.get_string("action") == Some("show_item") {
                    self.saved_stack(map.get("contents").unwrap_or(tag));
                }
                if map.get_string("type") == Some("minecraft:item")
                    && let Some(item) = map.get("item")
                {
                    self.saved_stack(item);
                }
                for (key, child) in &map.child_tags {
                    if key != CUSTOM_DATA {
                        self.hovers(child);
                    }
                }
            }
            _ => {}
        }
    }

    fn saved_stack(&mut self, stack: &NbtTag) {
        let names = ClientNames(self.protocol);
        let mut stack = stack.clone();
        let table = self.layouts.stacks;
        if let Err(error) = walk_stack(table, &mut stack, &names, &mut Sink(self)) {
            self.found
                .push(format!("sends a stack that does not read: {error:?}"));
        }
    }

    fn nbt(&mut self, tag: &NbtTag) {
        self.scan(tag);
        self.hovers(tag);
    }

    fn id(&mut self, table: NameTable, id: i32) {
        self.value_of(table);
        let names = ClientNames(self.protocol);
        let name = u16::try_from(id).ok().and_then(|id| names.name(table, id));
        match name {
            Some(name) if name == self.name => {
                self.kept = true;
                self.found.push(format!("sends the id of {}", self.name));
            }
            Some(_) => {}
            None => self
                .found
                .push(format!("sends id {id} of {}", table.registry())),
        }
    }

    fn component(&mut self, kind: ComponentType, mut wire: &[u8]) {
        let table = self.layouts.stacks;
        let lookup = ClientNames(self.protocol);
        let Some(key) =
            registry(self.protocol, "minecraft:data_component_type").get(usize::from(kind.0))
        else {
            return;
        };
        let mut value = Vec::new();
        if key == CUSTOM_DATA {
            return;
        }
        let whole = wire;
        if read_wire(&table, kind, &mut wire, VALUE_LEVEL, &lookup, &mut value).is_err() {
            if whole.first() == Some(&10)
                && let Ok(tag) = without_nbt_budget(|| NbtTag::decode(&mut &*whole))
            {
                self.nbt(&tag);
            }
            return;
        }
        let Some(Ok(mut tag)) =
            Saved::new(table, kind, &value, &lookup).map(|saved| to_nbt_tag(&saved))
        else {
            return;
        };
        self.nbt(&tag);
        let values = self.values;
        let root = table.component_root(kind).unwrap();
        if let Err(error) = walk_saved(table, root, &mut tag, &lookup, &mut Sink(self)) {
            self.found
                .push(format!("sends a {key} that does not walk: {error:?}"));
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
            self.found
                .push(format!("sends a patch that does not read: {error:?}"));
        }
    }

    fn packet(&mut self, name: &str, mut body: &[u8]) {
        let read = |input: &mut &[u8]| without_nbt_budget(|| NbtTag::decode(input)).unwrap();
        match name {
            "set_cursor_item" => self.wire_stack(&mut body),
            "system_chat" => {
                let text = read(&mut body);
                self.nbt(&text);
            }
            "show_dialog" => {
                VarInt::decode(&mut body).unwrap();
                let dialog = read(&mut body);
                self.nbt(&dialog);
            }
            "block_entity_data" => {
                body = &body[8..];
                let kind = VarInt::decode(&mut body).unwrap().0;
                let kinds = registry(self.protocol, "minecraft:block_entity_type");
                if usize::try_from(kind).map_or(true, |at| at >= kinds.len()) {
                    self.found.push(format!("sends block entity type {kind}"));
                }
                let tag = read(&mut body);
                self.scan(&tag);
                if let NbtTag::Compound(map) = &tag
                    && let Some(NbtTag::List(items)) = map.get("Items")
                {
                    for item in items {
                        self.saved_stack(item);
                        self.hovers(item);
                    }
                }
            }
            "set_entity_data" => {
                VarInt::decode(&mut body).unwrap();
                while let Some((&index, rest)) = body.split_first() {
                    body = rest;
                    if index == 0xff {
                        break;
                    }
                    let serializer = VarInt::decode(&mut body).unwrap().0;
                    let value = self.layouts.entity_data.value(serializer);
                    if value != Some(EntityDataValue::Id(IdValue::Stack)) {
                        self.found.push(format!("sends serializer {serializer}"));
                        break;
                    }
                    self.wire_stack(&mut body);
                }
            }
            other => self.found.push(format!("has no reader for {other}")),
        }
    }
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
    ) -> Result<(), ShapeError> {
        let start = *input;
        walk.value(root, input, level, self)?;
        self.0
            .component(component, &start[..start.len() - input.len()]);
        Ok(())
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
        self.0.nbt(&tag);
        Ok(())
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        let mut tag = token_tag(nbt)?;
        self.0.nbt(&tag);
        let table = self.0.layouts.stacks;
        if let Some((_, root)) = SavedPlace::of(table, table, node) {
            let names = ClientNames(self.0.protocol);
            walk_saved(table, root, &mut tag, &names, &mut Sink(self.0))?;
        }
        Ok(())
    }
}

fn token_tag(token: Token<'_>) -> Result<NbtTag, ShapeError> {
    let mut bytes = &token.at[..token.at.len() - token.rest.len()];
    without_nbt_budget(|| NbtTag::decode(&mut bytes)).map_err(|_| ShapeError::Malformed)
}

struct Sink<'o, 'c>(&'o mut Output<'c>);

impl SavedSink for Sink<'_, '_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        self.0.value_of(table);
        if let NbtTag::String(name) = name {
            self.0.unknown(table, name);
        }
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        self.0.hovers(text);
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, _error: ShapeError) -> Result<(), ShapeError> {
        self.0.found.push(format!(
            "sends a component map entry that does not read: {key:?}"
        ));
        Ok(())
    }
}

fn values_of(packet: &str, input: &[u8], case: &Case) -> usize {
    let native = layouts(NATIVE).unwrap();
    let mut read = Output::new(NATIVE, native, &case.name, case.table);
    read.packet(packet, split(input).1);
    read.values
}

#[derive(Default)]
struct Report {
    failures: BTreeMap<Gap, Vec<String>>,
    setup: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Gap {
    client: i32,
    carrier: Carrier,
    table: String,
}

impl Report {
    fn run(&mut self, client: &mut Client, carrier: Carrier, case: &Case) {
        let gap = Gap {
            client: client.protocol,
            carrier,
            table: case.table.registry().to_string(),
        };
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
            output.found.push(format!("ends with {error:?}"));
            Vec::new()
        });
        let schema = Schema::of(client.protocol).unwrap();
        let names = &wire_names::of(schema, "packets.json")["play/clientbound"];
        for record in &records {
            let (id, body) = split(record);
            let name = usize::try_from(id).ok().and_then(|at| names.get(at));
            if name.and_then(|name| name.strip_prefix("minecraft:")) != Some(input.packet) {
                output.found.push(format!("sends packet {id} {name:?}"));
                continue;
            }
            if let Some(layout) =
                client
                    .layouts
                    .packet(ConnectionState::Game, PacketSide::Clientbound, id)
                && let Err(error) =
                    Walker::new(client.layouts.stacks, |_| {}).body(&layout.layout, body)
            {
                output
                    .found
                    .push(format!("sends a bad {}: {error}", input.packet));
                continue;
            }
            output.packet(input.packet, body);
        }
        if !output.kept
            && !lost
            && output.found.is_empty()
            && output.values < values_of(input.packet, &input.body, case)
        {
            output
                .found
                .push("loses the name with no counter".to_owned());
        }
        if !output.found.is_empty() {
            output.found.sort();
            output.found.dedup();
            let message = format!(
                "client {} {carrier:?} {} {} {} {}: {}",
                client.protocol,
                case.component,
                case.table.registry(),
                case.path,
                case.name,
                output.found.join("; ")
            );
            self.failures.entry(gap).or_default().push(message);
        }
    }

    fn check(self, known: &[&[KnownGap]]) {
        let found: BTreeSet<&Gap> = self.failures.keys().collect();
        let listed: BTreeSet<Gap> = known
            .iter()
            .copied()
            .flatten()
            .flat_map(|(table, carrier, clients)| {
                clients.iter().map(move |client| Gap {
                    client: *client,
                    carrier: *carrier,
                    table: format!("minecraft:{table}"),
                })
            })
            .collect();
        let mut messages: Vec<String> = self
            .failures
            .iter()
            .filter(|(gap, _)| !listed.contains(gap))
            .map(|(_, failures)| format!("{} ({} cases)", failures[0], failures.len()))
            .collect();
        messages.extend(
            listed
                .iter()
                .filter(|gap| !found.contains(gap))
                .map(|gap| format!("the listed gap {gap:?} no longer occurs")),
        );
        messages.extend(self.setup.iter().map(|setup| format!("no input: {setup}")));
        assert!(messages.is_empty(), "{}", messages.join("\n"));
    }
}

type KnownGap = (&'static str, Carrier, &'static [i32]);

const KNOWN_GAPS: &[KnownGap] = &[
    ("attribute", Carrier::Lock, &[769, 771, 772, 773, 774, 775]),
    (
        "block",
        Carrier::BlockEntity,
        &[771, 772, 773, 774, 775, 776, 777],
    ),
    ("block", Carrier::Container, &[771, 773, 774, 775, 776, 777]),
    (
        "block",
        Carrier::CustomName,
        &[769, 771, 773, 774, 775, 776, 777],
    ),
    ("block", Carrier::Dialog, &[771, 773, 774, 775, 776, 777]),
    (
        "block",
        Carrier::EntityData,
        &[771, 773, 774, 775, 776, 777],
    ),
    ("block", Carrier::Hover, &[771, 773, 774, 775, 776, 777]),
    ("block", Carrier::Lock, &[769]),
    ("block", Carrier::Wire, &[771, 773, 774, 775, 776, 777]),
    (
        "block_entity_type",
        Carrier::BlockEntity,
        &[769, 770, 771, 772],
    ),
    (
        "block_entity_type",
        Carrier::Container,
        &[769, 770, 771, 772],
    ),
    (
        "block_entity_type",
        Carrier::CustomName,
        &[769, 770, 771, 772],
    ),
    ("block_entity_type", Carrier::Dialog, &[771, 772]),
    (
        "block_entity_type",
        Carrier::EntityData,
        &[769, 770, 771, 772],
    ),
    ("block_entity_type", Carrier::Hover, &[769, 770, 771, 772]),
    (
        "block_entity_type",
        Carrier::Lock,
        &[769, 770, 771, 772, 773, 774, 775],
    ),
    ("block_entity_type", Carrier::Wire, &[769, 770, 771, 772]),
    ("data_component_predicate_type", Carrier::Lock, &[769]),
    (
        "data_component_type",
        Carrier::BlockEntity,
        &[770, 771, 772, 773, 774, 775, 776, 777],
    ),
    (
        "data_component_type",
        Carrier::Container,
        &[769, 770, 771, 772, 773, 774, 775, 776],
    ),
    (
        "data_component_type",
        Carrier::CustomName,
        &[770, 771, 772, 773, 774, 775, 776, 777],
    ),
    (
        "data_component_type",
        Carrier::Dialog,
        &[771, 772, 773, 774, 775, 776, 777],
    ),
    (
        "data_component_type",
        Carrier::EntityData,
        &[769, 770, 771, 772, 773, 774, 775],
    ),
    (
        "data_component_type",
        Carrier::Hover,
        &[770, 771, 772, 773, 774, 775, 776, 777],
    ),
    (
        "data_component_type",
        Carrier::Lock,
        &[770, 771, 772, 773, 774, 775, 776, 777],
    ),
    (
        "data_component_type",
        Carrier::Wire,
        &[769, 770, 771, 772, 773, 774, 775],
    ),
    ("entity_type", Carrier::BlockEntity, &[769, 770, 777]),
    (
        "entity_type",
        Carrier::Container,
        &[769, 770, 771, 772, 775, 776, 777],
    ),
    ("entity_type", Carrier::CustomName, &[769, 770, 772]),
    ("entity_type", Carrier::Dialog, &[772]),
    ("entity_type", Carrier::EntityData, &[769, 770, 771, 772]),
    ("entity_type", Carrier::Hover, &[769, 770, 772]),
    (
        "entity_type",
        Carrier::Lock,
        &[769, 770, 771, 772, 773, 774, 775, 776, 777],
    ),
    ("entity_type", Carrier::Wire, &[769, 770, 771, 772]),
    (
        "item",
        Carrier::BlockEntity,
        &[769, 770, 771, 772, 773, 774, 775, 776, 777],
    ),
    ("item", Carrier::Container, &[769, 775, 776, 777]),
    (
        "item",
        Carrier::CustomName,
        &[769, 772, 773, 774, 775, 776, 777],
    ),
    ("item", Carrier::Dialog, &[772, 773, 774, 775, 776, 777]),
    ("item", Carrier::EntityData, &[769, 775, 776, 777]),
    ("item", Carrier::Hover, &[769, 772, 773, 774, 775, 776, 777]),
    ("item", Carrier::Lock, &[769, 775, 776, 777]),
    ("item", Carrier::Wire, &[769, 775, 776, 777]),
    (
        "map_decoration_type",
        Carrier::BlockEntity,
        &[769, 770, 771, 772, 773, 774, 775, 776],
    ),
    ("map_decoration_type", Carrier::Container, &[775, 776]),
    (
        "map_decoration_type",
        Carrier::CustomName,
        &[769, 770, 771, 772, 773, 774, 775, 776],
    ),
    (
        "map_decoration_type",
        Carrier::Dialog,
        &[771, 772, 773, 774, 775, 776],
    ),
    (
        "map_decoration_type",
        Carrier::Hover,
        &[769, 770, 771, 772, 773, 774, 775, 776],
    ),
    (
        "mob_effect",
        Carrier::BlockEntity,
        &[770, 771, 772, 773, 774, 775, 776, 777],
    ),
    ("mob_effect", Carrier::Container, &[775, 776, 777]),
    (
        "mob_effect",
        Carrier::CustomName,
        &[769, 773, 774, 775, 776, 777],
    ),
    ("mob_effect", Carrier::Dialog, &[773, 774, 775, 776, 777]),
    ("mob_effect", Carrier::Hover, &[773, 774, 775, 776, 777]),
    (
        "potion",
        Carrier::BlockEntity,
        &[769, 770, 771, 772, 773, 774, 775, 776, 777],
    ),
    ("potion", Carrier::Container, &[777]),
    ("potion", Carrier::CustomName, &[769]),
    ("sound_event", Carrier::BlockEntity, &[769, 771, 777]),
    (
        "sound_event",
        Carrier::Container,
        &[769, 770, 771, 772, 773, 774, 775, 776, 777],
    ),
    ("sound_event", Carrier::CustomName, &[769, 771]),
    ("sound_event", Carrier::Dialog, &[771]),
    ("sound_event", Carrier::EntityData, &[769, 770]),
    ("sound_event", Carrier::Hover, &[769, 771]),
    ("sound_event", Carrier::Lock, &[769, 770, 771, 772, 773]),
    ("sound_event", Carrier::Wire, &[769, 770]),
];

const EXHAUSTIVE_GAPS: &[KnownGap] = &[
    ("attribute", Carrier::Lock, &[770]),
    ("block", Carrier::BlockEntity, &[769, 770]),
    ("block", Carrier::Container, &[769, 770, 772]),
    ("block", Carrier::CustomName, &[770, 772]),
    ("block", Carrier::Dialog, &[772]),
    ("block", Carrier::EntityData, &[769, 770, 772]),
    ("block", Carrier::Hover, &[769, 770, 772]),
    ("block", Carrier::Wire, &[769, 770, 772]),
    ("data_component_predicate_type", Carrier::Container, &[769]),
    ("data_component_type", Carrier::EntityData, &[776]),
    ("data_component_type", Carrier::Wire, &[776]),
    (
        "entity_type",
        Carrier::BlockEntity,
        &[771, 772, 773, 774, 775, 776],
    ),
    ("entity_type", Carrier::CustomName, &[771]),
    ("entity_type", Carrier::Dialog, &[771]),
    ("entity_type", Carrier::Hover, &[771]),
    ("item", Carrier::Container, &[770, 772, 773, 774]),
    ("item", Carrier::CustomName, &[770, 771]),
    ("item", Carrier::Dialog, &[771]),
    ("item", Carrier::EntityData, &[770, 772, 773, 774]),
    ("item", Carrier::Hover, &[770, 771]),
    ("item", Carrier::Lock, &[770, 771, 772, 773, 774]),
    ("item", Carrier::Wire, &[770, 772, 773, 774]),
    ("mob_effect", Carrier::BlockEntity, &[769]),
    (
        "sound_event",
        Carrier::BlockEntity,
        &[770, 772, 773, 774, 775, 776],
    ),
    ("sound_event", Carrier::CustomName, &[770]),
    ("sound_event", Carrier::EntityData, &[775, 776, 777]),
    ("sound_event", Carrier::Hover, &[770]),
    ("sound_event", Carrier::Wire, &[775, 776, 777]),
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

fn run(report: &mut Report, protocol: i32, pick: impl Fn(NameTable) -> Vec<&'static str>) {
    let mut client = Client::new(protocol);
    for case in cases(pick) {
        for carrier in CARRIERS {
            report.run(&mut client, carrier, &case);
        }
    }
}

#[test]
fn no_name_that_an_older_client_lacks_leaves_the_translator() {
    let mut report = Report::default();
    for protocol in 769..NATIVE {
        run(&mut report, protocol, |table| {
            boundary_name(protocol, table).into_iter().collect()
        });
    }
    report.check(&[KNOWN_GAPS]);
}

mod exhaustive {
    use super::*;

    #[test]
    fn no_source_only_name_leaves_the_translator_in_any_position() {
        let mut report = Report::default();
        for protocol in 769..NATIVE {
            run(&mut report, protocol, |table| source_only(protocol, table));
        }
        report.check(&[KNOWN_GAPS, EXHAUSTIVE_GAPS]);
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
        ("probe", NbtTag::List(names)),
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
            if carrier == Carrier::Dialog && protocol < 771 {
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
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_block_predicate_of_a_potion_reaches_each_older_client() {
    let potion = "minecraft:swiftness";
    let predicate = compound(vec![("potions", string(potion))]);
    let predicates = compound(vec![("minecraft:potion_contents", predicate)]);
    let stack = Stack::of(
        "minecraft:can_break",
        compound(vec![("predicates", predicates)]),
    );
    let mut packet = Vec::new();
    VarInt(play_clientbound::SET_CURSOR_ITEM)
        .encode(&mut packet)
        .unwrap();
    packet.extend(stack.wire().unwrap());
    for protocol in 769..NATIVE {
        let records = Client::new(protocol).translate(&packet).unwrap();
        let kept = records
            .iter()
            .any(|record| holds(record, potion.as_bytes()));
        assert_eq!(kept, protocol > 769, "client {protocol}");
    }
}
