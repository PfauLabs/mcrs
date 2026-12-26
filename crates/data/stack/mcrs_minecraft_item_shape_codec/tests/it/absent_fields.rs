use std::collections::BTreeMap;
use std::fs;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{
    Bare, EmptyStack, FieldDefault, NameLookup, NameTable, NodeId, SHAPES_769, SHAPES_770,
    SHAPES_771, SHAPES_772, SHAPES_773, SHAPES_774, SHAPES_775, SHAPES_776, SHAPES_777, Shape,
    ShapeError, ShapeTable, Tag,
};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_components, walk_saved};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::samples::fixture;

const NATIVE: u32 = 778;
const PROTOCOLS: [(u32, ShapeTable<'static>); 10] = [
    (769, SHAPES_769),
    (770, SHAPES_770),
    (771, SHAPES_771),
    (772, SHAPES_772),
    (773, SHAPES_773),
    (774, SHAPES_774),
    (775, SHAPES_775),
    (776, SHAPES_776),
    (777, SHAPES_777),
    (NATIVE, SHAPES),
];

fn asset<T: DeserializeOwned>(path: &str) -> T {
    let path = fs::canonicalize("../../../..").unwrap().join(path);
    serde_json::from_str(&fs::read_to_string(path).expect("the asset exists"))
        .expect("the asset has its schema")
}

struct Names(BTreeMap<String, Vec<String>>);

impl Names {
    fn of(protocol: u32) -> Self {
        if protocol < NATIVE {
            return Self(asset(&format!(
                "assets/mcrs/protocol_translation/{protocol}/registries.json"
            )));
        }
        #[derive(Deserialize)]
        struct Registry {
            entries: BTreeMap<String, Id>,
        }
        #[derive(Deserialize)]
        struct Id {
            protocol_id: usize,
        }
        let report: BTreeMap<String, Registry> = asset("assets/mcrs/reports/registries.json");
        Self(
            report
                .into_iter()
                .map(|(name, registry)| {
                    let mut entries: Vec<(usize, String)> = registry
                        .entries
                        .into_iter()
                        .map(|(key, id)| (id.protocol_id, key))
                        .collect();
                    entries.sort();
                    (name, entries.into_iter().map(|(_, key)| key).collect())
                })
                .collect(),
        )
    }

    fn list(&self, registry: &str) -> &[String] {
        self.0.get(registry).map_or(&[], Vec::as_slice)
    }
}

impl NameLookup for Names {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let name = name.to_string();
        let registry = table.registry().to_string();
        let at = self.list(&registry).iter().position(|key| *key == name)?;
        u16::try_from(at).ok()
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let registry = table.registry().to_string();
        ResourceLocation::parse(self.list(&registry).get(usize::from(id))?)
    }
}

#[derive(Default)]
struct Strict(Vec<Rejected>);

impl SavedSink for Strict {
    fn entry(&mut self, _: NameTable, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn keeps(&mut self, _: NameTable, _: &NbtTag) -> bool {
        true
    }

    fn tag_set(&mut self, _: NameTable, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn stack(&mut self, _: &str, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &mut String) {}

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, _: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        match text {
            NbtTag::Compound(map)
                if map.get("text").is_none() && map.get("translate").is_none() =>
            {
                Err(ShapeError::Malformed)
            }
            _ => Ok(()),
        }
    }

    fn rejected(&mut self, key: Rejected, _: ShapeError) -> Result<(), ShapeError> {
        self.0.push(key);
        Ok(())
    }
}

#[test]
fn the_default_components_of_every_item_pass_the_walk_of_their_release_unchanged() {
    let mut failures = Vec::new();
    for (protocol, table) in PROTOCOLS {
        if protocol == NATIVE {
            continue;
        }
        let names = Names::of(protocol);
        let items: BTreeMap<String, NbtTag> = asset(&format!(
            "assets/mcrs/protocol_translation/{protocol}/item_defaults.json"
        ));
        assert!(!items.is_empty());
        for (item, components) in items {
            let NbtTag::Compound(components) = components else {
                panic!("the components of {item} are a map");
            };
            let mut walked = components.clone();
            let mut sink = Strict::default();
            walk_components(table, &mut walked, &names, &mut sink).unwrap();
            if walked != components {
                let removed: Vec<&str> = components
                    .child_tags
                    .iter()
                    .filter(|(key, value)| walked.get(key) != Some(value))
                    .map(|(key, _)| key.as_str())
                    .collect();
                failures.push((protocol, removed.join(" "), item));
            }
        }
    }
    let mut first = BTreeMap::new();
    for (protocol, removed, item) in failures {
        first.entry((protocol, removed)).or_insert(item);
    }
    assert!(first.is_empty(), "{first:#?}");
}

#[derive(Deserialize)]
struct AbsentFile {
    kinds: Vec<Kind>,
    bare: Vec<BareRow>,
    fields: Vec<FieldRow>,
}

#[derive(Deserialize)]
struct Kind {
    kind: String,
    field: String,
    protocols: [u32; 2],
    absent: String,
}

#[derive(Deserialize)]
struct Place {
    #[serde(rename = "in")]
    section: String,
    name: String,
    path: Vec<String>,
    protocols: [u32; 2],
}

#[derive(Deserialize)]
struct FieldRow {
    #[serde(flatten)]
    place: Place,
    absent: String,
}

#[derive(Deserialize)]
struct BareRow {
    #[serde(flatten)]
    place: Place,
    bare: String,
    #[serde(default)]
    item: bool,
}

#[derive(Deserialize)]
struct ShapeNames {
    nodes: BTreeMap<String, serde::de::IgnoredAny>,
}

fn holds([first, last]: [u32; 2], protocol: u32) -> bool {
    (first..=last).contains(&protocol)
}

struct Builder<'n> {
    table: ShapeTable<'static>,
    names: &'n Names,
}

impl Builder<'_> {
    fn root(&self, place: &Place, shared: &ShapeNames) -> Option<NodeId> {
        let id = |registry: &str| {
            let at = self
                .names
                .list(registry)
                .iter()
                .position(|key| *key == place.name)?;
            u16::try_from(at).ok()
        };
        match place.section.as_str() {
            "types" => {
                let component = ComponentType(id("minecraft:data_component_type")?);
                self.table.component_root(component)
            }
            "predicates" => self
                .table
                .predicate_root(id("minecraft:data_component_predicate_type")?),
            _ => {
                let at = shared.nodes.keys().position(|name| *name == place.name)?;
                Some(NodeId(u16::try_from(at).unwrap()))
            }
        }
    }

    fn shape(&self, node: NodeId) -> &'static Shape {
        match self.table.node(node).expect("the node exists") {
            Shape::Optional(item) | Shape::SavedNbt(item) => self.shape(*item),
            shape => shape,
        }
    }

    fn entry(&self, table: NameTable) -> NbtTag {
        let registry = table.registry().to_string();
        let name = match table {
            NameTable::Item => "minecraft:stone",
            _ => self
                .names
                .list(&registry)
                .first()
                .map_or("minecraft:a", String::as_str),
        };
        NbtTag::String(name.into())
    }

    fn build(&self, node: NodeId, path: &[String]) -> NbtTag {
        let (step, rest) = match path.split_first() {
            Some((step, rest)) => (Some(step.as_str()), rest),
            None => (None, path),
        };
        match *self.shape(node) {
            Shape::Unit | Shape::KeyedMap { .. } => compound([]),
            Shape::Bool | Shape::Byte(_) => NbtTag::Byte(0),
            Shape::Int { min, max, .. } => NbtTag::Int(1.clamp(min, max)),
            Shape::FixedInt(_) | Shape::Bounds(_) => NbtTag::Int(1),
            Shape::Long => NbtTag::Long(1),
            Shape::Float(range) => NbtTag::Float(if range.contains(1.0) { 1.0 } else { 0.5 }),
            Shape::Double => NbtTag::Double(1.0),
            Shape::String { .. } | Shape::Text => NbtTag::String("a".into()),
            Shape::Name => NbtTag::String("minecraft:a".into()),
            Shape::TagName => NbtTag::String("#minecraft:a".into()),
            Shape::Entry(table) | Shape::EntrySet(table) => self.entry(table),
            Shape::Word(words) => NbtTag::String(words[0].name.into()),
            Shape::Nbt(_) | Shape::TypedNbt(_) => {
                compound([("id", NbtTag::String("minecraft:pig".into()))])
            }
            Shape::Position => NbtTag::List(vec![NbtTag::Int(0); 3]),
            Shape::List { item, .. } => match self.table.node(item) {
                Some(Shape::WireStack(EmptyStack::Allowed)) => self.slot(),
                _ => NbtTag::List(vec![self.build(item, rest)]),
            },
            Shape::Set { item } | Shape::Multimap { item, .. } => {
                NbtTag::List(vec![self.build(item, rest)])
            }
            Shape::Repeat { item, count, .. } => {
                NbtTag::List(vec![self.build(item, rest); count as usize])
            }
            Shape::Map { key, value } => {
                let NbtTag::String(key) = self.build(key, &[]) else {
                    panic!("a key is a string");
                };
                compound([(key.as_str(), self.build(value, rest))])
            }
            Shape::EntryOrInline {
                registry, inline, ..
            } => match (step, inline) {
                (Some("inline"), Some(inline)) => self.build(inline, rest),
                _ => self.entry(registry),
            },
            Shape::Choice { tag, cases, .. } => self.choice(tag, cases, path),
            Shape::Record { fields, .. } => NbtTag::Compound(NbtCompound {
                child_tags: fields
                    .iter()
                    .filter_map(|field| {
                        let on_path = step == Some(field.name);
                        let required = field.default == FieldDefault::Absent
                            && !matches!(self.table.node(field.shape), Some(Shape::Optional(_)));
                        let flag = matches!(self.shape(field.shape), Shape::Bool);
                        (on_path || required || flag).then(|| {
                            let rest = if on_path { rest } else { &[] };
                            (field.name.into(), self.build(field.shape, rest))
                        })
                    })
                    .collect(),
            }),
            Shape::Stack | Shape::WireStack(_) => self.stack(),
            Shape::Slots { .. } => self.slot(),
            Shape::Optional(_) | Shape::SavedNbt(_) => unreachable!("unwrapped"),
        }
    }

    fn choice(&self, tag: Tag, cases: &[NodeId], path: &[String]) -> NbtTag {
        let (step, rest) = match path.split_first() {
            Some((step, rest)) => (Some(step.as_str()), rest),
            None => (None, path),
        };
        match tag {
            Tag::Bool => match step.and_then(|step| step.parse::<usize>().ok()) {
                Some(at) => self.build(cases[at], rest),
                None => self.build(cases[0], path),
            },
            Tag::Word { key, words } => {
                let at = words
                    .iter()
                    .position(|word| Some(*word) == step)
                    .unwrap_or(0);
                self.tagged(key, words[at], cases[at], rest)
            }
            Tag::Entry { key, registry } => {
                let list = self.names.list(&registry.registry().to_string());
                let at = list
                    .iter()
                    .position(|name| Some(name.as_str()) == step)
                    .unwrap_or(0);
                self.tagged(key, &list[at], cases[at], rest)
            }
        }
    }

    fn tagged(&self, key: &str, word: &str, case: NodeId, path: &[String]) -> NbtTag {
        let mut map = match self.build(case, path) {
            NbtTag::Compound(map) => map,
            _ => NbtCompound::default(),
        };
        map.put(key, NbtTag::String(word.into()));
        NbtTag::Compound(map)
    }

    fn stack(&self) -> NbtTag {
        compound([("id", self.entry(NameTable::Item))])
    }

    fn slot(&self) -> NbtTag {
        NbtTag::List(vec![compound([
            ("slot", NbtTag::Int(0)),
            ("item", self.stack()),
        ])])
    }

    fn walks(&self, root: NodeId, mut value: NbtTag) -> bool {
        let mut sink = Strict::default();
        walk_saved(self.table, root, &mut value, self.names, &mut sink).is_ok() && sink.0.is_empty()
    }
}

fn compound<const N: usize>(entries: [(&str, NbtTag); N]) -> NbtTag {
    NbtTag::Compound(NbtCompound {
        child_tags: entries
            .into_iter()
            .map(|(key, value)| (key.into(), value))
            .collect(),
    })
}

fn without(value: &mut NbtTag, path: &[String], field: &str) -> bool {
    let Some((step, rest)) = path.split_first() else {
        let NbtTag::Compound(map) = value else {
            return false;
        };
        let before = map.child_tags.len();
        map.child_tags.retain(|(key, _)| key != field);
        return map.child_tags.len() != before;
    };
    match value {
        NbtTag::List(list) if step == "[]" => list
            .iter_mut()
            .fold(false, |done, value| without(value, rest, field) || done),
        NbtTag::Compound(map) => {
            let named = map.child_tags.iter().any(|(key, _)| key == step);
            match map
                .child_tags
                .iter_mut()
                .find(|(key, _)| !named || key == step)
            {
                Some((_, child)) if step == "{}" || named => without(child, rest, field),
                _ => without(value, rest, field),
            }
        }
        value => without(value, rest, field),
    }
}

#[test]
fn every_row_of_the_absent_fields_walks_as_the_game_reads_it() {
    let file: AbsentFile = fixture("item-component-absent-fields.json");
    let shared: ShapeNames = fixture("item-component-shapes.json");
    let mut failures = Vec::new();
    for (protocol, table) in PROTOCOLS {
        let names = Names::of(protocol);
        let builder = Builder {
            table,
            names: &names,
        };
        for row in &file.fields {
            if !holds(row.place.protocols, protocol) {
                continue;
            }
            let Some(root) = builder.root(&row.place, &shared) else {
                continue;
            };
            let (field, path) = row.place.path.split_last().expect("a field");
            let full = builder.build(root, &row.place.path);
            let label = format!("{protocol} {} {:?}", row.place.name, row.place.path);
            if !builder.walks(root, full.clone()) {
                failures.push(format!("{label}: the full value {full:?}"));
                continue;
            }
            let mut absent = full;
            if !without(&mut absent, path, field) {
                failures.push(format!("{label}: no field in {absent:?}"));
                continue;
            }
            let empty_bare = row.absent == "empty_bare";
            if builder.walks(root, absent.clone()) == (empty_bare || row.absent == "required") {
                failures.push(format!("{label}: {} {absent:?}", row.absent));
            }
            if empty_bare && !builder.walks(root, compound([])) {
                failures.push(format!("{label}: the empty map"));
            }
        }
        for row in &file.bare {
            if !holds(row.place.protocols, protocol) {
                continue;
            }
            let Some(root) = builder.root(&row.place, &shared) else {
                continue;
            };
            let mut node = root;
            for step in &row.place.path {
                let Shape::Choice { cases, .. } = builder.shape(node) else {
                    panic!("{} has its bare form at a case", row.place.name);
                };
                node = cases[step.parse::<usize>().unwrap()];
            }
            let Shape::Record { fields, bare } = builder.shape(node) else {
                panic!("{} is a record", row.place.name);
            };
            let at = bare.map(Bare::field).map(usize::from);
            let field = at.and_then(|at| fields.get(at));
            let label = format!("{protocol} {} {}", row.place.name, row.bare);
            let Some(field) = field.filter(|field| field.name == row.bare) else {
                failures.push(format!("{label}: the table states no such bare form"));
                continue;
            };
            let value = match (row.item, builder.shape(field.shape)) {
                (true, Shape::List { item, .. }) => builder.build(*item, &[]),
                _ => builder.build(field.shape, &[]),
            };
            if !builder.walks(node, value.clone()) {
                failures.push(format!("{label}: {value:?}"));
            }
        }
        for row in file
            .kinds
            .iter()
            .filter(|row| holds(row.protocols, protocol))
        {
            let (root, full, key) = builder.kind(&row.kind);
            let field = key.unwrap_or(&row.field);
            let path: &[String] = match row.kind.as_str() {
                "slots" => &[String::from("[]")],
                _ => &[],
            };
            let mut absent = full.clone();
            let label = format!("{protocol} {} {}", row.kind, row.field);
            if !builder.walks(root, full) {
                failures.push(format!("{label}: the full value"));
            }
            without(&mut absent, path, field);
            if builder.walks(root, absent.clone()) == (row.absent == "required") {
                failures.push(format!("{label}: {} {absent:?}", row.absent));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

impl Builder<'_> {
    fn kind(&self, kind: &str) -> (NodeId, NbtTag, Option<&'static str>) {
        let found = (0..u16::MAX)
            .map(NodeId)
            .take_while(|node| self.table.node(*node).is_some())
            .find(|node| {
                matches!(
                    (kind, self.table.node(*node)),
                    ("stack", Some(Shape::Stack | Shape::WireStack(_)))
                        | ("slots", Some(Shape::Slots { .. }))
                        | ("typed_nbt", Some(Shape::TypedNbt(_)))
                        | ("bounds", Some(Shape::Bounds(_)))
                        | (
                            "tag",
                            Some(Shape::Choice {
                                tag: Tag::Word { .. } | Tag::Entry { .. },
                                ..
                            })
                        )
                )
            });
        let container = || {
            let at = self
                .names
                .list("minecraft:data_component_type")
                .iter()
                .position(|key| key == "minecraft:container")
                .unwrap();
            self.table
                .component_root(ComponentType(u16::try_from(at).unwrap()))
                .unwrap()
        };
        let node = match found {
            Some(node) => node,
            None if kind == "slots" => container(),
            None => panic!("the table has no {kind}"),
        };
        let value = match kind {
            "stack" => compound([
                ("id", self.entry(NameTable::Item)),
                ("count", NbtTag::Int(1)),
                ("components", compound([])),
            ]),
            "slots" => self.slot(),
            "bounds" => compound([("min", NbtTag::Int(1)), ("max", NbtTag::Int(2))]),
            _ => self.build(node, &[]),
        };
        let key = match self.table.node(node) {
            Some(Shape::Choice {
                tag: Tag::Word { key, .. } | Tag::Entry { key, .. },
                ..
            }) => Some(*key),
            _ => None,
        };
        (node, value, key)
    }
}
