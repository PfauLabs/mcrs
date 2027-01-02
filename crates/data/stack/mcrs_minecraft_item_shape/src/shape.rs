use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::name_table::NameTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RootId {
    Component(ComponentType),
    Predicate(u16),
    Named(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root {
    pub node: NodeId,
    pub wire: WireRead,
    pub equality: Equality,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireRead {
    Copy,
    Walk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Equality {
    Bytes,
    Walk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Unit,
    Bool,
    Byte(OutOfRange),
    Int {
        min: i32,
        max: i32,
        wire: Wire,
    },
    FixedInt(IntForm),
    Long,
    Float(FloatRange),
    Double,
    String {
        max: u32,
        chars: Option<CharRange>,
    },
    Name,
    TagName,
    Entry(NameTable),
    Word(&'static [Word]),
    Text,
    Nbt(NbtForm),
    Position,
    Bounds(Number),
    Optional(NodeId),
    List {
        item: NodeId,
        min: u32,
        max: u32,
        single: Single,
    },
    Repeat {
        item: NodeId,
        count: u32,
        saved: ArrayForm,
    },
    Record {
        fields: &'static [Field],
        bare: Option<Bare>,
    },
    Set {
        item: NodeId,
    },
    Map {
        key: NodeId,
        value: NodeId,
    },
    Multimap {
        item: NodeId,
        key: u8,
        max: u32,
    },
    KeyedMap {
        roots: Roots,
        max: u32,
    },
    EntryOrInline {
        registry: NameTable,
        inline: Option<NodeId>,
        saved: InlineForm,
    },
    EntrySet(NameTable),
    Choice {
        tag: Tag,
        order: Option<&'static [u8]>,
        cases: &'static [NodeId],
    },
    Stack,
    WireStack(EmptyStack),
    Slots {
        max: u32,
    },
    TypedNbt(NameTable),
    SavedNbt(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub shape: NodeId,
    pub default: FieldDefault,
    pub write: Write,
    pub held: Held,
    pub read: Read,
}

impl Field {
    #[must_use]
    pub const fn new(name: &'static str, shape: NodeId, default: FieldDefault) -> Self {
        Self {
            name,
            shape,
            default,
            write: Write::Default,
            held: Held::Yes,
            read: Read::Strict,
        }
    }

    #[must_use]
    pub(crate) const fn written_always(self) -> Self {
        Self {
            write: Write::Always,
            ..self
        }
    }

    #[must_use]
    pub(crate) const fn read_leniently(self) -> Self {
        Self {
            read: Read::Lenient,
            ..self
        }
    }

    #[must_use]
    pub(crate) const fn not_held(self) -> Self {
        Self {
            held: Held::No,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldDefault {
    Absent,
    Unstated,
    Constant(&'static [u8]),
    Field(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bare {
    Value(u8),
    Element(u8),
}

impl Bare {
    #[must_use]
    pub const fn field(self) -> u8 {
        match self {
            Self::Value(field) | Self::Element(field) => field,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    pub id: i32,
    pub name: &'static str,
}

impl Word {
    #[must_use]
    pub(crate) const fn new(id: i32, name: &'static str) -> Self {
        Self { id, name }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    Default,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    Unchecked,
    Checked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Strict,
    Lenient,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfRange {
    Error,
    Clamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntForm {
    Plain,
    Colour,
    IntColour,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FloatRange {
    Any,
    Closed { min: f32, max: f32 },
    AboveMin { min: f32, max: f32 },
}

impl FloatRange {
    pub fn contains(self, value: f32) -> bool {
        match self {
            Self::Any => true,
            Self::Closed { min, max } => {
                value.total_cmp(&min).is_ge() && value.total_cmp(&max).is_le()
            }
            Self::AboveMin { min, max } => {
                value.total_cmp(&min).is_gt() && value.total_cmp(&max).is_le()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharRange {
    pub first: u32,
    pub last: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NbtForm {
    Network,
    Snbt,
    Compound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Int,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Single {
    List,
    Bare,
}

impl Single {
    #[must_use]
    pub const fn nested_level(self, count: u32, level: u32) -> u32 {
        match self {
            Self::Bare if count == 1 => level,
            Self::Bare | Self::List => level.saturating_add(1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayForm {
    List,
    IntArray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roots {
    Component,
    Predicate,
    PredicateOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyStack {
    Allowed,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineForm {
    Both,
    WireOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Bool,
    Entry {
        key: &'static str,
        registry: NameTable,
    },
    Word {
        key: &'static str,
        words: &'static [&'static str],
    },
}
