use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, Visitor};

pub const SHAPES: &str = "docs/spec/fixtures/item-component-shapes.json";
pub const COMPONENT_TYPE: &str = "minecraft:data_component_type";
pub const PREDICATE_TYPE: &str = "minecraft:data_component_predicate_type";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeFile {
    pub types: BTreeMap<String, Root>,
    pub predicates: BTreeMap<String, Node>,
    pub nodes: BTreeMap<String, Node>,
}

impl ShapeFile {
    pub fn named(&self, name: &str) -> Result<&Node, String> {
        self.nodes
            .get(name)
            .ok_or_else(|| format!("{SHAPES}: {name}: no such node"))
    }
}

pub struct Root {
    pub node: Node,
    pub saved: Saved,
    pub swap_animation: SwapAnimation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Saved,
    NotSaved,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SwapAnimation {
    Keep,
    Ignore,
}

pub enum Node {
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
    Entry(String),
    Word(Vec<i32>),
    Text,
    Nbt(NbtForm),
    Position,
    Bounds(Number),
    Optional(Box<Node>),
    List(Box<ListShape<Node>>),
    Repeat(Box<RepeatShape<Node>>),
    Record {
        fields: Vec<Field>,
        bare: Option<String>,
    },
    Set(Box<Node>),
    Map {
        key: Box<Node>,
        value: Box<Node>,
    },
    Multimap(Box<MultimapShape<Node>>),
    KeyedMap(KeyedMapShape),
    EntryOrInline(Box<EntryOrInlineShape>),
    EntrySet(String),
    Choice(Box<ChoiceShape>),
    Stack,
    Slots(SlotsShape),
    TypedNbt(String),
    SavedNbt(Box<Node>),
    Use(String),
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum OutOfRange {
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

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntRange {
    pub min: Option<i32>,
    pub max: Option<i32>,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum IntForm {
    #[default]
    #[serde(skip)]
    Plain,
    #[serde(rename = "colour")]
    Colour,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
pub enum FloatRange {
    Any(AnyWord),
    Range(FloatLimits),
}

#[derive(Clone, Copy, Deserialize)]
pub enum AnyWord {
    #[serde(rename = "any")]
    Any,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatLimits {
    pub min: f32,
    pub max: f32,
    #[serde(default)]
    pub min_exclusive: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StringShape {
    pub max: Option<u32>,
    pub chars: Option<[u32; 2]>,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum NbtForm {
    #[default]
    #[serde(skip)]
    Network,
    #[serde(rename = "snbt")]
    Snbt,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NbtPayload {
    saved: NbtForm,
}

#[derive(Clone, Copy, Deserialize)]
pub enum Number {
    #[serde(rename = "int")]
    Int,
    #[serde(rename = "double")]
    Double,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Words {
    Listed(Vec<String>),
    Numbered(BTreeMap<String, i32>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListShape<N> {
    pub item: N,
    pub min: Option<u32>,
    pub max: Option<u32>,
    #[serde(default)]
    pub single: Single,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum Single {
    #[default]
    #[serde(skip)]
    List,
    #[serde(rename = "bare")]
    Bare,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepeatShape<N> {
    pub item: N,
    pub count: u32,
    #[serde(default)]
    pub saved: ArrayForm,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum ArrayForm {
    #[default]
    #[serde(skip)]
    List,
    #[serde(rename = "int_array")]
    IntArray,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub shape: Node,
    pub default: Option<FieldDefault>,
    #[serde(default)]
    pub write: Write,
    #[serde(default)]
    pub held: Held,
}

pub enum FieldDefault {
    Constant,
    Field(String),
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum Write {
    #[default]
    #[serde(skip)]
    Default,
    #[serde(rename = "always")]
    Always,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum Held {
    #[default]
    #[serde(skip)]
    Yes,
    #[serde(rename = "no")]
    No,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemShape<N> {
    item: N,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MapShape<N> {
    key: N,
    value: N,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultimapShape<N> {
    pub item: N,
    pub key: String,
    pub max: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyedMapShape {
    pub keys: Vec<String>,
    pub value: KeyedValue,
    pub max: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum KeyedValue {
    #[serde(rename = "own")]
    Own,
    #[serde(rename = "predicate")]
    Predicate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryOrInlineShape {
    pub registry: String,
    pub inline: Option<Node>,
    #[serde(default)]
    pub saved: InlineForm,
}

#[derive(Clone, Copy, Default, Deserialize)]
pub enum InlineForm {
    #[default]
    #[serde(skip)]
    Both,
    #[serde(rename = "wire_only")]
    WireOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceShape {
    pub tag: Tag,
    pub saved: Option<Order>,
    pub cases: Vec<Node>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Tag {
    Bool(BoolWord),
    Entry(EntryTag),
    Word(WordTag),
}

#[derive(Clone, Copy, Deserialize)]
pub enum BoolWord {
    #[serde(rename = "bool")]
    Bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryTag {
    pub key: String,
    pub entry: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordTag {
    pub key: String,
    pub word: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    pub order: Vec<u8>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotsShape {
    pub max: u32,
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

struct Tagged {
    node: Node,
    saved: Saved,
    swap_animation: SwapAnimation,
}

struct NodeVisitor;

impl NodeVisitor {
    fn leaf<E: de::Error>(kind: &str) -> Result<Node, E> {
        Ok(match kind {
            "unit" => Node::Unit,
            "bool" => Node::Bool,
            "byte" => Node::Byte(OutOfRange::Error),
            "fixed_int" => Node::FixedInt(IntForm::Plain),
            "long" => Node::Long,
            "double" => Node::Double,
            "name" => Node::Name,
            "text" => Node::Text,
            "nbt" => Node::Nbt(NbtForm::Network),
            "position" => Node::Position,
            "stack" => Node::Stack,
            other => return Err(E::custom(format!("{other}: not a leaf kind"))),
        })
    }

    fn kind<'de, A: MapAccess<'de>>(kind: &str, map: &mut A) -> Result<Node, A::Error> {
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
                Words::Listed(words) => (0..).take(words.len()).collect(),
                Words::Numbered(words) => words.into_values().collect(),
            }),
            "nbt" => Node::Nbt(map.next_value::<NbtPayload>()?.saved),
            "bounds" => Node::Bounds(map.next_value()?),
            "optional" => Node::Optional(map.next_value()?),
            "list" => Node::List(map.next_value()?),
            "repeat" => Node::Repeat(map.next_value()?),
            "record" => Node::Record {
                fields: map.next_value()?,
                bare: None,
            },
            "set" => Node::Set(Box::new(map.next_value::<ItemShape<Node>>()?.item)),
            "map" => {
                let MapShape { key, value } = map.next_value::<MapShape<Node>>()?;
                Node::Map {
                    key: Box::new(key),
                    value: Box::new(value),
                }
            }
            "multimap" => Node::Multimap(map.next_value()?),
            "keyed_map" => Node::KeyedMap(map.next_value()?),
            "entry_or_inline" => Node::EntryOrInline(map.next_value()?),
            "entry_set" => Node::EntrySet(map.next_value()?),
            "choice" => Node::Choice(map.next_value()?),
            "slots" => Node::Slots(map.next_value()?),
            "typed_nbt" => Node::TypedNbt(map.next_value()?),
            "saved_nbt" => Node::SavedNbt(map.next_value()?),
            "use" => Node::Use(map.next_value()?),
            other => return Err(de::Error::custom(format!("{other}: not a kind"))),
        })
    }
}

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Tagged;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a shape: the name of a leaf kind, or a map with one kind")
    }

    fn visit_str<E: de::Error>(self, kind: &str) -> Result<Tagged, E> {
        Ok(Tagged {
            node: Self::leaf(kind)?,
            saved: Saved::Saved,
            swap_animation: SwapAnimation::Keep,
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Tagged, A::Error> {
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
                kind if node.is_none() => node = Some(Self::kind(kind, &mut map)?),
                kind => return Err(de::Error::custom(format!("{kind}: a second kind"))),
            }
        }
        let mut node = node.ok_or_else(|| de::Error::custom("a shape without a kind"))?;
        match (&mut node, bare) {
            (Node::Record { bare: field, .. }, bare) => *field = bare,
            (_, Some(_)) => return Err(de::Error::custom("bare is an attribute of a record")),
            (_, None) => {}
        }
        Ok(Tagged {
            node,
            saved,
            swap_animation,
        })
    }
}

impl<'de> Deserialize<'de> for Root {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tagged = deserializer.deserialize_any(NodeVisitor)?;
        Ok(Root {
            node: tagged.node,
            saved: tagged.saved,
            swap_animation: tagged.swap_animation,
        })
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tagged = deserializer.deserialize_any(NodeVisitor)?;
        if tagged.saved == Saved::NotSaved || tagged.swap_animation == SwapAnimation::Ignore {
            return Err(de::Error::custom(
                "saved and swap_animation are attributes of a root",
            ));
        }
        Ok(tagged.node)
    }
}

struct DefaultVisitor;

impl<'de> Visitor<'de> for DefaultVisitor {
    type Value = FieldDefault;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a constant, or a map with the key field")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Constant)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Constant)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Constant)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Constant)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<FieldDefault, E> {
        Ok(FieldDefault::Constant)
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<FieldDefault, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(FieldDefault::Constant)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FieldDefault, A::Error> {
        let Some(key) = map.next_key::<String>()? else {
            return Ok(FieldDefault::Constant);
        };
        if key == "field" {
            let field = map.next_value::<String>()?;
            if map.next_key::<IgnoredAny>()?.is_some() {
                return Err(de::Error::custom("a field default has one key"));
            }
            return Ok(FieldDefault::Field(field));
        }
        map.next_value::<IgnoredAny>()?;
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(FieldDefault::Constant)
    }
}

impl<'de> Deserialize<'de> for FieldDefault {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DefaultVisitor)
    }
}

pub fn parse(text: &str) -> Result<ShapeFile, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}
