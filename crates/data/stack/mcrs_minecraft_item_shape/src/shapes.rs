use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

use crate::name_table::NameTable;
use crate::shape::{
    ArrayForm, CharRange, Equality, Field, FieldDefault, FloatRange, InlineForm, IntForm, NbtForm,
    NodeId, Number, OutOfRange, Root, RootId, Roots, Shape, Single, Tag, Wire, WireRead, Word,
};
use crate::shape_table::ShapeTable;

pub const ATTRIBUTE_MODIFIER_PREDICATE_ATTRIBUTE: u8 = 0;
pub const ATTRIBUTE_MODIFIER_PREDICATE_ID: u8 = 1;
pub const ATTRIBUTE_MODIFIER_PREDICATE_AMOUNT: u8 = 2;
pub const ATTRIBUTE_MODIFIER_PREDICATE_OPERATION: u8 = 3;
pub const ATTRIBUTE_MODIFIER_PREDICATE_SLOT: u8 = 4;
pub const BLOCK_PREDICATE_BLOCKS: u8 = 0;
pub const BLOCK_PREDICATE_STATE: u8 = 1;
pub const BLOCK_PREDICATE_NBT: u8 = 2;
pub const BLOCK_PREDICATE_COMPONENTS: u8 = 3;
pub const BLOCK_PREDICATE_PREDICATES: u8 = 4;
pub const COLLECTION_ATTRIBUTE_MODIFIERS_CONTAINS: u8 = 0;
pub const COLLECTION_ATTRIBUTE_MODIFIERS_COUNT: u8 = 1;
pub const COLLECTION_ATTRIBUTE_MODIFIERS_SIZE: u8 = 2;
pub const COLLECTION_FIREWORK_EXPLOSIONS_CONTAINS: u8 = 0;
pub const COLLECTION_FIREWORK_EXPLOSIONS_COUNT: u8 = 1;
pub const COLLECTION_FIREWORK_EXPLOSIONS_SIZE: u8 = 2;
pub const COLLECTION_ITEMS_CONTAINS: u8 = 0;
pub const COLLECTION_ITEMS_COUNT: u8 = 1;
pub const COLLECTION_ITEMS_SIZE: u8 = 2;
pub const COLLECTION_MOB_EFFECTS_CONTAINS: u8 = 0;
pub const COLLECTION_MOB_EFFECTS_COUNT: u8 = 1;
pub const COLLECTION_MOB_EFFECTS_SIZE: u8 = 2;
pub const COLLECTION_STRINGS_CONTAINS: u8 = 0;
pub const COLLECTION_STRINGS_COUNT: u8 = 1;
pub const COLLECTION_STRINGS_SIZE: u8 = 2;
pub const COLLECTION_TEXTS_CONTAINS: u8 = 0;
pub const COLLECTION_TEXTS_COUNT: u8 = 1;
pub const COLLECTION_TEXTS_SIZE: u8 = 2;
pub const DATA_PACK_BLOCK_PREDICATE_BLOCKS: u8 = 0;
pub const DATA_PACK_BLOCK_PREDICATE_STATE: u8 = 1;
pub const DATA_PACK_BLOCK_PREDICATE_NBT: u8 = 2;
pub const DATA_PACK_BLOCK_PREDICATE_COMPONENTS: u8 = 3;
pub const DATA_PACK_BLOCK_PREDICATE_PREDICATES: u8 = 4;
pub const EFFECT_DETAILS_AMPLIFIER: u8 = 0;
pub const EFFECT_DETAILS_DURATION: u8 = 1;
pub const EFFECT_DETAILS_AMBIENT: u8 = 2;
pub const EFFECT_DETAILS_SHOW_PARTICLES: u8 = 3;
pub const EFFECT_DETAILS_SHOW_ICON: u8 = 4;
pub const EFFECT_DETAILS_HIDDEN_EFFECT: u8 = 5;
pub const EFFECT_INSTANCE_ID: u8 = 0;
pub const EFFECT_INSTANCE_AMPLIFIER: u8 = 1;
pub const EFFECT_INSTANCE_DURATION: u8 = 2;
pub const EFFECT_INSTANCE_AMBIENT: u8 = 3;
pub const EFFECT_INSTANCE_SHOW_PARTICLES: u8 = 4;
pub const EFFECT_INSTANCE_SHOW_ICON: u8 = 5;
pub const EFFECT_INSTANCE_HIDDEN_EFFECT: u8 = 6;
pub const ENCHANTMENT_PREDICATE_ENCHANTMENTS: u8 = 0;
pub const ENCHANTMENT_PREDICATE_LEVELS: u8 = 1;
pub const FILTERABLE_STRING_1024_RAW: u8 = 0;
pub const FILTERABLE_STRING_1024_FILTERED: u8 = 1;
pub const FILTERABLE_STRING_32_RAW: u8 = 0;
pub const FILTERABLE_STRING_32_FILTERED: u8 = 1;
pub const FILTERABLE_TEXT_RAW: u8 = 0;
pub const FILTERABLE_TEXT_FILTERED: u8 = 1;
pub const FIREWORK_EXPLOSION_SHAPE: u8 = 0;
pub const FIREWORK_EXPLOSION_COLORS: u8 = 1;
pub const FIREWORK_EXPLOSION_FADE_COLORS: u8 = 2;
pub const FIREWORK_EXPLOSION_HAS_TRAIL: u8 = 3;
pub const FIREWORK_EXPLOSION_HAS_TWINKLE: u8 = 4;
pub const FIREWORK_EXPLOSION_PREDICATE_SHAPE: u8 = 0;
pub const FIREWORK_EXPLOSION_PREDICATE_HAS_TWINKLE: u8 = 1;
pub const FIREWORK_EXPLOSION_PREDICATE_HAS_TRAIL: u8 = 2;
pub const ITEM_PREDICATE_ITEMS: u8 = 0;
pub const ITEM_PREDICATE_COUNT: u8 = 1;
pub const ITEM_PREDICATE_COMPONENTS: u8 = 2;
pub const ITEM_PREDICATE_PREDICATES: u8 = 3;
pub const KINETIC_CONDITION_MAX_DURATION_TICKS: u8 = 0;
pub const KINETIC_CONDITION_MIN_SPEED: u8 = 1;
pub const KINETIC_CONDITION_MIN_RELATIVE_SPEED: u8 = 2;
pub const POTION_EFFECT_INSTANCE_ID: u8 = 0;
pub const POTION_EFFECT_INSTANCE_AMPLIFIER: u8 = 1;
pub const POTION_EFFECT_INSTANCE_DURATION: u8 = 2;
pub const POTION_EFFECT_INSTANCE_AMBIENT: u8 = 3;
pub const POTION_EFFECT_INSTANCE_SHOW_PARTICLES: u8 = 4;
pub const POTION_EFFECT_INSTANCE_SHOW_ICON: u8 = 5;
pub const POTION_EFFECT_INSTANCE_HIDDEN_EFFECT: u8 = 6;
pub const PROPERTY_NAME: u8 = 0;
pub const PROPERTY_VALUE: u8 = 1;
pub const PROPERTY_SIGNATURE: u8 = 2;
pub const SIGN_TEXT_MESSAGES: u8 = 0;
pub const SIGN_TEXT_FILTERED_MESSAGES: u8 = 1;
pub const SIGN_TEXT_COLOR: u8 = 2;
pub const SIGN_TEXT_HAS_GLOWING_TEXT: u8 = 3;
pub const SWING_ANIMATION_TYPE: u8 = 0;
pub const SWING_ANIMATION_DURATION: u8 = 1;

static NODES: [Shape; 309] = [
    Shape::Record {
        fields: &[
            Field::new("attribute", NodeId(39), FieldDefault::Absent),
            Field::new("id", NodeId(41), FieldDefault::Absent),
            Field::new("amount", NodeId(42), FieldDefault::Constant(&[0, 0])),
            Field::new("operation", NodeId(43), FieldDefault::Absent),
            Field::new("slot", NodeId(44), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(46), FieldDefault::Absent),
            Field::new("state", NodeId(52), FieldDefault::Absent),
            Field::new("nbt", NodeId(54), FieldDefault::Absent),
            Field::new("components", NodeId(55), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(56), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(1),
        min: 1,
        max: 4294967295,
        single: Single::Bare,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(58), FieldDefault::Absent),
            Field::new("count", NodeId(62), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(65), FieldDefault::Absent),
            Field::new("count", NodeId(68), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(70), FieldDefault::Absent),
            Field::new("count", NodeId(73), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(75), FieldDefault::Absent),
            Field::new("count", NodeId(78), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(80), FieldDefault::Absent),
            Field::new("count", NodeId(83), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(86), FieldDefault::Absent),
            Field::new("count", NodeId(89), FieldDefault::Absent),
            Field::new("size", NodeId(63), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Entry {
            key: "type",
            registry: NameTable::ConsumeEffectType,
        },
        order: None,
        cases: &[NodeId(92), NodeId(94), NodeId(95), NodeId(98), NodeId(99)],
    },
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(46), FieldDefault::Absent),
            Field::new("state", NodeId(52), FieldDefault::Absent),
            Field::new("nbt", NodeId(54), FieldDefault::Absent),
            Field::new("components", NodeId(55), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(100), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Word(&[
        Word::new(0, "white"),
        Word::new(1, "orange"),
        Word::new(2, "magenta"),
        Word::new(3, "light_blue"),
        Word::new(4, "yellow"),
        Word::new(5, "lime"),
        Word::new(6, "pink"),
        Word::new(7, "gray"),
        Word::new(8, "light_gray"),
        Word::new(9, "cyan"),
        Word::new(10, "purple"),
        Word::new(11, "blue"),
        Word::new(12, "brown"),
        Word::new(13, "green"),
        Word::new(14, "red"),
        Word::new(15, "black"),
    ]),
    Shape::Record {
        fields: &[
            Field::new("amplifier", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(102), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(97), FieldDefault::Field(3)).written_always(),
            Field::new("hidden_effect", NodeId(103), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(104), FieldDefault::Absent),
            Field::new("amplifier", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(102), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(97), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(103), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(105),
        value: NodeId(106),
    },
    Shape::Record {
        fields: &[
            Field::new("enchantments", NodeId(108), FieldDefault::Absent),
            Field::new("levels", NodeId(59), FieldDefault::Constant(&[0, 0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(109), FieldDefault::Absent),
            Field::new("filtered", NodeId(110), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(111), FieldDefault::Absent),
            Field::new("filtered", NodeId(112), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(84), FieldDefault::Absent),
            Field::new("filtered", NodeId(113), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(21), FieldDefault::Absent),
            Field::new("colors", NodeId(115), FieldDefault::Constant(&[0])),
            Field::new("fade_colors", NodeId(115), FieldDefault::Constant(&[0])),
            Field::new("has_trail", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("has_twinkle", NodeId(97), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(116), FieldDefault::Absent),
            Field::new("has_twinkle", NodeId(117), FieldDefault::Absent),
            Field::new("has_trail", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Word(&[
        Word::new(0, "small_ball"),
        Word::new(1, "large_ball"),
        Word::new(2, "star"),
        Word::new(3, "creeper"),
        Word::new(4, "burst"),
    ]),
    Shape::Record {
        fields: &[
            Field::new("items", NodeId(119), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Constant(&[0, 0])),
            Field::new("components", NodeId(55), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(100), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("max_duration_ticks", NodeId(120), FieldDefault::Absent),
            Field::new(
                "min_speed",
                NodeId(121),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "min_relative_speed",
                NodeId(121),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(104),
        value: NodeId(122),
    },
    Shape::Word(&[
        Word::new(0, "add_value"),
        Word::new(1, "add_multiplied_base"),
        Word::new(2, "add_multiplied_total"),
    ]),
    Shape::String {
        max: 16,
        chars: Some(CharRange {
            first: 33,
            last: 126,
        }),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(104), FieldDefault::Absent),
            Field::new("amplifier", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(102), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(97), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(103), FieldDefault::Absent).not_held(),
        ],
        bare: None,
    },
    Shape::Multimap {
        item: NodeId(29),
        key: 0,
        max: 16,
    },
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(123), FieldDefault::Absent),
            Field::new("value", NodeId(47), FieldDefault::Absent),
            Field::new("signature", NodeId(110), FieldDefault::Absent),
        ],
        bare: Some(1),
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(40), NodeId(121)],
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(40), NodeId(114)],
    },
    Shape::Record {
        fields: &[
            Field::new("messages", NodeId(124), FieldDefault::Absent).written_always(),
            Field::new("filtered_messages", NodeId(125), FieldDefault::Field(0)),
            Field::new("color", NodeId(11), FieldDefault::Constant(&[15])).written_always(),
            Field::new("has_glowing_text", NodeId(97), FieldDefault::Constant(&[0]))
                .written_always(),
        ],
        bare: None,
    },
    Shape::Word(&[
        Word::new(0, "any"),
        Word::new(1, "mainhand"),
        Word::new(2, "offhand"),
        Word::new(3, "hand"),
        Word::new(4, "feet"),
        Word::new(5, "legs"),
        Word::new(6, "chest"),
        Word::new(7, "head"),
        Word::new(8, "armor"),
        Word::new(9, "body"),
        Word::new(10, "saddle"),
    ]),
    Shape::EntryOrInline {
        registry: NameTable::SoundEvent,
        inline: Some(NodeId(127)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(128), FieldDefault::Constant(&[1])),
            Field::new("duration", NodeId(120), FieldDefault::Constant(&[6])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(129)),
        saved: InlineForm::Both,
    },
    Shape::Repeat {
        item: NodeId(114),
        count: 4,
        saved: ArrayForm::IntArray,
    },
    Shape::EntrySet(NameTable::Attribute),
    Shape::Optional(NodeId(38)),
    Shape::Name,
    Shape::Optional(NodeId(40)),
    Shape::Bounds(Number::Double),
    Shape::Optional(NodeId(25)),
    Shape::Optional(NodeId(33)),
    Shape::EntrySet(NameTable::Block),
    Shape::Optional(NodeId(45)),
    Shape::String {
        max: 32767,
        chars: None,
    },
    Shape::Optional(NodeId(47)),
    Shape::Record {
        fields: &[
            Field::new("min", NodeId(48), FieldDefault::Absent),
            Field::new("max", NodeId(48), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(49), NodeId(47)],
    },
    Shape::Map {
        key: NodeId(47),
        value: NodeId(50),
    },
    Shape::Optional(NodeId(51)),
    Shape::Nbt(NbtForm::Snbt),
    Shape::Optional(NodeId(53)),
    Shape::KeyedMap {
        roots: Roots::Component,
        max: 4294967295,
    },
    Shape::KeyedMap {
        roots: Roots::Predicate,
        max: 64,
    },
    Shape::List {
        item: NodeId(0),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(57)),
    Shape::Bounds(Number::Int),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(0), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(60),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(61)),
    Shape::Optional(NodeId(59)),
    Shape::List {
        item: NodeId(20),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(64)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(20), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(66),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(67)),
    Shape::List {
        item: NodeId(22),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(69)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(22), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(71),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(72)),
    Shape::List {
        item: NodeId(24),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(74)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(24), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(76),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(77)),
    Shape::List {
        item: NodeId(47),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(79)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(47), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(81),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(82)),
    Shape::Text,
    Shape::List {
        item: NodeId(84),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(85)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(84), FieldDefault::Absent),
            Field::new("count", NodeId(59), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(87),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(88)),
    Shape::List {
        item: NodeId(13),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Float(FloatRange::Closed { min: 0.0, max: 1.0 }),
    Shape::Record {
        fields: &[
            Field::new("effects", NodeId(90), FieldDefault::Absent),
            Field::new(
                "probability",
                NodeId(91),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::MobEffect),
    Shape::Record {
        fields: &[Field::new("effects", NodeId(93), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[],
        bare: None,
    },
    Shape::Float(FloatRange::AboveMin {
        min: 0.0,
        max: 3.4028235e38,
    }),
    Shape::Bool,
    Shape::Record {
        fields: &[
            Field::new(
                "diameter",
                NodeId(96),
                FieldDefault::Constant(&[65, 128, 0, 0]),
            ),
            Field::new(
                "directional_particles",
                NodeId(97),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("sound", NodeId(34), FieldDefault::Absent)],
        bare: None,
    },
    Shape::KeyedMap {
        roots: Roots::Predicate,
        max: 4294967295,
    },
    Shape::Byte(OutOfRange::Clamp),
    Shape::Int {
        min: -2147483648,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Optional(NodeId(12)),
    Shape::Entry(NameTable::MobEffect),
    Shape::Entry(NameTable::Enchantment),
    Shape::Int {
        min: 1,
        max: 255,
        wire: Wire::Checked,
    },
    Shape::EntrySet(NameTable::Enchantment),
    Shape::Optional(NodeId(107)),
    Shape::String {
        max: 1024,
        chars: None,
    },
    Shape::Optional(NodeId(109)),
    Shape::String {
        max: 32,
        chars: None,
    },
    Shape::Optional(NodeId(111)),
    Shape::Optional(NodeId(84)),
    Shape::FixedInt(IntForm::Plain),
    Shape::List {
        item: NodeId(114),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(21)),
    Shape::Optional(NodeId(97)),
    Shape::EntrySet(NameTable::Item),
    Shape::Optional(NodeId(118)),
    Shape::Int {
        min: 0,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Float(FloatRange::Any),
    Shape::Record {
        fields: &[
            Field::new("amplifier", NodeId(59), FieldDefault::Constant(&[0, 0])),
            Field::new("duration", NodeId(59), FieldDefault::Constant(&[0, 0])),
            Field::new("ambient", NodeId(117), FieldDefault::Absent),
            Field::new("visible", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::String {
        max: 64,
        chars: None,
    },
    Shape::Repeat {
        item: NodeId(84),
        count: 4,
        saved: ArrayForm::List,
    },
    Shape::Optional(NodeId(124)),
    Shape::Optional(NodeId(121)),
    Shape::Record {
        fields: &[
            Field::new("sound_id", NodeId(40), FieldDefault::Absent),
            Field::new("range", NodeId(126), FieldDefault::Absent).read_leniently(),
        ],
        bare: None,
    },
    Shape::Word(&[
        Word::new(0, "none"),
        Word::new(1, "whack"),
        Word::new(2, "stab"),
    ]),
    Shape::Record {
        fields: &[
            Field::new("palette_id", NodeId(40), FieldDefault::Absent),
            Field::new("description", NodeId(84), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Nbt(NbtForm::Compound),
    Shape::Int {
        min: 1,
        max: 99,
        wire: Wire::Unchecked,
    },
    Shape::Int {
        min: 1,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Unit,
    Shape::Record {
        fields: &[
            Field::new("can_sprint", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new(
                "interact_vibrations",
                NodeId(97),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "speed_multiplier",
                NodeId(91),
                FieldDefault::Constant(&[62, 76, 204, 205]),
            ),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DamageType),
    Shape::List {
        item: NodeId(84),
        min: 0,
        max: 256,
        single: Single::List,
    },
    Shape::Word(&[
        Word::new(0, "common"),
        Word::new(1, "uncommon"),
        Word::new(2, "rare"),
        Word::new(3, "epic"),
    ]),
    Shape::Entry(NameTable::Attribute),
    Shape::Double,
    Shape::Record {
        fields: &[Field::new("value", NodeId(84), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Word {
            key: "type",
            words: &["default", "hidden", "override"],
        },
        order: None,
        cases: &[NodeId(95), NodeId(95), NodeId(140)],
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(138), FieldDefault::Absent),
            Field::new("id", NodeId(40), FieldDefault::Absent),
            Field::new("amount", NodeId(139), FieldDefault::Absent),
            Field::new("operation", NodeId(25), FieldDefault::Absent),
            Field::new("slot", NodeId(33), FieldDefault::Constant(&[0])),
            Field::new("display", NodeId(141), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(142),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(121),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(97),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::FixedInt(IntForm::Colour),
    Shape::List {
        item: NodeId(146),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("floats", NodeId(144), FieldDefault::Constant(&[0])),
            Field::new("flags", NodeId(145), FieldDefault::Constant(&[0])),
            Field::new("strings", NodeId(79), FieldDefault::Constant(&[0])),
            Field::new("colors", NodeId(147), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DataComponentType),
    Shape::Set { item: NodeId(149) },
    Shape::Record {
        fields: &[
            Field::new("split_lines", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("hide_tooltip", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new(
                "hidden_components",
                NodeId(150),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(133)),
    Shape::Record {
        fields: &[
            Field::new("nutrition", NodeId(120), FieldDefault::Absent),
            Field::new("saturation", NodeId(121), FieldDefault::Absent),
            Field::new("can_always_eat", NodeId(97), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Float(FloatRange::Closed {
        min: 0.0,
        max: 3.4028235e38,
    }),
    Shape::Word(&[
        Word::new(0, "none"),
        Word::new(1, "eat"),
        Word::new(2, "drink"),
        Word::new(3, "block"),
        Word::new(4, "bow"),
        Word::new(5, "trident"),
        Word::new(6, "crossbow"),
        Word::new(7, "spyglass"),
        Word::new(8, "toot_horn"),
        Word::new(9, "brush"),
        Word::new(10, "bundle"),
        Word::new(11, "spear"),
    ]),
    Shape::Optional(NodeId(34)),
    Shape::List {
        item: NodeId(9),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "consume_seconds",
                NodeId(154),
                FieldDefault::Constant(&[63, 204, 204, 205]),
            ),
            Field::new("animation", NodeId(155), FieldDefault::Constant(&[1])),
            Field::new("sound", NodeId(156), FieldDefault::Absent),
            Field::new(
                "has_consume_particles",
                NodeId(97),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "on_consume_effects",
                NodeId(157),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::Stack,
    Shape::Record {
        fields: &[
            Field::new("seconds", NodeId(96), FieldDefault::Absent),
            Field::new("cooldown_group", NodeId(41), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::DamageType),
    Shape::Record {
        fields: &[Field::new("types", NodeId(161), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(96)),
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(45), FieldDefault::Absent),
            Field::new("speed", NodeId(163), FieldDefault::Absent),
            Field::new("correct_for_drops", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(164),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("rules", NodeId(165), FieldDefault::Absent),
            Field::new(
                "default_mining_speed",
                NodeId(121),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_per_block",
                NodeId(120),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "can_destroy_blocks_in_creative",
                NodeId(97),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "item_damage_per_attack",
                NodeId(120),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "disable_blocking_for_seconds",
                NodeId(154),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Float(FloatRange::Closed {
        min: 0.0,
        max: 64.0,
    }),
    Shape::Float(FloatRange::Closed { min: 0.0, max: 2.0 }),
    Shape::Record {
        fields: &[
            Field::new(
                "min_reach",
                NodeId(168),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_reach",
                NodeId(168),
                FieldDefault::Constant(&[64, 64, 0, 0]),
            ),
            Field::new(
                "min_creative_reach",
                NodeId(168),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_creative_reach",
                NodeId(168),
                FieldDefault::Constant(&[64, 160, 0, 0]),
            ),
            Field::new(
                "hitbox_margin",
                NodeId(91),
                FieldDefault::Constant(&[62, 153, 153, 154]),
            ),
            Field::new(
                "mob_factor",
                NodeId(169),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Int {
        min: 1,
        max: 2147483647,
        wire: Wire::Checked,
    },
    Shape::Record {
        fields: &[Field::new("value", NodeId(171), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Word(&[
        Word::new(0, "mainhand"),
        Word::new(1, "feet"),
        Word::new(2, "legs"),
        Word::new(3, "chest"),
        Word::new(4, "head"),
        Word::new(5, "offhand"),
        Word::new(6, "body"),
        Word::new(7, "saddle"),
    ]),
    Shape::EntrySet(NameTable::EntityType),
    Shape::Optional(NodeId(174)),
    Shape::Record {
        fields: &[
            Field::new("slot", NodeId(173), FieldDefault::Absent),
            Field::new("equip_sound", NodeId(156), FieldDefault::Absent),
            Field::new("asset_id", NodeId(41), FieldDefault::Absent),
            Field::new("camera_overlay", NodeId(41), FieldDefault::Absent),
            Field::new("allowed_entities", NodeId(175), FieldDefault::Absent),
            Field::new("dispensable", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("swappable", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("damage_on_hurt", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new(
                "equip_on_interact",
                NodeId(97),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("can_be_sheared", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("shearing_sound", NodeId(156), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("items", NodeId(118), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new(
            "death_effects",
            NodeId(157),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::Optional(NodeId(161)),
    Shape::Record {
        fields: &[
            Field::new(
                "horizontal_blocking_angle",
                NodeId(96),
                FieldDefault::Constant(&[66, 180, 0, 0]),
            ),
            Field::new("type", NodeId(179), FieldDefault::Absent),
            Field::new("base", NodeId(121), FieldDefault::Absent),
            Field::new("factor", NodeId(121), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(180),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("threshold", NodeId(154), FieldDefault::Absent),
            Field::new("base", NodeId(121), FieldDefault::Absent),
            Field::new("factor", NodeId(121), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "block_delay_seconds",
                NodeId(154),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "disable_cooldown_scale",
                NodeId(154),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_reductions",
                NodeId(181),
                FieldDefault::Constant(&[1, 66, 180, 0, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new(
                "item_damage",
                NodeId(182),
                FieldDefault::Constant(&[63, 128, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new("bypassed_by", NodeId(179), FieldDefault::Absent),
            Field::new("block_sound", NodeId(156), FieldDefault::Absent),
            Field::new("disabled_sound", NodeId(156), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("deals_knockback", NodeId(97), FieldDefault::Constant(&[1])),
            Field::new("dismounts", NodeId(97), FieldDefault::Constant(&[0])),
            Field::new("sound", NodeId(156), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(156), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(23)),
    Shape::Record {
        fields: &[
            Field::new(
                "contact_cooldown_ticks",
                NodeId(120),
                FieldDefault::Constant(&[10]),
            ),
            Field::new("delay_ticks", NodeId(120), FieldDefault::Constant(&[0])),
            Field::new("dismount_conditions", NodeId(185), FieldDefault::Absent),
            Field::new("knockback_conditions", NodeId(185), FieldDefault::Absent),
            Field::new("damage_conditions", NodeId(185), FieldDefault::Absent),
            Field::new(
                "forward_movement",
                NodeId(121),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "damage_multiplier",
                NodeId(121),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new("sound", NodeId(156), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(156), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::BlockTransformer),
    Shape::Record {
        fields: &[Field::new("nutrition", NodeId(132), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Nbt(NbtForm::Network),
    Shape::Entry(NameTable::MapDecorationType),
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(190), FieldDefault::Absent),
            Field::new("x", NodeId(139), FieldDefault::Absent),
            Field::new("z", NodeId(139), FieldDefault::Absent),
            Field::new("rotation", NodeId(121), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(47),
        value: NodeId(191),
    },
    Shape::SavedNbt(NodeId(192)),
    Shape::Word(&[Word::new(0, "lock"), Word::new(1, "scale")]),
    Shape::List {
        item: NodeId(159),
        min: 0,
        max: 1024,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(159),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Entry(NameTable::Potion),
    Shape::Optional(NodeId(197)),
    Shape::Optional(NodeId(114)),
    Shape::List {
        item: NodeId(27),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("potion", NodeId(198), FieldDefault::Absent),
            Field::new("custom_color", NodeId(199), FieldDefault::Absent),
            Field::new("custom_effects", NodeId(200), FieldDefault::Constant(&[0])),
            Field::new("custom_name", NodeId(48), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(104), FieldDefault::Absent),
            Field::new("duration", NodeId(102), FieldDefault::Constant(&[160, 1])).read_leniently(),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(202),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(16),
        min: 0,
        max: 100,
        single: Single::List,
    },
    Shape::Record {
        fields: &[Field::new(
            "pages",
            NodeId(204),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::Int {
        min: 0,
        max: 3,
        wire: Wire::Checked,
    },
    Shape::List {
        item: NodeId(18),
        min: 0,
        max: 2147483647,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("title", NodeId(17), FieldDefault::Absent).written_always(),
            Field::new("author", NodeId(47), FieldDefault::Absent).written_always(),
            Field::new("generation", NodeId(206), FieldDefault::Constant(&[0])),
            Field::new("pages", NodeId(207), FieldDefault::Constant(&[0])),
            Field::new("resolved", NodeId(97), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(129)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(40), FieldDefault::Absent),
            Field::new("description", NodeId(84), FieldDefault::Absent),
            Field::new("decal", NodeId(97), FieldDefault::Constant(&[0])).written_always(),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimPattern,
        inline: Some(NodeId(210)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(209), FieldDefault::Absent),
            Field::new("pattern", NodeId(211), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::Block),
    Shape::Map {
        key: NodeId(213),
        value: NodeId(47),
    },
    Shape::SavedNbt(NodeId(214)),
    Shape::TypedNbt(NameTable::EntityType),
    Shape::TypedNbt(NameTable::BlockEntityType),
    Shape::Record {
        fields: &[
            Field::new("sound_event", NodeId(34), FieldDefault::Absent),
            Field::new("use_duration", NodeId(154), FieldDefault::Absent),
            Field::new("range", NodeId(96), FieldDefault::Absent),
            Field::new(
                "durability_damage",
                NodeId(120),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("description", NodeId(84), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::Instrument,
        inline: Some(NodeId(218)),
        saved: InlineForm::Both,
    },
    Shape::Int {
        min: 0,
        max: 4,
        wire: Wire::Unchecked,
    },
    Shape::Int {
        min: 0,
        max: 15,
        wire: Wire::Unchecked,
    },
    Shape::Record {
        fields: &[
            Field::new("sound_event", NodeId(34), FieldDefault::Absent),
            Field::new("description", NodeId(84), FieldDefault::Absent),
            Field::new("length_in_seconds", NodeId(96), FieldDefault::Absent),
            Field::new("comparator_output", NodeId(221), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::JukeboxSong,
        inline: Some(NodeId(222)),
        saved: InlineForm::WireOnly,
    },
    Shape::EntrySet(NameTable::BannerPattern),
    Shape::List {
        item: NodeId(40),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(225)),
    Shape::Position,
    Shape::Record {
        fields: &[
            Field::new("dimension", NodeId(40), FieldDefault::Absent),
            Field::new("pos", NodeId(227), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(228)),
    Shape::Record {
        fields: &[
            Field::new("target", NodeId(229), FieldDefault::Absent),
            Field::new("tracked", NodeId(97), FieldDefault::Constant(&[1])),
        ],
        bare: None,
    },
    Shape::Byte(OutOfRange::Error),
    Shape::List {
        item: NodeId(19),
        min: 0,
        max: 256,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("flight_duration", NodeId(231), FieldDefault::Constant(&[0])),
            Field::new("explosions", NodeId(232), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(26)),
    Shape::Optional(NodeId(37)),
    Shape::Word(&[Word::new(0, "wide"), Word::new(1, "slim")]),
    Shape::Optional(NodeId(236)),
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(234), FieldDefault::Absent),
            Field::new("id", NodeId(235), FieldDefault::Absent),
            Field::new("properties", NodeId(28), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(41), FieldDefault::Absent),
            Field::new("cape", NodeId(41), FieldDefault::Absent),
            Field::new("elytra", NodeId(41), FieldDefault::Absent),
            Field::new("model", NodeId(237), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(37), FieldDefault::Absent),
            Field::new("name", NodeId(26), FieldDefault::Absent),
            Field::new("properties", NodeId(28), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(41), FieldDefault::Absent),
            Field::new("cape", NodeId(41), FieldDefault::Absent),
            Field::new("elytra", NodeId(41), FieldDefault::Absent),
            Field::new("model", NodeId(237), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(238), NodeId(239)],
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(40), FieldDefault::Absent),
            Field::new("translation_key", NodeId(47), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::BannerPattern,
        inline: Some(NodeId(241)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("pattern", NodeId(242), FieldDefault::Absent),
            Field::new("color", NodeId(11), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(243),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(159)),
    Shape::Record {
        fields: &[
            Field::new("back", NodeId(245), FieldDefault::Absent),
            Field::new("left", NodeId(245), FieldDefault::Absent),
            Field::new("right", NodeId(245), FieldDefault::Absent),
            Field::new("front", NodeId(245), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Slots { max: 256 },
    Shape::Map {
        key: NodeId(47),
        value: NodeId(47),
    },
    Shape::Record {
        fields: &[
            Field::new("entity_data", NodeId(216), FieldDefault::Absent),
            Field::new("ticks_in_hive", NodeId(102), FieldDefault::Absent),
            Field::new("min_ticks_in_hive", NodeId(102), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(249),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(22)),
    Shape::Long,
    Shape::Record {
        fields: &[
            Field::new("loot_table", NodeId(40), FieldDefault::Absent),
            Field::new(
                "seed",
                NodeId(252),
                FieldDefault::Constant(&[0, 0, 0, 0, 0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(253)),
    Shape::Record {
        fields: &[Field::new("layers", NodeId(31), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("burn_time", NodeId(31), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(30), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("uses", NodeId(31), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(30), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Float(FloatRange::Closed {
        min: 0.0,
        max: 10.0,
    }),
    Shape::Record {
        fields: &[
            Field::new("targeting_entity_types", NodeId(174), FieldDefault::Absent),
            Field::new("visibility", NodeId(258), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::VillagerType),
    Shape::Entry(NameTable::WolfVariant),
    Shape::Entry(NameTable::WolfSoundVariant),
    Shape::Word(&[Word::new(0, "red"), Word::new(1, "snow")]),
    Shape::Word(&[
        Word::new(0, "small"),
        Word::new(1, "medium"),
        Word::new(2, "large"),
    ]),
    Shape::Word(&[
        Word::new(0, "red_blue"),
        Word::new(1, "blue"),
        Word::new(2, "green"),
        Word::new(3, "yellow_blue"),
        Word::new(4, "gray"),
    ]),
    Shape::Word(&[
        Word::new(0, "kob"),
        Word::new(1, "flopper"),
        Word::new(256, "sunstreak"),
        Word::new(257, "stripey"),
        Word::new(512, "snooper"),
        Word::new(513, "glitter"),
        Word::new(768, "dasher"),
        Word::new(769, "blockfish"),
        Word::new(1024, "brinely"),
        Word::new(1025, "betty"),
        Word::new(1280, "spotty"),
        Word::new(1281, "clayfish"),
    ]),
    Shape::Word(&[Word::new(0, "red"), Word::new(1, "brown")]),
    Shape::Word(&[
        Word::new(0, "brown"),
        Word::new(1, "white"),
        Word::new(2, "black"),
        Word::new(3, "white_splotched"),
        Word::new(4, "gold"),
        Word::new(5, "salt"),
        Word::new(99, "evil"),
    ]),
    Shape::Entry(NameTable::PigVariant),
    Shape::Entry(NameTable::PigSoundVariant),
    Shape::Entry(NameTable::CowVariant),
    Shape::Entry(NameTable::CowSoundVariant),
    Shape::Entry(NameTable::ChickenVariant),
    Shape::Entry(NameTable::ChickenSoundVariant),
    Shape::Entry(NameTable::ZombieNautilusVariant),
    Shape::Entry(NameTable::FrogVariant),
    Shape::Word(&[
        Word::new(0, "white"),
        Word::new(1, "creamy"),
        Word::new(2, "chestnut"),
        Word::new(3, "brown"),
        Word::new(4, "black"),
        Word::new(5, "gray"),
        Word::new(6, "dark_brown"),
    ]),
    Shape::EntryOrInline {
        registry: NameTable::PaintingVariant,
        inline: None,
        saved: InlineForm::Both,
    },
    Shape::Word(&[
        Word::new(0, "creamy"),
        Word::new(1, "white"),
        Word::new(2, "brown"),
        Word::new(3, "gray"),
    ]),
    Shape::Word(&[
        Word::new(0, "lucy"),
        Word::new(1, "wild"),
        Word::new(2, "gold"),
        Word::new(3, "cyan"),
        Word::new(4, "blue"),
    ]),
    Shape::Entry(NameTable::CatVariant),
    Shape::Entry(NameTable::CatSoundVariant),
    Shape::Entry(NameTable::DecoratedPotPattern),
    Shape::Record {
        fields: &[
            Field::new("durability", NodeId(59), FieldDefault::Constant(&[0, 0])),
            Field::new("damage", NodeId(59), FieldDefault::Constant(&[0, 0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(15),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::EntrySet(NameTable::Potion),
    Shape::Optional(NodeId(286)),
    Shape::Optional(NodeId(6)),
    Shape::Record {
        fields: &[
            Field::new("potions", NodeId(287), FieldDefault::Absent),
            Field::new("effects", NodeId(288), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(5)),
    Shape::Record {
        fields: &[Field::new("items", NodeId(290), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(4)),
    Shape::Record {
        fields: &[
            Field::new("explosions", NodeId(292), FieldDefault::Absent),
            Field::new(
                "flight_duration",
                NodeId(59),
                FieldDefault::Constant(&[0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(7)),
    Shape::Record {
        fields: &[Field::new("pages", NodeId(294), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(8)),
    Shape::Record {
        fields: &[
            Field::new("pages", NodeId(296), FieldDefault::Absent),
            Field::new("author", NodeId(48), FieldDefault::Absent),
            Field::new("title", NodeId(48), FieldDefault::Absent),
            Field::new("generation", NodeId(59), FieldDefault::Constant(&[0, 0])),
            Field::new("resolved", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(3)),
    Shape::Record {
        fields: &[Field::new("modifiers", NodeId(298), FieldDefault::Absent)],
        bare: None,
    },
    Shape::EntrySet(NameTable::TrimMaterial),
    Shape::Optional(NodeId(300)),
    Shape::EntrySet(NameTable::TrimPattern),
    Shape::Optional(NodeId(302)),
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(301), FieldDefault::Absent),
            Field::new("pattern", NodeId(303), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::JukeboxSong),
    Shape::Optional(NodeId(305)),
    Shape::Record {
        fields: &[Field::new("song", NodeId(306), FieldDefault::Absent)],
        bare: None,
    },
    Shape::EntrySet(NameTable::VillagerType),
];

const fn walk(node: u16) -> Root {
    Root {
        node: NodeId(node),
        wire: WireRead::Walk,
        equality: Equality::Walk,
    }
}

static COMPONENTS: [Root; DataComponentType::ALL.len()] = [
    walk(130),
    walk(131),
    walk(132),
    walk(120),
    walk(133),
    walk(134),
    walk(84),
    walk(91),
    walk(135),
    walk(84),
    walk(40),
    walk(136),
    walk(137),
    walk(14),
    walk(2),
    walk(2),
    walk(143),
    walk(148),
    walk(151),
    walk(120),
    walk(133),
    walk(97),
    walk(152),
    walk(153),
    walk(158),
    walk(159),
    walk(160),
    walk(162),
    walk(166),
    walk(167),
    walk(170),
    walk(172),
    walk(176),
    walk(177),
    walk(133),
    walk(40),
    walk(178),
    walk(183),
    walk(184),
    walk(186),
    walk(35),
    walk(35),
    walk(102),
    walk(187),
    walk(188),
    walk(189),
    walk(14),
    walk(11),
    walk(146),
    walk(102),
    walk(193),
    walk(194),
    walk(195),
    walk(196),
    walk(201),
    walk(154),
    walk(203),
    walk(205),
    walk(208),
    walk(212),
    walk(215),
    walk(216),
    walk(130),
    walk(217),
    walk(219),
    walk(36),
    walk(220),
    walk(223),
    walk(224),
    walk(226),
    walk(230),
    walk(19),
    walk(233),
    walk(240),
    walk(40),
    walk(244),
    walk(11),
    walk(246),
    walk(247),
    walk(248),
    walk(250),
    walk(159),
    walk(251),
    walk(254),
    walk(34),
    walk(255),
    walk(256),
    walk(257),
    walk(259),
    walk(260),
    walk(261),
    walk(262),
    walk(11),
    walk(263),
    walk(264),
    walk(265),
    walk(266),
    walk(11),
    walk(11),
    walk(267),
    walk(268),
    walk(269),
    walk(270),
    walk(271),
    walk(272),
    walk(273),
    walk(274),
    walk(275),
    walk(276),
    walk(277),
    walk(278),
    walk(279),
    walk(280),
    walk(281),
    walk(282),
    walk(11),
    walk(11),
    walk(11),
    walk(283),
    walk(32),
    walk(32),
    walk(133),
    walk(11),
];

static PREDICATES: [NodeId; DataComponentPredicateType::ALL.len()] = [
    NodeId(284),
    NodeId(285),
    NodeId(285),
    NodeId(289),
    NodeId(53),
    NodeId(291),
    NodeId(291),
    NodeId(20),
    NodeId(293),
    NodeId(295),
    NodeId(297),
    NodeId(299),
    NodeId(304),
    NodeId(307),
    NodeId(308),
];

pub const BLOCK_PREDICATE_ROOT: RootId = RootId::Named(0);
pub const BOOK_TITLE_ROOT: RootId = RootId::Named(1);
pub const ENTITY_COMPONENTS_ROOT: RootId = RootId::Named(2);
pub const ENTITY_PREDICATES_ROOT: RootId = RootId::Named(3);
pub const ITEM_PREDICATE_ROOT: RootId = RootId::Named(4);
pub const MOB_EFFECTS_PREDICATE_ROOT: RootId = RootId::Named(5);
pub const WRITABLE_BOOK_PAGE_ROOT: RootId = RootId::Named(6);
pub const WRITTEN_BOOK_PAGE_ROOT: RootId = RootId::Named(7);

static NAMED: [NodeId; 8] = [
    NodeId(10),
    NodeId(17),
    NodeId(55),
    NodeId(100),
    NodeId(22),
    NodeId(24),
    NodeId(16),
    NodeId(18),
];

pub static SHAPES: ShapeTable<'static> = ShapeTable::new(&NODES, &COMPONENTS, &PREDICATES, &NAMED);
