use crate::shape::{Field, FieldDefault, NodeId, Shape};
use crate::shape_table::ShapeTable;
use crate::shapes_772::{COMPONENTS, NAMED, NODES, PREDICATES};

const ATTRIBUTE_MODIFIER: usize = 132;
const EQUIPPABLE: usize = 163;

pub(crate) static NODES_770: [Shape; NODES.len()] = {
    let mut nodes = NODES;
    nodes[ATTRIBUTE_MODIFIER] = Shape::Record {
        fields: &[
            Field::new("type", NodeId(128), FieldDefault::Absent),
            Field::new("id", NodeId(35), FieldDefault::Absent),
            Field::new("amount", NodeId(129), FieldDefault::Absent),
            Field::new("operation", NodeId(24), FieldDefault::Absent),
            Field::new("slot", NodeId(29), FieldDefault::Constant(&[0])),
        ],
        bare: None,
    };
    nodes[EQUIPPABLE] = Shape::Record {
        fields: &[
            Field::new("slot", NodeId(160), FieldDefault::Absent),
            Field::new("equip_sound", NodeId(30), FieldDefault::Absent),
            Field::new("asset_id", NodeId(36), FieldDefault::Absent),
            Field::new("camera_overlay", NodeId(36), FieldDefault::Absent),
            Field::new("allowed_entities", NodeId(162), FieldDefault::Absent),
            Field::new("dispensable", NodeId(92), FieldDefault::Constant(&[1])),
            Field::new("swappable", NodeId(92), FieldDefault::Constant(&[1])),
            Field::new("damage_on_hurt", NodeId(92), FieldDefault::Constant(&[1])),
            Field::new(
                "equip_on_interact",
                NodeId(92),
                FieldDefault::Constant(&[0]),
            ),
        ],
        bare: None,
    };
    nodes
};

pub static SHAPES_770: ShapeTable<'static> =
    ShapeTable::new(&NODES_770, &COMPONENTS, &PREDICATES, &NAMED);
