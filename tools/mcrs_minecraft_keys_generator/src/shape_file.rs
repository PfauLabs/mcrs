use std::collections::BTreeMap;
use std::fmt;

use mcrs_minecraft_reports::registries::{Report, ordered};
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;
use serde::de::value::{
    MapAccessDeserializer, SeqDeserializer, StringDeserializer, UsizeDeserializer,
};
use serde::de::{
    self, DeserializeSeed, Deserializer, IgnoredAny, IntoDeserializer, MapAccess, SeqAccess,
    Visitor,
};

use crate::error::KeysError;

pub const SHAPES: &str = "docs/spec/fixtures/item-component-shapes.json";
pub(crate) const ABSENT_FIELDS: &str = "docs/spec/fixtures/item-component-absent-fields.json";
pub(crate) const COMPONENT_TYPE: &str = "minecraft:data_component_type";
pub(crate) const PREDICATE_TYPE: &str = "minecraft:data_component_predicate_type";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
pub(crate) struct NodeId(usize);

pub struct ShapeFile {
    types: BTreeMap<String, Root>,
    predicates: BTreeMap<String, NodeId>,
    roots: BTreeMap<String, NodeId>,
    named: BTreeMap<String, NodeId>,
    nodes: Vec<Node>,
}

impl ShapeFile {
    pub(crate) fn node(&self, id: NodeId) -> Result<&Node, KeysError> {
        self.nodes.get(id.0).ok_or(KeysError::NoNodeAt { id: id.0 })
    }

    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn resolve(&self, node: NodeId) -> Result<&Node, KeysError> {
        let mut node = self.node(node)?;
        for _ in 0..=self.nodes.len() {
            let Node::Use(name) = node else {
                return Ok(node);
            };
            node = self.node(self.named(name)?)?;
        }
        Err(KeysError::UseReachesItself)
    }

    pub(crate) fn field_value(&self, shape: NodeId) -> Result<NodeId, KeysError> {
        Ok(match self.resolve(shape)? {
            Node::Optional(item) => *item,
            _ => shape,
        })
    }

    pub(crate) fn named(&self, name: &str) -> Result<NodeId, KeysError> {
        self.named
            .get(name)
            .copied()
            .ok_or_else(|| KeysError::NoNodeNamed {
                name: name.to_owned(),
            })
    }

    pub(crate) fn component(&self, name: &str) -> Result<Root, KeysError> {
        self.types
            .get(name)
            .copied()
            .ok_or_else(|| KeysError::NoComponentShape {
                name: name.to_owned(),
            })
    }

    pub(crate) fn predicate(&self, name: &str) -> Result<NodeId, KeysError> {
        self.predicates
            .get(name)
            .copied()
            .ok_or_else(|| KeysError::NoPredicateShape {
                name: name.to_owned(),
            })
    }

    pub(crate) fn component_names(&self) -> impl Iterator<Item = &String> {
        self.types.keys()
    }

    pub(crate) fn predicate_names(&self) -> impl Iterator<Item = &String> {
        self.predicates.keys()
    }

    pub(crate) fn registries(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().flat_map(Node::registries)
    }

    pub(crate) fn roots(&self) -> impl Iterator<Item = (&str, NodeId)> {
        self.roots.iter().map(|(name, node)| (name.as_str(), *node))
    }

    pub(crate) fn named_nodes(&self) -> impl Iterator<Item = (&str, NodeId)> {
        self.named.iter().map(|(name, node)| (name.as_str(), *node))
    }

    pub(crate) fn apply_absent_fields(
        &mut self,
        text: &str,
        protocol: u32,
        registries: &Report,
    ) -> Result<(), KeysError> {
        let absent: AbsentFile =
            serde_json::from_str(text).map_err(|source| KeysError::AbsentParse { source })?;
        for row in &absent.fields {
            if row.place.holds(protocol) && self.has_root(&row.place) {
                self.apply_absent_field(row, registries)
                    .map_err(|source| row.place.error(source))?;
            }
        }
        for row in &absent.bare {
            if row.place.holds(protocol) && self.has_root(&row.place) {
                self.apply_bare_form(row, registries)
                    .map_err(|source| row.place.error(source))?;
            }
        }
        Ok(())
    }

    fn has_root(&self, place: &RowPlace) -> bool {
        match place.section {
            RowSection::Types => self.types.contains_key(&place.name),
            RowSection::Predicates => self.predicates.contains_key(&place.name),
            RowSection::Nodes => true,
        }
    }

    fn apply_absent_field(&mut self, row: &AbsentRow, report: &Report) -> Result<(), KeysError> {
        let (last, path) = row.place.path.split_last().ok_or(KeysError::AbsentPath)?;
        let record = self.place(&row.place, path, report)?;
        let field = self.field_of(record, last)?;
        let (shape, stated) = (field.shape, field.default.is_some());
        let optional = stated || matches!(self.resolve(shape)?, Node::Optional(_));
        let unstated = match (row.absent, optional) {
            (Meaning::Required | Meaning::EmptyBare, false)
            | (Meaning::None | Meaning::Default, true) => false,
            (Meaning::Default, false) => {
                let constant = match &row.default {
                    Some(StatedDefault::Object) => false,
                    Some(StatedDefault::Text) => !matches!(
                        self.resolve(shape)?,
                        Node::Entry(_) | Node::EntryOrInline(_)
                    ),
                    _ => true,
                };
                if constant {
                    return Err(KeysError::AbsentConstant);
                }
                true
            }
            (Meaning::OtherForm, _) => false,
            (Meaning::Required | Meaning::EmptyBare, true) | (Meaning::None, false) => {
                return Err(KeysError::AbsentDisagrees);
            }
        };
        if unstated {
            self.field_of(record, last)?.default = Some(FieldDefault::Unstated);
        }
        Ok(())
    }

    fn apply_bare_form(&mut self, row: &BareRow, report: &Report) -> Result<(), KeysError> {
        let record = self.place(&row.place, &row.place.path, report)?;
        match self.nodes.get_mut(record.0) {
            Some(Node::Record { bare, .. }) => {
                *bare = Some(BareForm {
                    field: row.bare.clone(),
                    holds: if row.item {
                        BareHolds::Element
                    } else {
                        BareHolds::Value
                    },
                });
                Ok(())
            }
            _ => Err(KeysError::AbsentPath),
        }
    }

    fn field_of(&mut self, record: NodeId, name: &str) -> Result<&mut Field, KeysError> {
        match self.nodes.get_mut(record.0) {
            Some(Node::Record { fields, .. }) => fields
                .iter_mut()
                .find(|field| field.name == name)
                .ok_or(KeysError::AbsentPath),
            _ => Err(KeysError::AbsentPath),
        }
    }

    fn place(
        &self,
        place: &RowPlace,
        path: &[String],
        report: &Report,
    ) -> Result<NodeId, KeysError> {
        let mut node = match place.section {
            RowSection::Types => self.component(&place.name)?.node,
            RowSection::Predicates => self.predicate(&place.name)?,
            RowSection::Nodes => self.named(&place.name)?,
        };
        for step in path {
            node = self.step(self.unwrapped(node)?, step, report)?;
        }
        self.unwrapped(node)
    }

    fn unwrapped(&self, mut node: NodeId) -> Result<NodeId, KeysError> {
        for _ in 0..=self.nodes.len() {
            node = match self.node(node)? {
                Node::Use(name) => self.named(name)?,
                Node::Optional(item) | Node::SavedNbt(item) => *item,
                _ => return Ok(node),
            };
        }
        Err(KeysError::UseReachesItself)
    }

    fn step(&self, node: NodeId, step: &str, report: &Report) -> Result<NodeId, KeysError> {
        let next = match (self.node(node)?, step) {
            (Node::Record { fields, .. }, _) => fields
                .iter()
                .find(|field| field.name == step)
                .map(|field| field.shape),
            (Node::List(list), "[]") => Some(list.item),
            (Node::Set(item), "[]") => Some(*item),
            (Node::Repeat(repeat), "[]") => Some(repeat.item),
            (Node::Multimap(multimap), "[]") => Some(multimap.item),
            (Node::Map { value, .. }, "{}") => Some(*value),
            (Node::EntryOrInline(entry), "inline") => entry.inline,
            (Node::Choice(choice), _) => {
                let index = match &choice.tag {
                    Tag::Bool(_) => step.parse().ok(),
                    Tag::Word(word) => word.word.iter().position(|word| word == step),
                    Tag::Entry(tag) => {
                        let registry = table_key(&tag.entry)?;
                        ordered(report, &registry)?
                            .into_iter()
                            .position(|name| name == step)
                    }
                };
                index.and_then(|index| choice.cases.get(index).copied())
            }
            _ => None,
        };
        next.ok_or(KeysError::AbsentPath)
    }

    pub(crate) fn check_levels(&self) -> Result<(), KeysError> {
        for (name, id) in &self.named {
            self.check_level(*id, &mut vec![name.as_str()])?;
        }
        Ok(())
    }

    fn check_level<'f>(&'f self, id: NodeId, path: &mut Vec<&'f str>) -> Result<(), KeysError> {
        let node = self.node(id)?;
        if let Node::Use(name) = node {
            if path.contains(&name.as_str()) {
                return Err(KeysError::NoLevelBetween {
                    path: path.iter().map(|name| (*name).to_owned()).collect(),
                });
            }
            path.push(name);
            self.check_level(self.named(name)?, path)?;
            path.pop();
            return Ok(());
        }
        for child in node.children() {
            if child.level == Level::Same {
                self.check_level(child.node, path)?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct AbsentFile {
    fields: Vec<AbsentRow>,
    bare: Vec<BareRow>,
}

#[derive(Deserialize)]
enum RowSection {
    #[serde(rename = "types")]
    Types,
    #[serde(rename = "predicates")]
    Predicates,
    #[serde(rename = "nodes")]
    Nodes,
}

#[derive(Deserialize)]
struct RowPlace {
    #[serde(rename = "in")]
    section: RowSection,
    name: String,
    path: Vec<String>,
    protocols: [u32; 2],
}

impl RowPlace {
    fn holds(&self, protocol: u32) -> bool {
        let [first, last] = self.protocols;
        (first..=last).contains(&protocol)
    }

    fn error(&self, source: KeysError) -> KeysError {
        KeysError::AbsentRow {
            name: self.name.clone(),
            path: self.path.join("."),
            source: Box::new(source),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Meaning {
    Required,
    EmptyBare,
    None,
    Default,
    OtherForm,
}

enum StatedDefault {
    Object,
    Text,
    Other,
}

impl<'de> Deserialize<'de> for StatedDefault {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StatedDefaultVisitor)
    }
}

struct StatedDefaultVisitor;

impl<'de> Visitor<'de> for StatedDefaultVisitor {
    type Value = StatedDefault;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a default value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<StatedDefault, E> {
        Ok(StatedDefault::Other)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<StatedDefault, E> {
        Ok(StatedDefault::Other)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<StatedDefault, E> {
        Ok(StatedDefault::Other)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<StatedDefault, E> {
        Ok(StatedDefault::Other)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<StatedDefault, E> {
        Ok(StatedDefault::Text)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<StatedDefault, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(StatedDefault::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<StatedDefault, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(StatedDefault::Object)
    }
}

#[derive(Deserialize)]
struct AbsentRow {
    #[serde(flatten)]
    place: RowPlace,
    absent: Meaning,
    default: Option<StatedDefault>,
}

#[derive(Deserialize)]
struct BareRow {
    #[serde(flatten)]
    place: RowPlace,
    bare: String,
    #[serde(default)]
    item: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Root {
    pub node: NodeId,
    pub saved: Saved,
    pub swap_animation: SwapAnimation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Same,
    Deeper,
}

#[derive(Clone, Copy)]
pub(crate) struct Child {
    pub node: NodeId,
    pub level: Level,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Saved {
    Saved,
    NotSaved,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwapAnimation {
    Keep,
    Ignore,
}

pub(crate) struct BareForm {
    pub field: String,
    pub holds: BareHolds,
}

#[derive(Clone, Copy)]
pub(crate) enum BareHolds {
    Value,
    Element,
}

pub(crate) enum Node {
    Unit,
    Bool,
    Byte(OutOfRange),
    Int(IntRange),
    FixedInt(IntForm),
    Long,
    Float(FloatRange),
    Double,
    String(StringShape),
    Name,
    TagName,
    Entry(String),
    Word(Vec<Word>),
    Text,
    Nbt(NbtForm),
    Position,
    Bounds(Number),
    Optional(NodeId),
    List(ListShape),
    Repeat(RepeatShape),
    Record {
        fields: Vec<Field>,
        bare: Option<BareForm>,
    },
    Set(NodeId),
    Map {
        key: NodeId,
        value: NodeId,
    },
    Multimap(MultimapShape),
    KeyedMap(KeyedMapShape),
    EntryOrInline(EntryOrInlineShape),
    EntrySet(String),
    Choice(ChoiceShape),
    Stack,
    WireStack(WireStackShape),
    Slots(SlotsShape),
    TypedNbt(String),
    SavedNbt(NodeId),
    Use(String),
}

impl Node {
    fn registries(&self) -> Vec<&str> {
        match self {
            Self::Entry(registry) | Self::EntrySet(registry) | Self::TypedNbt(registry) => {
                vec![registry.as_str()]
            }
            Self::EntryOrInline(entry) => vec![entry.registry.as_str()],
            Self::Choice(choice) => match &choice.tag {
                Tag::Entry(tag) => vec![tag.entry.as_str()],
                Tag::Bool(_) | Tag::Word(_) => Vec::new(),
            },
            Self::KeyedMap(map) => map.keys.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    pub fn children(&self) -> Vec<Child> {
        let same = |node: NodeId| Child {
            node,
            level: Level::Same,
        };
        let deeper = |node: NodeId| Child {
            node,
            level: Level::Deeper,
        };
        match self {
            Self::Optional(item) | Self::SavedNbt(item) => vec![same(*item)],
            Self::List(list) => vec![match list.single {
                Single::Bare => same(list.item),
                Single::List => deeper(list.item),
            }],
            Self::Repeat(repeat) => vec![match repeat.saved {
                ArrayForm::IntArray => same(repeat.item),
                ArrayForm::List => deeper(repeat.item),
            }],
            Self::Record { fields, .. } => fields.iter().map(|field| deeper(field.shape)).collect(),
            Self::Set(item) => vec![deeper(*item)],
            Self::Map { key, value } => vec![deeper(*key), deeper(*value)],
            Self::Multimap(multimap) => vec![deeper(multimap.item)],
            Self::EntryOrInline(entry) => entry.inline.iter().copied().map(same).collect(),
            Self::Choice(choice) => choice.cases.iter().copied().map(same).collect(),
            Self::Unit
            | Self::Bool
            | Self::Byte(_)
            | Self::Int(_)
            | Self::FixedInt(_)
            | Self::Long
            | Self::Float(_)
            | Self::Double
            | Self::String(_)
            | Self::Name
            | Self::TagName
            | Self::Entry(_)
            | Self::Word(_)
            | Self::Text
            | Self::Nbt(_)
            | Self::Position
            | Self::Bounds(_)
            | Self::KeyedMap(_)
            | Self::EntrySet(_)
            | Self::Stack
            | Self::WireStack(_)
            | Self::Slots(_)
            | Self::TypedNbt(_)
            | Self::Use(_) => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum OutOfRange {
    #[default]
    #[serde(skip)]
    Error,
    #[serde(rename = "clamp")]
    Clamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BytePayload {
    wire: OutOfRange,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IntRange {
    pub min: Option<i32>,
    pub max: Option<i32>,
    #[serde(default)]
    pub wire: Wire,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum Wire {
    #[default]
    #[serde(skip)]
    Unchecked,
    #[serde(rename = "checked")]
    Checked,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum IntForm {
    #[default]
    #[serde(skip)]
    Plain,
    #[serde(rename = "colour")]
    Colour,
    #[serde(rename = "int_colour")]
    IntColour,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum FloatRange {
    Any(AnyWord),
    Range(FloatLimits),
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
pub(crate) enum AnyWord {
    #[serde(rename = "any")]
    Any,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FloatLimits {
    pub min: f32,
    pub max: f32,
    #[serde(default)]
    pub min_exclusive: bool,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StringShape {
    pub max: Option<u32>,
    pub chars: Option<[u32; 2]>,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum NbtForm {
    #[default]
    #[serde(skip)]
    Network,
    #[serde(rename = "snbt")]
    Snbt,
    #[serde(rename = "compound")]
    Compound,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NbtPayload {
    saved: NbtForm,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
pub(crate) enum Number {
    #[serde(rename = "int")]
    Int,
    #[serde(rename = "double")]
    Double,
}

#[derive(PartialEq)]
pub(crate) struct Word {
    pub id: i32,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Words {
    Listed(Vec<String>),
    Numbered(BTreeMap<String, i32>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListShape {
    pub item: NodeId,
    pub min: Option<u32>,
    pub max: Option<u32>,
    #[serde(default)]
    pub single: Single,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum Single {
    #[default]
    #[serde(skip)]
    List,
    #[serde(rename = "bare")]
    Bare,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RepeatShape {
    pub item: NodeId,
    pub count: u32,
    #[serde(default)]
    pub saved: ArrayForm,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
pub(crate) enum ArrayForm {
    #[default]
    #[serde(skip)]
    List,
    #[serde(rename = "int_array")]
    IntArray,
}

pub(crate) struct Field {
    pub name: String,
    pub shape: NodeId,
    pub default: Option<FieldDefault>,
    pub write: Write,
    pub held: Held,
    pub read: Read,
}

pub(crate) enum FieldDefault {
    Unread,
    Unstated,
    Constant(Vec<u8>),
    Field(String),
}

#[derive(Clone, Copy, Default, Deserialize)]
pub(crate) enum Write {
    #[default]
    #[serde(skip)]
    Default,
    #[serde(rename = "always")]
    Always,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub(crate) enum Read {
    #[default]
    #[serde(skip)]
    Strict,
    #[serde(rename = "lenient")]
    Lenient,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub(crate) enum Held {
    #[default]
    #[serde(skip)]
    Yes,
    #[serde(rename = "no")]
    No,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemShape {
    item: NodeId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MapShape {
    key: NodeId,
    value: NodeId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MultimapShape {
    pub item: NodeId,
    pub key: String,
    pub max: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyedMapShape {
    pub keys: Vec<String>,
    pub value: KeyedValue,
    pub max: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum KeyedValue {
    #[serde(rename = "own")]
    Own,
    #[serde(rename = "predicate")]
    Predicate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EntryOrInlineShape {
    pub registry: String,
    #[serde(default, deserialize_with = "inline_node")]
    pub inline: Option<NodeId>,
    #[serde(default)]
    pub saved: InlineForm,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub(crate) enum InlineForm {
    #[default]
    #[serde(skip)]
    Both,
    #[serde(rename = "wire_only")]
    WireOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChoiceShape {
    pub tag: Tag,
    pub saved: Option<Order>,
    pub cases: Vec<NodeId>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Tag {
    Bool(BoolWord),
    Entry(EntryTag),
    Word(WordTag),
}

#[derive(Clone, Copy, Deserialize)]
pub(crate) enum BoolWord {
    #[serde(rename = "bool")]
    Bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EntryTag {
    pub key: String,
    pub entry: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WordTag {
    pub key: String,
    pub word: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Order {
    pub order: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlotsShape {
    pub max: u32,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WireStackShape {
    pub empty: EmptyStack,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EmptyStack {
    Allowed,
    Refused,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
enum NotSavedWord {
    #[serde(rename = "none")]
    None,
}

#[derive(Deserialize)]
enum IgnoreWord {
    #[serde(rename = "ignore")]
    Ignore,
}

fn inline_node<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<NodeId>, D::Error> {
    let inline: Vec<NodeId> = Vec::deserialize(deserializer)?;
    Ok(inline.first().copied())
}

fn leaf<E: de::Error>(kind: &str) -> Result<Node, E> {
    Ok(match kind {
        "unit" => Node::Unit,
        "bool" => Node::Bool,
        "byte" => Node::Byte(OutOfRange::Error),
        "fixed_int" => Node::FixedInt(IntForm::Plain),
        "long" => Node::Long,
        "double" => Node::Double,
        "name" => Node::Name,
        "tag_name" => Node::TagName,
        "text" => Node::Text,
        "nbt" => Node::Nbt(NbtForm::Network),
        "position" => Node::Position,
        "stack" => Node::Stack,
        other => return Err(E::custom(format!("{other}: not a leaf kind"))),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Root,
    Inner,
}

struct ShapeSeed<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
    place: Place,
}

impl<'n, R: ReadConstant> ShapeSeed<'n, R> {
    fn inner(nodes: &'n mut Vec<Node>, reader: R) -> Self {
        Self {
            nodes,
            reader,
            place: Place::Inner,
        }
    }

    fn kind<'de, A: MapAccess<'de>>(&mut self, kind: &str, map: &mut A) -> Result<Node, A::Error> {
        Ok(match kind {
            "unit" => {
                map.next_value::<Empty>()?;
                Node::Unit
            }
            "byte" => Node::Byte(map.next_value::<BytePayload>()?.wire),
            "int" => Node::Int(map.next_value()?),
            "fixed_int" => Node::FixedInt(map.next_value()?),
            "float" => Node::Float(map.next_value()?),
            "string" => Node::String(map.next_value()?),
            "entry" => Node::Entry(map.next_value()?),
            "word" => Node::Word(match map.next_value()? {
                Words::Listed(names) => (0..)
                    .zip(names)
                    .map(|(id, name)| Word { id, name })
                    .collect(),
                Words::Numbered(names) => {
                    let mut words: Vec<Word> = names
                        .into_iter()
                        .map(|(name, id)| Word { id, name })
                        .collect();
                    words.sort_by_key(|word| word.id);
                    words
                }
            }),
            "nbt" => Node::Nbt(map.next_value::<NbtPayload>()?.saved),
            "bounds" => Node::Bounds(map.next_value()?),
            "optional" => Node::Optional(
                map.next_value_seed(ShapeSeed::inner(self.nodes, self.reader))?
                    .node,
            ),
            "list" => map.next_value_seed(self.composite(Parent::List))?,
            "repeat" => map.next_value_seed(self.composite(Parent::Repeat))?,
            "record" => map.next_value_seed(self.composite(Parent::Record))?,
            "set" => map.next_value_seed(self.composite(Parent::Set))?,
            "map" => map.next_value_seed(self.composite(Parent::Map))?,
            "multimap" => map.next_value_seed(self.composite(Parent::Multimap))?,
            "keyed_map" => Node::KeyedMap(map.next_value()?),
            "entry_or_inline" => map.next_value_seed(self.composite(Parent::EntryOrInline))?,
            "entry_set" => Node::EntrySet(map.next_value()?),
            "choice" => map.next_value_seed(self.composite(Parent::Choice))?,
            "slots" => Node::Slots(map.next_value()?),
            "wire_stack" => Node::WireStack(map.next_value()?),
            "typed_nbt" => Node::TypedNbt(map.next_value()?),
            "saved_nbt" => Node::SavedNbt(
                map.next_value_seed(ShapeSeed::inner(self.nodes, self.reader))?
                    .node,
            ),
            "use" => Node::Use(map.next_value()?),
            other => return Err(de::Error::custom(format!("{other}: not a kind"))),
        })
    }

    fn composite(&mut self, parent: Parent) -> Composite<'_, R> {
        Composite {
            nodes: self.nodes,
            reader: self.reader,
            parent,
        }
    }

    fn root(self, node: Node, saved: Saved, swap_animation: SwapAnimation) -> Root {
        self.nodes.push(node);
        Root {
            node: NodeId(self.nodes.len() - 1),
            saved,
            swap_animation,
        }
    }
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for ShapeSeed<'_, R> {
    type Value = Root;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Root, D::Error> {
        let place = self.place;
        let root = deserializer.deserialize_any(self)?;
        if place == Place::Inner
            && (root.saved == Saved::NotSaved || root.swap_animation == SwapAnimation::Ignore)
        {
            return Err(de::Error::custom(
                "saved and swap_animation are attributes of a root",
            ));
        }
        Ok(root)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for ShapeSeed<'_, R> {
    type Value = Root;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a shape: the name of a leaf kind, or a map with one kind")
    }

    fn visit_str<E: de::Error>(self, kind: &str) -> Result<Root, E> {
        Ok(self.root(leaf(kind)?, Saved::Saved, SwapAnimation::Keep))
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<Root, A::Error> {
        let mut node = None;
        let mut bare = None;
        let mut saved = Saved::Saved;
        let mut swap_animation = SwapAnimation::Keep;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "bare" => bare = Some(map.next_value::<String>()?),
                "saved" => {
                    map.next_value::<NotSavedWord>()?;
                    saved = Saved::NotSaved;
                }
                "swap_animation" => {
                    map.next_value::<IgnoreWord>()?;
                    swap_animation = SwapAnimation::Ignore;
                }
                kind if node.is_none() => node = Some(self.kind(kind, &mut map)?),
                kind => return Err(de::Error::custom(format!("{kind}: a second kind"))),
            }
        }
        let mut node = node.ok_or_else(|| de::Error::custom("a shape without a kind"))?;
        match (&mut node, bare) {
            (Node::Record { bare: form, .. }, bare) => {
                *form = bare.map(|field| BareForm {
                    field,
                    holds: BareHolds::Value,
                });
            }
            (_, Some(_)) => return Err(de::Error::custom("bare is an attribute of a record")),
            (_, None) => {}
        }
        Ok(self.root(node, saved, swap_animation))
    }
}

#[derive(Clone, Copy)]
enum Parent {
    List,
    Repeat,
    Record,
    Set,
    Map,
    Multimap,
    EntryOrInline,
    Choice,
}

const ITEM: &[&str] = &["item"];
const CASES: &str = "cases";
const INLINE: &str = "inline";

struct Composite<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
    parent: Parent,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for Composite<'_, R> {
    type Value = Node;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Node, D::Error> {
        match self.parent {
            Parent::Record => deserializer.deserialize_seq(self),
            Parent::List
            | Parent::Repeat
            | Parent::Set
            | Parent::Map
            | Parent::Multimap
            | Parent::EntryOrInline
            | Parent::Choice => deserializer.deserialize_map(self),
        }
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for Composite<'_, R> {
    type Value = Node;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("the attributes of a kind that holds a shape")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
        let mut fields = Vec::new();
        while let Some(field) = seq.next_element_seed(FieldSeed {
            nodes: &mut *self.nodes,
            reader: self.reader,
        })? {
            fields.push(field);
        }
        Ok(Node::Record { fields, bare: None })
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Node, A::Error> {
        let keys = match self.parent {
            Parent::List | Parent::Repeat | Parent::Set | Parent::Multimap => ITEM,
            Parent::Map => &["key", "value"],
            Parent::EntryOrInline => &[INLINE],
            Parent::Choice => &[CASES],
            Parent::Record => &[],
        };
        let attributes =
            MapAccessDeserializer::new(Children::new(map, self.nodes, self.reader, keys));
        Ok(match self.parent {
            Parent::List => Node::List(ListShape::deserialize(attributes)?),
            Parent::Repeat => Node::Repeat(RepeatShape::deserialize(attributes)?),
            Parent::Set => Node::Set(ItemShape::deserialize(attributes)?.item),
            Parent::Map => {
                let MapShape { key, value } = MapShape::deserialize(attributes)?;
                Node::Map { key, value }
            }
            Parent::Multimap => Node::Multimap(MultimapShape::deserialize(attributes)?),
            Parent::EntryOrInline => {
                Node::EntryOrInline(EntryOrInlineShape::deserialize(attributes)?)
            }
            Parent::Choice => Node::Choice(ChoiceShape::deserialize(attributes)?),
            Parent::Record => return Err(de::Error::custom("a record is a list of fields")),
        })
    }
}

struct FieldSeed<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for FieldSeed<'_, R> {
    type Value = Field;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Field, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for FieldSeed<'_, R> {
    type Value = Field;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a field of a record")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Field, A::Error> {
        const KEYS: &[&str] = &["name", "shape", "default", "write", "held", "read"];
        let mut name = None;
        let mut shape = None;
        let mut default = None;
        let mut write = Write::Default;
        let mut held = Held::Yes;
        let mut read = Read::Strict;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "name" => name = Some(map.next_value::<String>()?),
                "shape" => {
                    let seed = ShapeSeed::inner(&mut *self.nodes, self.reader);
                    shape = Some(map.next_value_seed(seed)?.node);
                }
                "default" => {
                    let node = shape.ok_or_else(|| {
                        de::Error::custom("the default of a field comes before its shape")
                    })?;
                    default = Some(map.next_value_seed(DefaultSeed {
                        reader: self.reader,
                        node,
                    })?);
                }
                "write" => write = map.next_value()?,
                "held" => held = map.next_value()?,
                "read" => read = map.next_value()?,
                other => return Err(de::Error::unknown_field(other, KEYS)),
            }
        }
        Ok(Field {
            name: name.ok_or_else(|| de::Error::missing_field("name"))?,
            shape: shape.ok_or_else(|| de::Error::missing_field("shape"))?,
            default,
            write,
            held,
            read,
        })
    }
}

struct Cases<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for Cases<'_, R> {
    type Value = Vec<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<usize>, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for Cases<'_, R> {
    type Value = Vec<usize>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a list of shapes")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<usize>, A::Error> {
        let mut cases = Vec::new();
        while let Some(case) = seq.next_element_seed(ShapeSeed::inner(self.nodes, self.reader))? {
            cases.push(case.node.0);
        }
        Ok(cases)
    }
}

struct Inline<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for Inline<'_, R> {
    type Value = Vec<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<usize>, D::Error> {
        deserializer.deserialize_option(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for Inline<'_, R> {
    type Value = Vec<usize>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a shape or null")
    }

    fn visit_none<E: de::Error>(self) -> Result<Vec<usize>, E> {
        Ok(Vec::new())
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<usize>, D::Error> {
        let root = ShapeSeed::inner(self.nodes, self.reader).deserialize(deserializer)?;
        Ok(vec![root.node.0])
    }
}

#[derive(Clone, Copy)]
enum Value {
    Attribute,
    Shape,
    Inline,
    Shapes,
}

struct Children<'n, A, R> {
    map: A,
    nodes: &'n mut Vec<Node>,
    reader: R,
    keys: &'static [&'static str],
    value: Value,
}

impl<'n, A, R> Children<'n, A, R> {
    fn new(map: A, nodes: &'n mut Vec<Node>, reader: R, keys: &'static [&'static str]) -> Self {
        Self {
            map,
            nodes,
            reader,
            keys,
            value: Value::Attribute,
        }
    }
}

impl<'de, A: MapAccess<'de>, R: ReadConstant> MapAccess<'de> for Children<'_, A, R> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        let Some(key) = self.map.next_key::<String>()? else {
            return Ok(None);
        };
        self.value = match key.as_str() {
            key if !self.keys.contains(&key) => Value::Attribute,
            CASES => Value::Shapes,
            INLINE => Value::Inline,
            _ => Value::Shape,
        };
        let key: StringDeserializer<A::Error> = key.into_deserializer();
        seed.deserialize(key).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        match self.value {
            Value::Attribute => self.map.next_value_seed(seed),
            Value::Shape => {
                let root = self
                    .map
                    .next_value_seed(ShapeSeed::inner(self.nodes, self.reader))?;
                let id: UsizeDeserializer<A::Error> = root.node.0.into_deserializer();
                seed.deserialize(id)
            }
            Value::Inline => {
                let inline = self.map.next_value_seed(Inline {
                    nodes: self.nodes,
                    reader: self.reader,
                })?;
                seed.deserialize(SeqDeserializer::new(inline.into_iter()))
            }
            Value::Shapes => {
                let cases = self.map.next_value_seed(Cases {
                    nodes: self.nodes,
                    reader: self.reader,
                })?;
                seed.deserialize(SeqDeserializer::new(cases.into_iter()))
            }
        }
    }
}

struct Named<'n, R> {
    nodes: &'n mut Vec<Node>,
    reader: R,
    place: Place,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for Named<'_, R> {
    type Value = BTreeMap<String, Root>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for Named<'_, R> {
    type Value = BTreeMap<String, Root>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a map from a name to a shape")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut roots = BTreeMap::new();
        while let Some(name) = map.next_key::<String>()? {
            let root = map.next_value_seed(ShapeSeed {
                nodes: &mut *self.nodes,
                reader: self.reader,
                place: self.place,
            })?;
            roots.insert(name, root);
        }
        Ok(roots)
    }
}

struct FileSeed<R> {
    reader: R,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for FileSeed<R> {
    type Value = ShapeFile;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<ShapeFile, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for FileSeed<R> {
    type Value = ShapeFile;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a shape file")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ShapeFile, A::Error> {
        const SECTIONS: &[&str] = &["types", "predicates", "nodes", "roots"];
        let mut nodes = Vec::new();
        let mut sections = [None, None, None, None];
        while let Some(key) = map.next_key::<String>()? {
            let index = SECTIONS
                .iter()
                .position(|section| *section == key)
                .ok_or_else(|| de::Error::unknown_field(&key, SECTIONS))?;
            let place = if index == 0 {
                Place::Root
            } else {
                Place::Inner
            };
            let roots = map.next_value_seed(Named {
                nodes: &mut nodes,
                reader: self.reader,
                place,
            })?;
            if let Some(section) = sections.get_mut(index) {
                *section = Some(roots);
            }
        }
        let [types, predicates, named, roots] = sections;
        let ids = |name: &'static str, roots: Option<BTreeMap<String, Root>>| {
            let roots = roots.ok_or_else(|| de::Error::missing_field(name))?;
            Ok(roots
                .into_iter()
                .map(|(name, root)| (name, root.node))
                .collect())
        };
        Ok(ShapeFile {
            types: types.ok_or_else(|| de::Error::missing_field("types"))?,
            predicates: ids("predicates", predicates)?,
            named: ids("nodes", named)?,
            roots: ids("roots", Some(roots.unwrap_or_default()))?,
            nodes,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Scalar<'a> {
    Bool(bool),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
    Str(&'a str),
}

impl<'a> Scalar<'a> {
    pub(crate) fn int<T: TryFrom<i64> + TryFrom<u64>, E: de::Error>(self) -> Result<T, E> {
        let int = match self {
            Self::Signed(value) => T::try_from(value).ok(),
            Self::Unsigned(value) => T::try_from(value).ok(),
            Self::Bool(_) | Self::Float(_) | Self::Str(_) => return Err(mismatch()),
        };
        int.ok_or_else(|| E::custom("a number out of the range of its kind"))
    }

    pub(crate) fn single<E: de::Error>(self) -> Result<f32, E> {
        match self {
            Self::Signed(value) => Ok(value as f32),
            Self::Unsigned(value) => Ok(value as f32),
            Self::Float(value) => Ok(value as f32),
            Self::Bool(_) | Self::Str(_) => Err(mismatch()),
        }
    }

    pub(crate) fn double<E: de::Error>(self) -> Result<f64, E> {
        match self {
            Self::Signed(value) => Ok(value as f64),
            Self::Unsigned(value) => Ok(value as f64),
            Self::Float(value) => Ok(value),
            Self::Bool(_) | Self::Str(_) => Err(mismatch()),
        }
    }

    pub(crate) fn text<E: de::Error>(self) -> Result<&'a str, E> {
        match self {
            Self::Str(text) => Ok(text),
            Self::Bool(_) | Self::Signed(_) | Self::Unsigned(_) | Self::Float(_) => Err(mismatch()),
        }
    }
}

pub(crate) fn mismatch<E: de::Error>() -> E {
    E::custom("a value of a form that the shape does not take")
}

pub(crate) trait ReadConstant: Copy {
    fn scalar<E: de::Error>(self, shape: NodeId, scalar: Scalar<'_>) -> Result<FieldDefault, E>;

    fn seq<'de, A: SeqAccess<'de>>(self, shape: NodeId, seq: A) -> Result<FieldDefault, A::Error>;

    fn map<'de, A: MapAccess<'de>>(
        self,
        shape: NodeId,
        map: Prefixed<A>,
    ) -> Result<FieldDefault, A::Error>;
}

#[derive(Clone, Copy)]
pub(crate) struct SkipConstants;

impl ReadConstant for SkipConstants {
    fn scalar<E: de::Error>(self, _: NodeId, _: Scalar<'_>) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Unread)
    }

    fn seq<'de, A: SeqAccess<'de>>(self, _: NodeId, mut seq: A) -> Result<FieldDefault, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(FieldDefault::Unread)
    }

    fn map<'de, A: MapAccess<'de>>(
        self,
        _: NodeId,
        mut map: Prefixed<A>,
    ) -> Result<FieldDefault, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(FieldDefault::Unread)
    }
}

struct DefaultSeed<R> {
    reader: R,
    node: NodeId,
}

impl<'de, R: ReadConstant> DeserializeSeed<'de> for DefaultSeed<R> {
    type Value = FieldDefault;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<FieldDefault, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de, R: ReadConstant> Visitor<'de> for DefaultSeed<R> {
    type Value = FieldDefault;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a default: a value of the field, or a map with the key field")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<FieldDefault, E> {
        self.reader.scalar(self.node, Scalar::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<FieldDefault, E> {
        self.reader.scalar(self.node, Scalar::Signed(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<FieldDefault, E> {
        self.reader.scalar(self.node, Scalar::Unsigned(value))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<FieldDefault, E> {
        self.reader.scalar(self.node, Scalar::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<FieldDefault, E> {
        self.reader.scalar(self.node, Scalar::Str(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<FieldDefault, A::Error> {
        self.reader.seq(self.node, seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FieldDefault, A::Error> {
        let first = map.next_key::<String>()?;
        if first.as_deref() == Some("field") {
            let name = map.next_value::<String>()?;
            if map.next_key::<IgnoredAny>()?.is_some() {
                return Err(de::Error::custom(
                    "a reference to a field with a second key",
                ));
            }
            return Ok(FieldDefault::Field(name));
        }
        self.reader.map(self.node, Prefixed { first, map })
    }
}

pub(crate) struct Prefixed<A> {
    first: Option<String>,
    map: A,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Prefixed<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        match self.first.take() {
            Some(key) => {
                let key: StringDeserializer<A::Error> = key.into_deserializer();
                seed.deserialize(key).map(Some)
            }
            None => self.map.next_key_seed(seed),
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        self.map.next_value_seed(seed)
    }
}

pub(crate) fn read<R: ReadConstant>(text: &str, reader: R) -> Result<ShapeFile, KeysError> {
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let file = FileSeed { reader }
        .deserialize(&mut deserializer)
        .map_err(|source| KeysError::ShapeParse { source })?;
    deserializer
        .end()
        .map_err(|source| KeysError::ShapeParse { source })?;
    Ok(file)
}

pub(crate) fn table_key(registry: &str) -> Result<String, KeysError> {
    ResourceLocation::read(registry)
        .map(|location| location.to_string())
        .map_err(|source| KeysError::BadRegistryName {
            registry: registry.to_owned(),
            source,
        })
}
