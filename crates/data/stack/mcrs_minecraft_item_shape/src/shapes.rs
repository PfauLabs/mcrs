use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

use crate::name_table::NameTable;
use crate::shape::{
    ArrayForm, CharRange, Equality, Field, FieldDefault, FloatRange, InlineForm, IntForm, NbtForm,
    NodeId, Number, OutOfRange, Root, Roots, Shape, Single, Tag, Wire, WireRead, Word,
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

static NODES: [Shape; 307] = [
    Shape::Record {
        fields: &[
            Field::new("attribute", NodeId(37), FieldDefault::Absent),
            Field::new("id", NodeId(39), FieldDefault::Absent),
            Field::new("amount", NodeId(40), FieldDefault::Constant(&[0, 0])),
            Field::new("operation", NodeId(41), FieldDefault::Absent),
            Field::new("slot", NodeId(42), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(44), FieldDefault::Absent),
            Field::new("state", NodeId(50), FieldDefault::Absent),
            Field::new("nbt", NodeId(52), FieldDefault::Absent),
            Field::new("components", NodeId(53), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(54), FieldDefault::Constant(&[0])),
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
            Field::new("contains", NodeId(56), FieldDefault::Absent),
            Field::new("count", NodeId(60), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(63), FieldDefault::Absent),
            Field::new("count", NodeId(66), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(68), FieldDefault::Absent),
            Field::new("count", NodeId(71), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(73), FieldDefault::Absent),
            Field::new("count", NodeId(76), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(78), FieldDefault::Absent),
            Field::new("count", NodeId(81), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("contains", NodeId(84), FieldDefault::Absent),
            Field::new("count", NodeId(87), FieldDefault::Absent),
            Field::new("size", NodeId(61), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Entry {
            key: "type",
            registry: NameTable::ConsumeEffectType,
        },
        order: None,
        cases: &[NodeId(90), NodeId(92), NodeId(93), NodeId(96), NodeId(97)],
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
            Field::new("amplifier", NodeId(98), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(99), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(95), FieldDefault::Field(3)).written_always(),
            Field::new("hidden_effect", NodeId(100), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(101), FieldDefault::Absent),
            Field::new("amplifier", NodeId(98), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(99), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(95), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(100), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(102),
        value: NodeId(103),
    },
    Shape::Record {
        fields: &[
            Field::new("enchantments", NodeId(105), FieldDefault::Absent),
            Field::new("levels", NodeId(57), FieldDefault::Constant(&[0, 0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(106), FieldDefault::Absent),
            Field::new("filtered", NodeId(107), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(82), FieldDefault::Absent),
            Field::new("filtered", NodeId(108), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(19), FieldDefault::Absent),
            Field::new("colors", NodeId(110), FieldDefault::Constant(&[0])),
            Field::new("fade_colors", NodeId(110), FieldDefault::Constant(&[0])),
            Field::new("has_trail", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("has_twinkle", NodeId(95), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("shape", NodeId(111), FieldDefault::Absent),
            Field::new("has_twinkle", NodeId(112), FieldDefault::Absent),
            Field::new("has_trail", NodeId(112), FieldDefault::Absent),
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
            Field::new("items", NodeId(114), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Constant(&[0, 0])),
            Field::new("components", NodeId(53), FieldDefault::Constant(&[0])),
            Field::new("predicates", NodeId(115), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("max_duration_ticks", NodeId(116), FieldDefault::Absent),
            Field::new(
                "min_speed",
                NodeId(117),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "min_relative_speed",
                NodeId(117),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(101),
        value: NodeId(118),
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
            Field::new("id", NodeId(101), FieldDefault::Absent),
            Field::new("amplifier", NodeId(98), FieldDefault::Constant(&[0])),
            Field::new("duration", NodeId(99), FieldDefault::Constant(&[0])),
            Field::new("ambient", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("show_particles", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("show_icon", NodeId(95), FieldDefault::Field(4)).written_always(),
            Field::new("hidden_effect", NodeId(100), FieldDefault::Absent).not_held(),
        ],
        bare: None,
    },
    Shape::Multimap {
        item: NodeId(27),
        key: 0,
        max: 16,
    },
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(119), FieldDefault::Absent),
            Field::new("value", NodeId(45), FieldDefault::Absent),
            Field::new("signature", NodeId(107), FieldDefault::Absent),
        ],
        bare: Some(1),
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(38), NodeId(117)],
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(38), NodeId(109)],
    },
    Shape::Record {
        fields: &[
            Field::new("messages", NodeId(120), FieldDefault::Absent).written_always(),
            Field::new("filtered_messages", NodeId(121), FieldDefault::Field(0)),
            Field::new("color", NodeId(10), FieldDefault::Constant(&[15])).written_always(),
            Field::new("has_glowing_text", NodeId(95), FieldDefault::Constant(&[0]))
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
        inline: Some(NodeId(123)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(124), FieldDefault::Constant(&[1])),
            Field::new("duration", NodeId(116), FieldDefault::Constant(&[6])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(125)),
        saved: InlineForm::Both,
    },
    Shape::Repeat {
        item: NodeId(109),
        count: 4,
        saved: ArrayForm::IntArray,
    },
    Shape::EntrySet(NameTable::Attribute),
    Shape::Optional(NodeId(36)),
    Shape::Name,
    Shape::Optional(NodeId(38)),
    Shape::Bounds(Number::Double),
    Shape::Optional(NodeId(23)),
    Shape::Optional(NodeId(31)),
    Shape::EntrySet(NameTable::Block),
    Shape::Optional(NodeId(43)),
    Shape::String {
        max: 32767,
        chars: None,
    },
    Shape::Optional(NodeId(45)),
    Shape::Record {
        fields: &[
            Field::new("min", NodeId(46), FieldDefault::Absent),
            Field::new("max", NodeId(46), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(47), NodeId(45)],
    },
    Shape::Map {
        key: NodeId(45),
        value: NodeId(48),
    },
    Shape::Optional(NodeId(49)),
    Shape::Nbt(NbtForm::Snbt),
    Shape::Optional(NodeId(51)),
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
    Shape::Optional(NodeId(55)),
    Shape::Bounds(Number::Int),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(0), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(58),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(59)),
    Shape::Optional(NodeId(57)),
    Shape::List {
        item: NodeId(18),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(62)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(18), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(64),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(65)),
    Shape::List {
        item: NodeId(20),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(67)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(20), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(69),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(70)),
    Shape::List {
        item: NodeId(22),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(72)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(22), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(74),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(75)),
    Shape::List {
        item: NodeId(45),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(77)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(45), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(79),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(80)),
    Shape::Text,
    Shape::List {
        item: NodeId(82),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(83)),
    Shape::Record {
        fields: &[
            Field::new("test", NodeId(82), FieldDefault::Absent),
            Field::new("count", NodeId(57), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(85),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(86)),
    Shape::List {
        item: NodeId(12),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Float(FloatRange::Closed { min: 0.0, max: 1.0 }),
    Shape::Record {
        fields: &[
            Field::new("effects", NodeId(88), FieldDefault::Absent),
            Field::new(
                "probability",
                NodeId(89),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::MobEffect),
    Shape::Record {
        fields: &[Field::new("effects", NodeId(91), FieldDefault::Absent)],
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
                NodeId(94),
                FieldDefault::Constant(&[65, 128, 0, 0]),
            ),
            Field::new(
                "directional_particles",
                NodeId(95),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("sound", NodeId(32), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Byte(OutOfRange::Clamp),
    Shape::Int {
        min: -2147483648,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Optional(NodeId(11)),
    Shape::Entry(NameTable::MobEffect),
    Shape::Entry(NameTable::Enchantment),
    Shape::Int {
        min: 1,
        max: 255,
        wire: Wire::Checked,
    },
    Shape::EntrySet(NameTable::Enchantment),
    Shape::Optional(NodeId(104)),
    Shape::String {
        max: 1024,
        chars: None,
    },
    Shape::Optional(NodeId(106)),
    Shape::Optional(NodeId(82)),
    Shape::FixedInt(IntForm::Plain),
    Shape::List {
        item: NodeId(109),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(19)),
    Shape::Optional(NodeId(95)),
    Shape::EntrySet(NameTable::Item),
    Shape::Optional(NodeId(113)),
    Shape::KeyedMap {
        roots: Roots::Predicate,
        max: 4294967295,
    },
    Shape::Int {
        min: 0,
        max: 2147483647,
        wire: Wire::Unchecked,
    },
    Shape::Float(FloatRange::Any),
    Shape::Record {
        fields: &[
            Field::new("amplifier", NodeId(57), FieldDefault::Constant(&[0, 0])),
            Field::new("duration", NodeId(57), FieldDefault::Constant(&[0, 0])),
            Field::new("ambient", NodeId(112), FieldDefault::Absent),
            Field::new("visible", NodeId(112), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::String {
        max: 64,
        chars: None,
    },
    Shape::Repeat {
        item: NodeId(82),
        count: 4,
        saved: ArrayForm::List,
    },
    Shape::Optional(NodeId(120)),
    Shape::Optional(NodeId(117)),
    Shape::Record {
        fields: &[
            Field::new("sound_id", NodeId(38), FieldDefault::Absent),
            Field::new("range", NodeId(122), FieldDefault::Absent).read_leniently(),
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
            Field::new("palette_id", NodeId(38), FieldDefault::Absent),
            Field::new("description", NodeId(82), FieldDefault::Absent),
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
            Field::new("can_sprint", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new(
                "interact_vibrations",
                NodeId(95),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "speed_multiplier",
                NodeId(89),
                FieldDefault::Constant(&[62, 76, 204, 205]),
            ),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DamageType),
    Shape::List {
        item: NodeId(82),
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
        fields: &[Field::new("value", NodeId(82), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Word {
            key: "type",
            words: &["default", "hidden", "override"],
        },
        order: None,
        cases: &[NodeId(93), NodeId(93), NodeId(136)],
    },
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(134), FieldDefault::Absent),
            Field::new("id", NodeId(38), FieldDefault::Absent),
            Field::new("amount", NodeId(135), FieldDefault::Absent),
            Field::new("operation", NodeId(23), FieldDefault::Absent),
            Field::new("slot", NodeId(31), FieldDefault::Constant(&[0])),
            Field::new("display", NodeId(137), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(138),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(117),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(95),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::FixedInt(IntForm::Colour),
    Shape::List {
        item: NodeId(142),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("floats", NodeId(140), FieldDefault::Constant(&[0])),
            Field::new("flags", NodeId(141), FieldDefault::Constant(&[0])),
            Field::new("strings", NodeId(77), FieldDefault::Constant(&[0])),
            Field::new("colors", NodeId(143), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::DataComponentType),
    Shape::Set { item: NodeId(145) },
    Shape::Record {
        fields: &[
            Field::new("hide_tooltip", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new(
                "hidden_components",
                NodeId(146),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(129)),
    Shape::Record {
        fields: &[
            Field::new("nutrition", NodeId(116), FieldDefault::Absent),
            Field::new("saturation", NodeId(117), FieldDefault::Absent),
            Field::new("can_always_eat", NodeId(95), FieldDefault::Constant(&[0])),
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
    Shape::Optional(NodeId(32)),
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
                NodeId(150),
                FieldDefault::Constant(&[63, 204, 204, 205]),
            ),
            Field::new("animation", NodeId(151), FieldDefault::Constant(&[1])),
            Field::new("sound", NodeId(152), FieldDefault::Absent),
            Field::new(
                "has_consume_particles",
                NodeId(95),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "on_consume_effects",
                NodeId(153),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    },
    Shape::Stack,
    Shape::Record {
        fields: &[
            Field::new("seconds", NodeId(94), FieldDefault::Absent),
            Field::new("cooldown_group", NodeId(39), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::DamageType),
    Shape::Record {
        fields: &[Field::new("types", NodeId(157), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(94)),
    Shape::Record {
        fields: &[
            Field::new("blocks", NodeId(43), FieldDefault::Absent),
            Field::new("speed", NodeId(159), FieldDefault::Absent),
            Field::new("correct_for_drops", NodeId(112), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(160),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("rules", NodeId(161), FieldDefault::Absent),
            Field::new(
                "default_mining_speed",
                NodeId(117),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_per_block",
                NodeId(116),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "can_destroy_blocks_in_creative",
                NodeId(95),
                FieldDefault::Constant(&[1]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "item_damage_per_attack",
                NodeId(116),
                FieldDefault::Constant(&[1]),
            ),
            Field::new(
                "disable_blocking_for_seconds",
                NodeId(150),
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
                NodeId(164),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_reach",
                NodeId(164),
                FieldDefault::Constant(&[64, 64, 0, 0]),
            ),
            Field::new(
                "min_creative_reach",
                NodeId(164),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "max_creative_reach",
                NodeId(164),
                FieldDefault::Constant(&[64, 160, 0, 0]),
            ),
            Field::new(
                "hitbox_margin",
                NodeId(89),
                FieldDefault::Constant(&[62, 153, 153, 154]),
            ),
            Field::new(
                "mob_factor",
                NodeId(165),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("value", NodeId(128), FieldDefault::Absent)],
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
    Shape::Optional(NodeId(169)),
    Shape::Record {
        fields: &[
            Field::new("slot", NodeId(168), FieldDefault::Absent),
            Field::new("equip_sound", NodeId(152), FieldDefault::Absent),
            Field::new("asset_id", NodeId(39), FieldDefault::Absent),
            Field::new("camera_overlay", NodeId(39), FieldDefault::Absent),
            Field::new("allowed_entities", NodeId(170), FieldDefault::Absent),
            Field::new("dispensable", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("swappable", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("damage_on_hurt", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new(
                "equip_on_interact",
                NodeId(95),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("can_be_sheared", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("shearing_sound", NodeId(152), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new("items", NodeId(113), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[Field::new(
            "death_effects",
            NodeId(153),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::Optional(NodeId(157)),
    Shape::Record {
        fields: &[
            Field::new(
                "horizontal_blocking_angle",
                NodeId(94),
                FieldDefault::Constant(&[66, 180, 0, 0]),
            ),
            Field::new("type", NodeId(174), FieldDefault::Absent),
            Field::new("base", NodeId(117), FieldDefault::Absent),
            Field::new("factor", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(175),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("threshold", NodeId(150), FieldDefault::Absent),
            Field::new("base", NodeId(117), FieldDefault::Absent),
            Field::new("factor", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new(
                "block_delay_seconds",
                NodeId(150),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "disable_cooldown_scale",
                NodeId(150),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new(
                "damage_reductions",
                NodeId(176),
                FieldDefault::Constant(&[1, 66, 180, 0, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new(
                "item_damage",
                NodeId(177),
                FieldDefault::Constant(&[63, 128, 0, 0, 0, 0, 0, 0, 63, 128, 0, 0]),
            ),
            Field::new("bypassed_by", NodeId(174), FieldDefault::Absent),
            Field::new("block_sound", NodeId(152), FieldDefault::Absent),
            Field::new("disabled_sound", NodeId(152), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("deals_knockback", NodeId(95), FieldDefault::Constant(&[1])),
            Field::new("dismounts", NodeId(95), FieldDefault::Constant(&[0])),
            Field::new("sound", NodeId(152), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(152), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(21)),
    Shape::Record {
        fields: &[
            Field::new(
                "contact_cooldown_ticks",
                NodeId(116),
                FieldDefault::Constant(&[10]),
            ),
            Field::new("delay_ticks", NodeId(116), FieldDefault::Constant(&[0])),
            Field::new("dismount_conditions", NodeId(180), FieldDefault::Absent),
            Field::new("knockback_conditions", NodeId(180), FieldDefault::Absent),
            Field::new("damage_conditions", NodeId(180), FieldDefault::Absent),
            Field::new(
                "forward_movement",
                NodeId(117),
                FieldDefault::Constant(&[0, 0, 0, 0]),
            ),
            Field::new(
                "damage_multiplier",
                NodeId(117),
                FieldDefault::Constant(&[63, 128, 0, 0]),
            ),
            Field::new("sound", NodeId(152), FieldDefault::Absent),
            Field::new("hit_sound", NodeId(152), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::BlockTransformer),
    Shape::Record {
        fields: &[Field::new("nutrition", NodeId(128), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Entry(NameTable::MapDecorationType),
    Shape::Record {
        fields: &[
            Field::new("type", NodeId(184), FieldDefault::Absent),
            Field::new("x", NodeId(135), FieldDefault::Absent),
            Field::new("z", NodeId(135), FieldDefault::Absent),
            Field::new("rotation", NodeId(117), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Map {
        key: NodeId(45),
        value: NodeId(185),
    },
    Shape::SavedNbt(NodeId(186)),
    Shape::Word(&[Word::new(0, "lock"), Word::new(1, "scale")]),
    Shape::List {
        item: NodeId(155),
        min: 0,
        max: 1024,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(155),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Entry(NameTable::Potion),
    Shape::Optional(NodeId(191)),
    Shape::Optional(NodeId(109)),
    Shape::List {
        item: NodeId(25),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("potion", NodeId(192), FieldDefault::Absent),
            Field::new("custom_color", NodeId(193), FieldDefault::Absent),
            Field::new("custom_effects", NodeId(194), FieldDefault::Constant(&[0])),
            Field::new("custom_name", NodeId(46), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(101), FieldDefault::Absent),
            Field::new("duration", NodeId(99), FieldDefault::Constant(&[160, 1])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(196),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::List {
        item: NodeId(15),
        min: 0,
        max: 100,
        single: Single::List,
    },
    Shape::Record {
        fields: &[Field::new(
            "pages",
            NodeId(198),
            FieldDefault::Constant(&[0]),
        )],
        bare: None,
    },
    Shape::String {
        max: 32,
        chars: None,
    },
    Shape::Optional(NodeId(200)),
    Shape::Record {
        fields: &[
            Field::new("raw", NodeId(200), FieldDefault::Absent),
            Field::new("filtered", NodeId(201), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Int {
        min: 0,
        max: 3,
        wire: Wire::Unchecked,
    },
    Shape::List {
        item: NodeId(16),
        min: 0,
        max: 2147483647,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("title", NodeId(202), FieldDefault::Absent).written_always(),
            Field::new("author", NodeId(45), FieldDefault::Absent).written_always(),
            Field::new("generation", NodeId(203), FieldDefault::Constant(&[0])),
            Field::new("pages", NodeId(204), FieldDefault::Constant(&[0])),
            Field::new("resolved", NodeId(95), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimMaterial,
        inline: Some(NodeId(125)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(38), FieldDefault::Absent),
            Field::new("description", NodeId(82), FieldDefault::Absent),
            Field::new("decal", NodeId(95), FieldDefault::Constant(&[0])).written_always(),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::TrimPattern,
        inline: Some(NodeId(207)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(206), FieldDefault::Absent),
            Field::new("pattern", NodeId(208), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Entry(NameTable::Block),
    Shape::Map {
        key: NodeId(210),
        value: NodeId(45),
    },
    Shape::SavedNbt(NodeId(211)),
    Shape::TypedNbt(NameTable::EntityType),
    Shape::Nbt(NbtForm::Network),
    Shape::TypedNbt(NameTable::BlockEntityType),
    Shape::Record {
        fields: &[
            Field::new("sound_event", NodeId(32), FieldDefault::Absent),
            Field::new("use_duration", NodeId(150), FieldDefault::Absent),
            Field::new("range", NodeId(94), FieldDefault::Absent),
            Field::new(
                "durability_damage",
                NodeId(116),
                FieldDefault::Constant(&[0]),
            ),
            Field::new("description", NodeId(82), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::Instrument,
        inline: Some(NodeId(216)),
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
            Field::new("sound_event", NodeId(32), FieldDefault::Absent),
            Field::new("description", NodeId(82), FieldDefault::Absent),
            Field::new("length_in_seconds", NodeId(94), FieldDefault::Absent),
            Field::new("comparator_output", NodeId(219), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::JukeboxSong,
        inline: Some(NodeId(220)),
        saved: InlineForm::WireOnly,
    },
    Shape::EntrySet(NameTable::BannerPattern),
    Shape::List {
        item: NodeId(38),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(223)),
    Shape::Position,
    Shape::Record {
        fields: &[
            Field::new("dimension", NodeId(38), FieldDefault::Absent),
            Field::new("pos", NodeId(225), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(226)),
    Shape::Record {
        fields: &[
            Field::new("target", NodeId(227), FieldDefault::Absent),
            Field::new("tracked", NodeId(95), FieldDefault::Constant(&[1])),
        ],
        bare: None,
    },
    Shape::Byte(OutOfRange::Error),
    Shape::List {
        item: NodeId(17),
        min: 0,
        max: 256,
        single: Single::List,
    },
    Shape::Record {
        fields: &[
            Field::new("flight_duration", NodeId(229), FieldDefault::Constant(&[0])),
            Field::new("explosions", NodeId(230), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(24)),
    Shape::Optional(NodeId(35)),
    Shape::Word(&[Word::new(0, "wide"), Word::new(1, "slim")]),
    Shape::Optional(NodeId(234)),
    Shape::Record {
        fields: &[
            Field::new("name", NodeId(232), FieldDefault::Absent),
            Field::new("id", NodeId(233), FieldDefault::Absent),
            Field::new("properties", NodeId(26), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(39), FieldDefault::Absent),
            Field::new("cape", NodeId(39), FieldDefault::Absent),
            Field::new("elytra", NodeId(39), FieldDefault::Absent),
            Field::new("model", NodeId(235), FieldDefault::Absent),
        ],
        bare: Some(0),
    },
    Shape::Record {
        fields: &[
            Field::new("id", NodeId(35), FieldDefault::Absent),
            Field::new("name", NodeId(24), FieldDefault::Absent),
            Field::new("properties", NodeId(26), FieldDefault::Constant(&[0])),
            Field::new("texture", NodeId(39), FieldDefault::Absent),
            Field::new("cape", NodeId(39), FieldDefault::Absent),
            Field::new("elytra", NodeId(39), FieldDefault::Absent),
            Field::new("model", NodeId(235), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Choice {
        tag: Tag::Bool,
        order: Some(&[1, 0]),
        cases: &[NodeId(236), NodeId(237)],
    },
    Shape::Record {
        fields: &[
            Field::new("asset_id", NodeId(38), FieldDefault::Absent),
            Field::new("translation_key", NodeId(45), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntryOrInline {
        registry: NameTable::BannerPattern,
        inline: Some(NodeId(239)),
        saved: InlineForm::Both,
    },
    Shape::Record {
        fields: &[
            Field::new("pattern", NodeId(240), FieldDefault::Absent),
            Field::new("color", NodeId(10), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(241),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::Optional(NodeId(155)),
    Shape::Record {
        fields: &[
            Field::new("back", NodeId(243), FieldDefault::Absent),
            Field::new("left", NodeId(243), FieldDefault::Absent),
            Field::new("right", NodeId(243), FieldDefault::Absent),
            Field::new("front", NodeId(243), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Slots { max: 256 },
    Shape::Map {
        key: NodeId(45),
        value: NodeId(45),
    },
    Shape::Record {
        fields: &[
            Field::new("entity_data", NodeId(213), FieldDefault::Absent),
            Field::new("ticks_in_hive", NodeId(99), FieldDefault::Absent),
            Field::new("min_ticks_in_hive", NodeId(99), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(247),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::SavedNbt(NodeId(20)),
    Shape::Long,
    Shape::Record {
        fields: &[
            Field::new("loot_table", NodeId(38), FieldDefault::Absent),
            Field::new(
                "seed",
                NodeId(250),
                FieldDefault::Constant(&[0, 0, 0, 0, 0, 0, 0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::SavedNbt(NodeId(251)),
    Shape::Record {
        fields: &[Field::new("layers", NodeId(29), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("burn_time", NodeId(29), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(28), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Record {
        fields: &[
            Field::new("uses", NodeId(29), FieldDefault::Absent),
            Field::new("speed_multiplier", NodeId(28), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Float(FloatRange::Closed {
        min: 0.0,
        max: 10.0,
    }),
    Shape::Record {
        fields: &[
            Field::new("targeting_entity_types", NodeId(169), FieldDefault::Absent),
            Field::new("visibility", NodeId(256), FieldDefault::Absent),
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
            Field::new("durability", NodeId(57), FieldDefault::Constant(&[0, 0])),
            Field::new("damage", NodeId(57), FieldDefault::Constant(&[0, 0])),
        ],
        bare: None,
    },
    Shape::List {
        item: NodeId(14),
        min: 0,
        max: 4294967295,
        single: Single::List,
    },
    Shape::EntrySet(NameTable::Potion),
    Shape::Optional(NodeId(284)),
    Shape::Optional(NodeId(6)),
    Shape::Record {
        fields: &[
            Field::new("potions", NodeId(285), FieldDefault::Absent),
            Field::new("effects", NodeId(286), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(5)),
    Shape::Record {
        fields: &[Field::new("items", NodeId(288), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(4)),
    Shape::Record {
        fields: &[
            Field::new("explosions", NodeId(290), FieldDefault::Absent),
            Field::new(
                "flight_duration",
                NodeId(57),
                FieldDefault::Constant(&[0, 0]),
            ),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(7)),
    Shape::Record {
        fields: &[Field::new("pages", NodeId(292), FieldDefault::Absent)],
        bare: None,
    },
    Shape::Optional(NodeId(8)),
    Shape::Record {
        fields: &[
            Field::new("pages", NodeId(294), FieldDefault::Absent),
            Field::new("author", NodeId(46), FieldDefault::Absent),
            Field::new("title", NodeId(46), FieldDefault::Absent),
            Field::new("generation", NodeId(57), FieldDefault::Constant(&[0, 0])),
            Field::new("resolved", NodeId(112), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::Optional(NodeId(3)),
    Shape::Record {
        fields: &[Field::new("modifiers", NodeId(296), FieldDefault::Absent)],
        bare: None,
    },
    Shape::EntrySet(NameTable::TrimMaterial),
    Shape::Optional(NodeId(298)),
    Shape::EntrySet(NameTable::TrimPattern),
    Shape::Optional(NodeId(300)),
    Shape::Record {
        fields: &[
            Field::new("material", NodeId(299), FieldDefault::Absent),
            Field::new("pattern", NodeId(301), FieldDefault::Absent),
        ],
        bare: None,
    },
    Shape::EntrySet(NameTable::JukeboxSong),
    Shape::Optional(NodeId(303)),
    Shape::Record {
        fields: &[Field::new("song", NodeId(304), FieldDefault::Absent)],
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
    walk(126),
    walk(127),
    walk(128),
    walk(116),
    walk(129),
    walk(130),
    walk(82),
    walk(89),
    walk(131),
    walk(82),
    walk(38),
    walk(132),
    walk(133),
    walk(13),
    walk(2),
    walk(2),
    walk(139),
    walk(144),
    walk(147),
    walk(116),
    walk(129),
    walk(95),
    walk(148),
    walk(149),
    walk(154),
    walk(155),
    walk(156),
    walk(158),
    walk(162),
    walk(163),
    walk(166),
    walk(167),
    walk(171),
    walk(172),
    walk(129),
    walk(38),
    walk(173),
    walk(178),
    walk(179),
    walk(181),
    walk(33),
    walk(33),
    walk(99),
    walk(182),
    walk(183),
    walk(13),
    walk(10),
    walk(142),
    walk(99),
    walk(187),
    walk(188),
    walk(189),
    walk(190),
    walk(195),
    walk(150),
    walk(197),
    walk(199),
    walk(205),
    walk(209),
    walk(212),
    walk(213),
    walk(214),
    walk(215),
    walk(217),
    walk(34),
    walk(218),
    walk(221),
    walk(222),
    walk(224),
    walk(228),
    walk(17),
    walk(231),
    walk(238),
    walk(38),
    walk(242),
    walk(10),
    walk(244),
    walk(245),
    walk(246),
    walk(248),
    walk(155),
    walk(249),
    walk(252),
    walk(32),
    walk(253),
    walk(254),
    walk(255),
    walk(257),
    walk(258),
    walk(259),
    walk(260),
    walk(10),
    walk(261),
    walk(262),
    walk(263),
    walk(264),
    walk(10),
    walk(10),
    walk(265),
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
    walk(10),
    walk(10),
    walk(10),
    walk(281),
    walk(30),
    walk(30),
    walk(129),
    walk(10),
];

static PREDICATES: [NodeId; DataComponentPredicateType::ALL.len()] = [
    NodeId(282),
    NodeId(283),
    NodeId(283),
    NodeId(287),
    NodeId(51),
    NodeId(289),
    NodeId(289),
    NodeId(18),
    NodeId(291),
    NodeId(293),
    NodeId(295),
    NodeId(297),
    NodeId(302),
    NodeId(305),
    NodeId(306),
];

pub static SHAPES: ShapeTable<'static> = ShapeTable::new(&NODES, &COMPONENTS, &PREDICATES);
