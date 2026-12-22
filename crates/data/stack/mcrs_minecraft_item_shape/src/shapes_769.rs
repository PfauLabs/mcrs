use crate::shape::{Field, FieldDefault, NodeId, Root, Shape, Single, Word};
use crate::shape_table::ShapeTable;
use crate::shapes_770::NODES_770;
use crate::shapes_772::{COMPONENTS, NAMED, walk};

const BLOCK_PREDICATE: usize = 1;
const SLOT_GROUP: usize = 29;
const TRIM_MATERIAL: usize = 121;
const TOOL: usize = 156;
const EQUIPMENT_SLOT: usize = 160;
const EQUIPPABLE: usize = 163;
const TRIM_PATTERN: usize = 191;
const TRIM: usize = 193;

const BOOL: NodeId = NodeId(92);
const UNIT: u16 = 125;
const ITEM: NodeId = NodeId(274);
const FIRST_NEW: u16 = NODES_770.len() as u16;

const SHOW: Field = Field::new("show_in_tooltip", BOOL, FieldDefault::Constant(&[1]));

const fn shown(name: &'static str, value: NodeId) -> [Field; 2] {
    [Field::new(name, value, FieldDefault::Absent), SHOW]
}

const fn record(fields: &'static [Field]) -> Shape {
    Shape::Record { fields, bare: None }
}

const fn fields_of(node: usize, kept: usize) -> &'static [Field] {
    match &NODES_770[node] {
        Shape::Record { fields, .. } => fields.split_at(kept).0,
        _ => &[],
    }
}

const fn words_of(node: usize, kept: usize) -> &'static [Word] {
    match &NODES_770[node] {
        Shape::Word(words) => words.split_at(kept).0,
        _ => &[],
    }
}

const TRIM_MATERIAL_FIELDS: &[Field] = &[
    Field::new("asset_name", NodeId(42), FieldDefault::Absent),
    Field::new("ingredient", ITEM, FieldDefault::Absent),
    Field::new("override_armor_assets", NodeId(271), FieldDefault::Absent),
    Field::new("description", NodeId(79), FieldDefault::Absent),
];

const TRIM_PATTERN_FIELDS: &[Field] = &[
    Field::new("asset_id", NodeId(35), FieldDefault::Absent),
    Field::new("template_item", ITEM, FieldDefault::Absent),
    Field::new("description", NodeId(79), FieldDefault::Absent),
    Field::new("decal", BOOL, FieldDefault::Constant(&[0])).written_always(),
];

const TRIM_FIELDS: &[Field] = &[
    Field::new("material", NodeId(190), FieldDefault::Absent),
    Field::new("pattern", NodeId(192), FieldDefault::Absent),
    SHOW,
];

const NEW: [Shape; 7] = [
    record(&[SHOW]),
    record(&shown("levels", NodeId(14))),
    record(&shown("predicates", NodeId(FIRST_NEW + 3))),
    Shape::List {
        item: NodeId(1),
        min: 1,
        max: u32::MAX,
        single: Single::List,
    },
    record(&shown("modifiers", NodeId(133))),
    record(&shown("rgb", NodeId(136))),
    record(&shown("song", NodeId(276))),
];

static NODES_769: [Shape; NODES_770.len() + NEW.len()] = {
    let mut nodes = [Shape::Unit; NODES_770.len() + NEW.len()];
    let mut at = 0;
    while at < NODES_770.len() {
        nodes[at] = NODES_770[at];
        at += 1;
    }
    let mut new = 0;
    while new < NEW.len() {
        nodes[at + new] = NEW[new];
        new += 1;
    }
    nodes[BLOCK_PREDICATE] = record(fields_of(BLOCK_PREDICATE, 3));
    nodes[SLOT_GROUP] = Shape::Word(words_of(SLOT_GROUP, 10));
    nodes[EQUIPMENT_SLOT] = Shape::Word(words_of(EQUIPMENT_SLOT, 7));
    nodes[TOOL] = record(fields_of(TOOL, 3));
    nodes[EQUIPPABLE] = record(fields_of(EQUIPPABLE, 8));
    nodes[TRIM_MATERIAL] = record(TRIM_MATERIAL_FIELDS);
    nodes[TRIM_PATTERN] = record(TRIM_PATTERN_FIELDS);
    nodes[TRIM] = record(TRIM_FIELDS);
    nodes
};

const UNBREAKABLE: usize = 4;
const ENCHANTMENTS: usize = 10;
const CAN_PLACE_ON: usize = 11;
const CAN_BREAK: usize = 12;
const ATTRIBUTE_MODIFIERS: usize = 13;
const STORED_ENCHANTMENTS: usize = 33;
const DYED_COLOR: usize = 34;
const INSTRUMENT: usize = 50;
const JUKEBOX_PLAYABLE: usize = 52;

static COMPONENTS_769: [Root; 67] = {
    let mut roots = [walk(UNIT); 67];
    let runs: [(usize, usize, usize); 7] = [
        (0, 0, 15),
        (17, 16, 10),
        (27, 27, 6),
        (33, 34, 9),
        (42, 44, 9),
        (51, 54, 2),
        (53, 57, 14),
    ];
    let mut run = 0;
    while run < runs.len() {
        let (older, newer, len) = runs[run];
        let mut at = 0;
        while at < len {
            roots[older + at] = COMPONENTS[newer + at];
            at += 1;
        }
        run += 1;
    }
    roots[UNBREAKABLE] = walk(FIRST_NEW);
    roots[ENCHANTMENTS] = walk(FIRST_NEW + 1);
    roots[STORED_ENCHANTMENTS] = walk(FIRST_NEW + 1);
    roots[CAN_PLACE_ON] = walk(FIRST_NEW + 2);
    roots[CAN_BREAK] = walk(FIRST_NEW + 2);
    roots[ATTRIBUTE_MODIFIERS] = walk(FIRST_NEW + 4);
    roots[DYED_COLOR] = walk(FIRST_NEW + 5);
    roots[JUKEBOX_PLAYABLE] = walk(FIRST_NEW + 6);
    roots[INSTRUMENT] = walk(200);
    roots
};

pub static SHAPES_769: ShapeTable<'static> =
    ShapeTable::new(&NODES_769, &COMPONENTS_769, &[], &NAMED);
