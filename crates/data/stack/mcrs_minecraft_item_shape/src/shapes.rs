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

static NODES: [Shape; 308] = [
    Shape::Record {
        fields: &[
            Field::new("attribute", NodeId(38), FieldDefault::Absent),
            Field::new("id", NodeId(40), FieldDefault::Absent),
            Field::new("amount", NodeId(41), FieldDefault::Constant(&[0, 0])),
            Field::new("operation", NodeId(42), FieldDefault::Absent),
            Field::new("slot", NodeId(43), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(45), FieldDefault::Absent),
            Field::new("state", NodeId(51), FieldDefault::Absent),
            Field::new("nbt", NodeId(53), FieldDefault::Absent),
            Field::new("components", NodeId(54), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(55), FieldDefault::Constant(&[0])),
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
            Field::new("contains", NodeId(57), FieldDefault::Absent),
            Field::new("count", NodeId(61), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(64), FieldDefault::Absent),
            Field::new("count", NodeId(67), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(69), FieldDefault::Absent),
            Field::new("count", NodeId(72), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(74), FieldDefault::Absent),
            Field::new("count", NodeId(77), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(79), FieldDefault::Absent),
            Field::new("count", NodeId(82), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(85), FieldDefault::Absent),
            Field::new("count", NodeId(88), FieldDefault::Absent),
            Field::new("size", NodeId(62), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Entry {
            key: "type",
            registry: NameTable::ConsumeEffectType,
        },
        order: None,
        cases: &[NodeId(91), NodeId(93), NodeId(94), NodeId(97), NodeId(98)],
    },
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(45), FieldDefault::Absent),
            Field::new("state", NodeId(51), FieldDefault::Absent),
            Field::new("nbt", NodeId(53), FieldDefault::Absent),
            Field::new("components", NodeId(54), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(99), FieldDefault::Constant(&[0])),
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
            Field::new("amplifier", NodeId(100), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(96), FieldDefault::Field(3)).written_always(),
            Field::new("hidden_effect", NodeId(102), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(103), FieldDefault::Absent),
            Field::new("amplifier", NodeId(100), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(96), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(102), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(104),
        value: NodeId(105),
    },
    Shape::Record {
        fields: &[
            Field::new("enchantments", NodeId(107), FieldDefault::Absent),
            Field::new("levels", NodeId(58), FieldDefault::Constant(&[0, 0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(108), FieldDefault::Absent),
            Field::new("filtered", NodeId(109), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(83), FieldDefault::Absent),
            Field::new("filtered", NodeId(110), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(20), FieldDefault::Absent),
            Field::new("colors", NodeId(112), FieldDefault::Constant(&[0])),
            Field::new("fade_colors", NodeId(112), FieldDefault::Constant(&[0])),
            Field::new("has_trail", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("has_twinkle", NodeId(96), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(113), FieldDefault::Absent),
            Field::new("has_twinkle", NodeId(114), FieldDefault::Absent),
            Field::new("has_trail", NodeId(114), FieldDefault::Absent),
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
            Field::new("items", NodeId(116), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Constant(&[0, 0])),
            Field::new("components", NodeId(54), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(99), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("max_duration_ticks", NodeId(117), FieldDefault::Absent),
            Field::new(
                "min_speed",
                NodeId(118),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "min_relative_speed",
                NodeId(118),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(103),
        value: NodeId(119),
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
            Field::new("id", NodeId(103), FieldDefault::Absent),
            Field::new("amplifier", NodeId(100), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(101), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(96), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(102), FieldDefault::Absent).not_held(),
        ],
        bare: None,
    },
    Shape::Multimap {
        item: NodeId(28),
        key: 0,
        max: 16,
    },
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(120), FieldDefault::Absent),
            Field::new("value", NodeId(46), FieldDefault::Absent),
            Field::new("signature", NodeId(109), FieldDefault::Absent),
        ],
        bare: Some(1),
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(39), NodeId(118)],
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(39), NodeId(111)],
    },
    Shape::Record {
        fields: &[
            Field::new("messages", NodeId(121), FieldDefault::Absent).written_always(),
            Field::new("filtered_messages", NodeId(122), FieldDefault::Field(0)),
            Field::new("color", NodeId(11), FieldDefault::Constant(&[15])).written_always(),
            Field::new("has_glowing_text", NodeId(96), FieldDefault::Constant(&[0]))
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
        inline: Some(NodeId(124)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(125), FieldDefault::Constant(&[1])),
            Field::new("duration", NodeId(117), FieldDefault::Constant(&[6])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(126)),
        saved: InlineForm::Both,
    },
    Shape::Repeat {
        item: NodeId(111),
        count: 4,
        saved: ArrayForm::IntArray,
    },
    Shape::EntrySet(NameTable::Attribute),
    Shape::Optional(NodeId(37)),
    Shape::Name,
    Shape::Optional(NodeId(39)),
    Shape::Bounds(Number::Double),
    Shape::Optional(NodeId(24)),
    Shape::Optional(NodeId(32)),
    Shape::EntrySet(NameTable::Block),
    Shape::Optional(NodeId(44)),
    Shape::String {
        max: 32767,
        chars: None,
    },
    Shape::Optional(NodeId(46)),
    Shape::Record {
        fields: &[
            Field::new("min", NodeId(47), FieldDefault::Absent),
            Field::new("max", NodeId(47), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(48), NodeId(46)],
    },
    Shape::Map {
        key: NodeId(46),
        value: NodeId(49),
    },
    Shape::Optional(NodeId(50)),
    Shape::Nbt(NbtForm::Snbt),
    Shape::Optional(NodeId(52)),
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
    Shape::Optional(NodeId(56)),
    Shape::Bounds(Number::Int),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(0), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(59),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(60)),
    Shape::Optional(NodeId(58)),
    Shape::List {
        item: NodeId(19),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(63)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(19), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(65),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(66)),
    Shape::List {
        item: NodeId(21),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(68)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(21), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(70),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(71)),
    Shape::List {
        item: NodeId(23),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(73)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(23), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(75),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(76)),
    Shape::List {
        item: NodeId(46),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(78)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(46), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(80),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(81)),
    Shape::Text,
    Shape::List {
        item: NodeId(83),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(84)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(83), FieldDefault::Absent),
            Field::new("count", NodeId(58), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(86),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(87)),
    Shape::List {
        item: NodeId(13),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Float(FloatRange::Closed { min: 0.0, max: 1.0 }),
    Shape::Record {
        fields: &[
            Field::new("effects", NodeId(89), FieldDefault::Absent),
            Field::new(
                "probability",
                NodeId(90),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::MobEffect),
    Shape::Record {
        fields: &[Field::new("effects", NodeId(92), FieldDefault::Absent)],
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
                NodeId(95),
                FieldDefault::Constant(&[65, 128, 0, 0]),
            ),
            Field::new(
                "directional_particles",
                NodeId(96),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("sound", NodeId(33), FieldDefault::Absent)],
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
    Shape::Optional(NodeId(106)),
    Shape::String {
        max: 1024,
        chars: None,
    },
    Shape::Optional(NodeId(108)),
    Shape::Optional(NodeId(83)),
    Shape::FixedInt(IntForm::Plain),
    Shape::List {
        item: NodeId(111),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(20)),
    Shape::Optional(NodeId(96)),
    Shape::EntrySet(NameTable::Item),
    Shape::Optional(NodeId(115)),
    Shape::Int {
        min: 0,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Float(FloatRange::Any),
    Shape::Record {
        fields: &[
            Field::new("amplifier", NodeId(58), FieldDefault::Constant(&[0, 0])),
            Field::new("duration", NodeId(58), FieldDefault::Constant(&[0, 0])),
            Field::new("ambient", NodeId(114), FieldDefault::Absent),
            Field::new("visible", NodeId(114), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::String {
        max: 64,
        chars: None,
    },
    Shape::Repeat {
        item: NodeId(83),
        count: 4,
        saved: ArrayForm::List,
    },
    Shape::Optional(NodeId(121)),
    Shape::Optional(NodeId(118)),
    Shape::Record {
        fields: &[
            Field::new("sound_id", NodeId(39), FieldDefault::Absent),
            Field::new("range", NodeId(123), FieldDefault::Absent).read_leniently(),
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
            Field::new("palette_id", NodeId(39), FieldDefault::Absent),
            Field::new("description", NodeId(83), FieldDefault::Absent),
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
            Field::new("can_sprint", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new(
                "interact_vibrations",
                NodeId(96),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "speed_multiplier",
                NodeId(90),
                FieldDefault::Constant(&[62, 76, 204, 205]),
            ),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DamageType),
    Shape::List {
        item: NodeId(83),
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
        fields: &[Field::new("value", NodeId(83), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Word {
            key: "type",
            words: &["default", "hidden", "override"],
        },
        order: None,
        cases: &[NodeId(94), NodeId(94), NodeId(137)],
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(135), FieldDefault::Absent),
            Field::new("id", NodeId(39), FieldDefault::Absent),
            Field::new("amount", NodeId(136), FieldDefault::Absent),
            Field::new("operation", NodeId(24), FieldDefault::Absent),
            Field::new("slot", NodeId(32), FieldDefault::Constant(&[0])),
            Field::new("display", NodeId(138), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(139),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(118),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(96),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::FixedInt(IntForm::Colour),
    Shape::List {
        item: NodeId(143),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("floats", NodeId(141), FieldDefault::Constant(&[0])),
            Field::new("flags", NodeId(142), FieldDefault::Constant(&[0])),
            Field::new("strings", NodeId(78), FieldDefault::Constant(&[0])),
            Field::new("colors", NodeId(144), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DataComponentType),
    Shape::Set { item: NodeId(146) },
    Shape::Record {
        fields: &[
            Field::new("hide_tooltip", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new(
                "hidden_components",
                NodeId(147),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(130)),
    Shape::Record {
        fields: &[
            Field::new("nutrition", NodeId(117), FieldDefault::Absent),
            Field::new("saturation", NodeId(118), FieldDefault::Absent),
            Field::new("can_always_eat", NodeId(96), FieldDefault::Constant(&[0])),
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
    Shape::Optional(NodeId(33)),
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
                NodeId(151),
                FieldDefault::Constant(&[63, 204, 204, 205]),
            ),
            Field::new("animation", NodeId(152), FieldDefault::Constant(&[1])),
            Field::new("sound", NodeId(153), FieldDefault::Absent),
            Field::new(
                "has_consume_particles",
                NodeId(96),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "on_consume_effects",
                NodeId(154),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::Stack,
    Shape::Record {
        fields: &[
            Field::new("seconds", NodeId(95), FieldDefault::Absent),
            Field::new("cooldown_group", NodeId(40), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::DamageType),
    Shape::Record {
        fields: &[Field::new("types", NodeId(158), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(95)),
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(44), FieldDefault::Absent),
            Field::new("speed", NodeId(160), FieldDefault::Absent),
            Field::new("correct_for_drops", NodeId(114), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(161),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("rules", NodeId(162), FieldDefault::Absent),
            Field::new(
                "default_mining_speed",
                NodeId(118),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_per_block",
                NodeId(117),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "can_destroy_blocks_in_creative",
                NodeId(96),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "item_damage_per_attack",
                NodeId(117),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "disable_blocking_for_seconds",
                NodeId(151),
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
                NodeId(165),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_reach",
                NodeId(165),
                FieldDefault::Constant(&[64, 64, 0, 0]),
            ),
            Field::new(
                "min_creative_reach",
                NodeId(165),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_creative_reach",
                NodeId(165),
                FieldDefault::Constant(&[64, 160, 0, 0]),
            ),
            Field::new(
                "hitbox_margin",
                NodeId(90),
                FieldDefault::Constant(&[62, 153, 153, 154]),
            ),
            Field::new(
                "mob_factor",
                NodeId(166),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("value", NodeId(129), FieldDefault::Absent)],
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
    Shape::Optional(NodeId(170)),
    Shape::Record {
        fields: &[
            Field::new("slot", NodeId(169), FieldDefault::Absent),
            Field::new("equip_sound", NodeId(153), FieldDefault::Absent),
            Field::new("asset_id", NodeId(40), FieldDefault::Absent),
            Field::new("camera_overlay", NodeId(40), FieldDefault::Absent),
            Field::new("allowed_entities", NodeId(171), FieldDefault::Absent),
            Field::new("dispensable", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("swappable", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("damage_on_hurt", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new(
                "equip_on_interact",
                NodeId(96),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("can_be_sheared", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("shearing_sound", NodeId(153), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("items", NodeId(115), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new(
            "death_effects",
            NodeId(154),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::Optional(NodeId(158)),
    Shape::Record {
        fields: &[
            Field::new(
                "horizontal_blocking_angle",
                NodeId(95),
                FieldDefault::Constant(&[66, 180, 0, 0]),
            ),
            Field::new("type", NodeId(175), FieldDefault::Absent),
            Field::new("base", NodeId(118), FieldDefault::Absent),
            Field::new("factor", NodeId(118), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(176),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("threshold", NodeId(151), FieldDefault::Absent),
            Field::new("base", NodeId(118), FieldDefault::Absent),
            Field::new("factor", NodeId(118), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "block_delay_seconds",
                NodeId(151),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "disable_cooldown_scale",
                NodeId(151),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_reductions",
                NodeId(177),
                FieldDefault::Constant(&[1, 66, 180, 0, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new(
                "item_damage",
                NodeId(178),
                FieldDefault::Constant(&[63, 128, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new("bypassed_by", NodeId(175), FieldDefault::Absent),
            Field::new("block_sound", NodeId(153), FieldDefault::Absent),
            Field::new("disabled_sound", NodeId(153), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("deals_knockback", NodeId(96), FieldDefault::Constant(&[1])),
            Field::new("dismounts", NodeId(96), FieldDefault::Constant(&[0])),
            Field::new("sound", NodeId(153), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(153), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(22)),
    Shape::Record {
        fields: &[
            Field::new(
                "contact_cooldown_ticks",
                NodeId(117),
                FieldDefault::Constant(&[10]),
            ),
            Field::new("delay_ticks", NodeId(117), FieldDefault::Constant(&[0])),
            Field::new("dismount_conditions", NodeId(181), FieldDefault::Absent),
            Field::new("knockback_conditions", NodeId(181), FieldDefault::Absent),
            Field::new("damage_conditions", NodeId(181), FieldDefault::Absent),
            Field::new(
                "forward_movement",
                NodeId(118),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "damage_multiplier",
                NodeId(118),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new("sound", NodeId(153), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(153), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::BlockTransformer),
    Shape::Record {
        fields: &[Field::new("nutrition", NodeId(129), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Entry(NameTable::MapDecorationType),
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(185), FieldDefault::Absent),
            Field::new("x", NodeId(136), FieldDefault::Absent),
            Field::new("z", NodeId(136), FieldDefault::Absent),
            Field::new("rotation", NodeId(118), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(46),
        value: NodeId(186),
    },
    Shape::SavedNbt(NodeId(187)),
    Shape::Word(&[Word::new(0, "lock"), Word::new(1, "scale")]),
    Shape::List {
        item: NodeId(156),
        min: 0,
        max: 1024,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(156),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Entry(NameTable::Potion),
    Shape::Optional(NodeId(192)),
    Shape::Optional(NodeId(111)),
    Shape::List {
        item: NodeId(26),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("potion", NodeId(193), FieldDefault::Absent),
            Field::new("custom_color", NodeId(194), FieldDefault::Absent),
            Field::new("custom_effects", NodeId(195), FieldDefault::Constant(&[0])),
            Field::new("custom_name", NodeId(47), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(103), FieldDefault::Absent),
            Field::new("duration", NodeId(101), FieldDefault::Constant(&[160, 1])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(197),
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
            NodeId(199),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::String {
        max: 32,
        chars: None,
    },
    Shape::Optional(NodeId(201)),
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(201), FieldDefault::Absent),
            Field::new("filtered", NodeId(202), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Int {
        min: 0,
        max: 3,
        wire: Wire::Unchecked,
    },
    Shape::List {
        item: NodeId(17),
        min: 0,
        max: 2147483647,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("title", NodeId(203), FieldDefault::Absent).written_always(),
            Field::new("author", NodeId(46), FieldDefault::Absent).written_always(),
            Field::new("generation", NodeId(204), FieldDefault::Constant(&[0])),
            Field::new("pages", NodeId(205), FieldDefault::Constant(&[0])),
            Field::new("resolved", NodeId(96), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(126)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(39), FieldDefault::Absent),
            Field::new("description", NodeId(83), FieldDefault::Absent),
            Field::new("decal", NodeId(96), FieldDefault::Constant(&[0])).written_always(),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimPattern,
        inline: Some(NodeId(208)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(207), FieldDefault::Absent),
            Field::new("pattern", NodeId(209), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::Block),
    Shape::Map {
        key: NodeId(211),
        value: NodeId(46),
    },
    Shape::SavedNbt(NodeId(212)),
    Shape::TypedNbt(NameTable::EntityType),
    Shape::Nbt(NbtForm::Network),
    Shape::TypedNbt(NameTable::BlockEntityType),
    Shape::Record {
        fields: &[
            Field::new("sound_event", NodeId(33), FieldDefault::Absent),
            Field::new("use_duration", NodeId(151), FieldDefault::Absent),
            Field::new("range", NodeId(95), FieldDefault::Absent),
            Field::new(
                "durability_damage",
                NodeId(117),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("description", NodeId(83), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::Instrument,
        inline: Some(NodeId(217)),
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
            Field::new("sound_event", NodeId(33), FieldDefault::Absent),
            Field::new("description", NodeId(83), FieldDefault::Absent),
            Field::new("length_in_seconds", NodeId(95), FieldDefault::Absent),
            Field::new("comparator_output", NodeId(220), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::JukeboxSong,
        inline: Some(NodeId(221)),
        saved: InlineForm::WireOnly,
    },
    Shape::EntrySet(NameTable::BannerPattern),
    Shape::List {
        item: NodeId(39),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(224)),
    Shape::Position,
    Shape::Record {
        fields: &[
            Field::new("dimension", NodeId(39), FieldDefault::Absent),
            Field::new("pos", NodeId(226), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(227)),
    Shape::Record {
        fields: &[
            Field::new("target", NodeId(228), FieldDefault::Absent),
            Field::new("tracked", NodeId(96), FieldDefault::Constant(&[1])),
        ],
        bare: None,
    },
    Shape::Byte(OutOfRange::Error),
    Shape::List {
        item: NodeId(18),
        min: 0,
        max: 256,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("flight_duration", NodeId(230), FieldDefault::Constant(&[0])),
            Field::new("explosions", NodeId(231), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(25)),
    Shape::Optional(NodeId(36)),
    Shape::Word(&[Word::new(0, "wide"), Word::new(1, "slim")]),
    Shape::Optional(NodeId(235)),
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(233), FieldDefault::Absent),
            Field::new("id", NodeId(234), FieldDefault::Absent),
            Field::new("properties", NodeId(27), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(40), FieldDefault::Absent),
            Field::new("cape", NodeId(40), FieldDefault::Absent),
            Field::new("elytra", NodeId(40), FieldDefault::Absent),
            Field::new("model", NodeId(236), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(36), FieldDefault::Absent),
            Field::new("name", NodeId(25), FieldDefault::Absent),
            Field::new("properties", NodeId(27), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(40), FieldDefault::Absent),
            Field::new("cape", NodeId(40), FieldDefault::Absent),
            Field::new("elytra", NodeId(40), FieldDefault::Absent),
            Field::new("model", NodeId(236), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(237), NodeId(238)],
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(39), FieldDefault::Absent),
            Field::new("translation_key", NodeId(46), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::BannerPattern,
        inline: Some(NodeId(240)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("pattern", NodeId(241), FieldDefault::Absent),
            Field::new("color", NodeId(11), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(242),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(156)),
    Shape::Record {
        fields: &[
            Field::new("back", NodeId(244), FieldDefault::Absent),
            Field::new("left", NodeId(244), FieldDefault::Absent),
            Field::new("right", NodeId(244), FieldDefault::Absent),
            Field::new("front", NodeId(244), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Slots { max: 256 },
    Shape::Map {
        key: NodeId(46),
        value: NodeId(46),
    },
    Shape::Record {
        fields: &[
            Field::new("entity_data", NodeId(214), FieldDefault::Absent),
            Field::new("ticks_in_hive", NodeId(101), FieldDefault::Absent),
            Field::new("min_ticks_in_hive", NodeId(101), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(248),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(21)),
    Shape::Long,
    Shape::Record {
        fields: &[
            Field::new("loot_table", NodeId(39), FieldDefault::Absent),
            Field::new(
                "seed",
                NodeId(251),
                FieldDefault::Constant(&[0, 0, 0, 0, 0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(252)),
    Shape::Record {
        fields: &[Field::new("layers", NodeId(30), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("burn_time", NodeId(30), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(29), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("uses", NodeId(30), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(29), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Float(FloatRange::Closed {
        min: 0.0,
        max: 10.0,
    }),
    Shape::Record {
        fields: &[
            Field::new("targeting_entity_types", NodeId(170), FieldDefault::Absent),
            Field::new("visibility", NodeId(257), FieldDefault::Absent),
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
            Field::new("durability", NodeId(58), FieldDefault::Constant(&[0, 0])),
            Field::new("damage", NodeId(58), FieldDefault::Constant(&[0, 0])),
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
    Shape::Optional(NodeId(285)),
    Shape::Optional(NodeId(6)),
    Shape::Record {
        fields: &[
            Field::new("potions", NodeId(286), FieldDefault::Absent),
            Field::new("effects", NodeId(287), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(5)),
    Shape::Record {
        fields: &[Field::new("items", NodeId(289), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(4)),
    Shape::Record {
        fields: &[
            Field::new("explosions", NodeId(291), FieldDefault::Absent),
            Field::new(
                "flight_duration",
                NodeId(58),
                FieldDefault::Constant(&[0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(7)),
    Shape::Record {
        fields: &[Field::new("pages", NodeId(293), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(8)),
    Shape::Record {
        fields: &[
            Field::new("pages", NodeId(295), FieldDefault::Absent),
            Field::new("author", NodeId(47), FieldDefault::Absent),
            Field::new("title", NodeId(47), FieldDefault::Absent),
            Field::new("generation", NodeId(58), FieldDefault::Constant(&[0, 0])),
            Field::new("resolved", NodeId(114), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(3)),
    Shape::Record {
        fields: &[Field::new("modifiers", NodeId(297), FieldDefault::Absent)],
        bare: None,
    },
    Shape::EntrySet(NameTable::TrimMaterial),
    Shape::Optional(NodeId(299)),
    Shape::EntrySet(NameTable::TrimPattern),
    Shape::Optional(NodeId(301)),
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(300), FieldDefault::Absent),
            Field::new("pattern", NodeId(302), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::JukeboxSong),
    Shape::Optional(NodeId(304)),
    Shape::Record {
        fields: &[Field::new("song", NodeId(305), FieldDefault::Absent)],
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
    walk(127),
    walk(128),
    walk(129),
    walk(117),
    walk(130),
    walk(131),
    walk(83),
    walk(90),
    walk(132),
    walk(83),
    walk(39),
    walk(133),
    walk(134),
    walk(14),
    walk(2),
    walk(2),
    walk(140),
    walk(145),
    walk(148),
    walk(117),
    walk(130),
    walk(96),
    walk(149),
    walk(150),
    walk(155),
    walk(156),
    walk(157),
    walk(159),
    walk(163),
    walk(164),
    walk(167),
    walk(168),
    walk(172),
    walk(173),
    walk(130),
    walk(39),
    walk(174),
    walk(179),
    walk(180),
    walk(182),
    walk(34),
    walk(34),
    walk(101),
    walk(183),
    walk(184),
    walk(14),
    walk(11),
    walk(143),
    walk(101),
    walk(188),
    walk(189),
    walk(190),
    walk(191),
    walk(196),
    walk(151),
    walk(198),
    walk(200),
    walk(206),
    walk(210),
    walk(213),
    walk(214),
    walk(215),
    walk(216),
    walk(218),
    walk(35),
    walk(219),
    walk(222),
    walk(223),
    walk(225),
    walk(229),
    walk(18),
    walk(232),
    walk(239),
    walk(39),
    walk(243),
    walk(11),
    walk(245),
    walk(246),
    walk(247),
    walk(249),
    walk(156),
    walk(250),
    walk(253),
    walk(33),
    walk(254),
    walk(255),
    walk(256),
    walk(258),
    walk(259),
    walk(260),
    walk(261),
    walk(11),
    walk(262),
    walk(263),
    walk(264),
    walk(265),
    walk(11),
    walk(11),
    walk(266),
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
    walk(11),
    walk(11),
    walk(11),
    walk(282),
    walk(31),
    walk(31),
    walk(130),
    walk(11),
];

static PREDICATES: [NodeId; DataComponentPredicateType::ALL.len()] = [
    NodeId(283),
    NodeId(284),
    NodeId(284),
    NodeId(288),
    NodeId(52),
    NodeId(290),
    NodeId(290),
    NodeId(19),
    NodeId(292),
    NodeId(294),
    NodeId(296),
    NodeId(298),
    NodeId(303),
    NodeId(306),
    NodeId(307),
];

pub const BLOCK_PREDICATE_ROOT: RootId = RootId::Named(0);
pub const ENTITY_COMPONENTS_ROOT: RootId = RootId::Named(1);
pub const ENTITY_PREDICATES_ROOT: RootId = RootId::Named(2);
pub const ITEM_PREDICATE_ROOT: RootId = RootId::Named(3);
pub const MOB_EFFECTS_PREDICATE_ROOT: RootId = RootId::Named(4);

static NAMED: [NodeId; 5] = [NodeId(10), NodeId(54), NodeId(99), NodeId(21), NodeId(23)];

pub static SHAPES: ShapeTable<'static> = ShapeTable::new(&NODES, &COMPONENTS, &PREDICATES, &NAMED);
