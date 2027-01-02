use mcrs_minecraft_registry_fixtures::sorted;
use std::sync::Arc;

use glam::IVec3;
use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_core::Rotation;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_structure_piece::piece::{Junction, SavedPiece, SmallDoor};
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, Projection, TemplateManifest};
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenElement, FrozenStructure, FrozenStructures, FrozenStructuresBuilder,
    StructureId, StructureKind, TemplateId,
};
use mcrs_minecraft_worldgen_structure::orient::Orientation;
use mcrs_minecraft_worldgen_structure::piece::{
    BuriedTreasurePiece, FortressKind, FortressPiece, IglooPiece, IglooTemplate, JigsawPiece,
    JungleTemplePiece, MineshaftKind, MineshaftPiece, MonumentChild, MonumentRoom,
    MonumentRoomKind, OceanMonumentPiece, Piece, StrongholdKind, StrongholdPiece,
};
use mcrs_minecraft_worldgen_structure::piece_nbt::PieceContext;
use mcrs_minecraft_worldgen_structure::spawn_condition::VariantTables;
use mcrs_minecraft_worldgen_structure::{MineshaftType, Structure, TerrainAdaptation};
use mcrs_voxel::{BlockPos, BoundingBox};

fn frozen(liquid_settings: LiquidSettings) -> FrozenStructures {
    let mut frozen = FrozenStructuresBuilder::default();
    let house = ResourceLocationBuf::read("minecraft:village/plains/houses/house_1").unwrap();
    let empty = ResourceLocationBuf::read("minecraft:empty").unwrap();
    for name in [house, rl!("minecraft:end_city/second_floor_1").to_buf()] {
        frozen
            .add_template(name, FrozenTemplate::empty(), TemplateManifest::empty())
            .unwrap();
    }
    let single = |legacy: bool| FrozenElement::Single {
        template: TemplateId(0),
        legacy,
        processors: Holder::Reference(empty.clone()),
        projection: Projection::Rigid,
        liquid_settings: None,
    };
    frozen.add_element(single(false)).unwrap();
    frozen.add_element(single(true)).unwrap();
    frozen
        .add_element(FrozenElement::List {
            elements: vec![ElementId(1)],
            projection: Projection::Rigid,
        })
        .unwrap();
    frozen
        .add_element(FrozenElement::Single {
            template: TemplateId(0),
            legacy: false,
            processors: Holder::Reference(empty),
            projection: Projection::TerrainMatching,
            liquid_settings: Some(LiquidSettings::IgnoreWaterlogging),
        })
        .unwrap();
    let start_pool = frozen
        .declare_pool(&ResourceLocationBuf::read("minecraft:p").unwrap())
        .unwrap();
    let json = format!(
        r##"{{"type":"minecraft:jigsaw","biomes":"#minecraft:is_overworld","spawn_overrides":{{}},"step":"surface_structures","start_pool":"minecraft:p","size":1,"start_height":{{"absolute":0}},"use_expansion_hack":true,"max_distance_from_center":80,"liquid_settings":"{}"}}"##,
        serde_json::to_value(liquid_settings)
            .unwrap()
            .as_str()
            .unwrap()
    );
    let Structure::Jigsaw { jigsaw, .. } = serde_json::from_str(&json).unwrap() else {
        panic!("the structure is a jigsaw")
    };
    frozen
        .add_structure(FrozenStructure {
            id: ResourceLocationBuf::read("minecraft:village_plains").unwrap(),
            step: DecorationStep::SurfaceStructures,
            step_index: 0,
            adaptation: TerrainAdaptation::BeardThin,
            biomes: Arc::default(),
            kind: StructureKind::Jigsaw {
                start_pool,
                config: jigsaw,
            },
        })
        .unwrap();
    frozen
        .add_structure(FrozenStructure {
            id: ResourceLocationBuf::read("minecraft:mineshaft_mesa").unwrap(),
            step: DecorationStep::UndergroundStructures,
            step_index: 0,
            adaptation: TerrainAdaptation::None,
            biomes: Arc::default(),
            kind: StructureKind::Mineshaft {
                mineshaft_type: MineshaftType::Mesa,
                blocking: Arc::default(),
            },
        })
        .unwrap();
    frozen.build(VariantTables::default())
}

fn piece(element: u32, projection: Projection) -> Piece {
    Piece::Jigsaw(JigsawPiece {
        element: ElementId(element),
        position: IVec3::new(-17, 64, 1030),
        rotation: Rotation::Clockwise90,
        bounds: PieceBox {
            min: BlockPos::new(-25, 63, 1030),
            max: BlockPos::new(-17, 90, 1041),
        },
        projection,
        ground_level_delta: 1,
        junctions: vec![Junction {
            source_x: -16,
            source_ground_y: 65,
            source_z: 1033,
            delta_y: -2,
            dest_projection: Projection::TerrainMatching,
        }],
    })
}

fn written(context: &PieceContext<'_>, piece: &Piece) -> Tag {
    let saved = context.saved(piece).unwrap();
    sorted(Tag::Compound(to_nbt_compound(&saved).unwrap()))
}

fn compound<'a>(fields: impl IntoIterator<Item = (&'a str, Tag)>) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in fields {
        compound.insert(key, value);
    }
    sorted(Tag::Compound(compound))
}

fn text(value: &str) -> Tag {
    Tag::from(value.to_owned())
}

fn house(element_type: &str, projection: &str, liquid_settings: Option<&str>) -> Tag {
    let mut element = vec![
        ("element_type", text(element_type)),
        ("location", text("minecraft:village/plains/houses/house_1")),
        ("processors", text("minecraft:empty")),
        ("projection", text(projection)),
    ];
    element.extend(liquid_settings.map(|settings| ("override_liquid_settings", text(settings))));
    compound(element)
}

fn saved_jigsaw(pool_element: Tag, liquid_settings: Option<&str>) -> Tag {
    let junction = compound([
        ("source_x", Tag::Int(-16)),
        ("source_ground_y", Tag::Int(65)),
        ("source_z", Tag::Int(1033)),
        ("delta_y", Tag::Int(-2)),
        ("dest_proj", text("terrain_matching")),
    ]);
    let mut fields = vec![
        ("id", text("minecraft:jigsaw")),
        ("BB", Tag::from(vec![-25, 63, 1030, -17, 90, 1041])),
        ("O", Tag::Int(-1)),
        ("GD", Tag::Int(0)),
        ("PosX", Tag::Int(-17)),
        ("PosY", Tag::Int(64)),
        ("PosZ", Tag::Int(1030)),
        ("ground_level_delta", Tag::Int(1)),
        ("pool_element", pool_element),
        ("rotation", text("CLOCKWISE_90")),
        ("junctions", Tag::from(vec![junction])),
    ];
    fields.extend(liquid_settings.map(|settings| ("liquid_settings", text(settings))));
    compound(fields)
}

#[test]
fn a_jigsaw_piece_is_written_as_the_reference_writes_it() {
    let single = || house("minecraft:single_pool_element", "rigid", None);
    let legacy = || house("minecraft:legacy_single_pool_element", "rigid", None);
    let list = compound([
        ("element_type", text("minecraft:list_pool_element")),
        ("elements", Tag::from(vec![legacy()])),
        ("projection", text("rigid")),
    ]);
    let terrain_matching = house(
        "minecraft:single_pool_element",
        "terrain_matching",
        Some("ignore_waterlogging"),
    );
    for (settings, element, projection, pool_element, liquid_settings) in [
        (
            LiquidSettings::ApplyWaterlogging,
            0,
            Projection::Rigid,
            single(),
            None,
        ),
        (
            LiquidSettings::IgnoreWaterlogging,
            0,
            Projection::Rigid,
            single(),
            Some("ignore_waterlogging"),
        ),
        (
            LiquidSettings::ApplyWaterlogging,
            1,
            Projection::Rigid,
            legacy(),
            None,
        ),
        (
            LiquidSettings::ApplyWaterlogging,
            2,
            Projection::Rigid,
            list,
            None,
        ),
        (
            LiquidSettings::ApplyWaterlogging,
            3,
            Projection::TerrainMatching,
            terrain_matching,
            None,
        ),
    ] {
        let frozen = frozen(settings);
        let context = PieceContext {
            frozen: &frozen,
            structure: StructureId(0),
        };
        assert_eq!(
            written(&context, &piece(element, projection)),
            saved_jigsaw(pool_element, liquid_settings),
            "element {element}"
        );
    }
}

#[derive(Clone, Copy)]
enum Field {
    Int(i32),
    Byte(i8),
    Str(&'static str),
    Ints(&'static [i32]),
}

impl From<Field> for Tag {
    fn from(field: Field) -> Self {
        match field {
            Field::Int(value) => Tag::Int(value),
            Field::Byte(value) => Tag::Byte(value),
            Field::Str(value) => text(value),
            Field::Ints(value) => Tag::from(value.to_vec()),
        }
    }
}

type Fields = &'static [(&'static str, Field)];

struct Case {
    structure: StructureId,
    piece: Piece,
    fields: Vec<(&'static str, Field)>,
    entrances: Option<Tag>,
}

fn case(piece: Piece, fields: &[(&'static str, Field)]) -> Case {
    Case {
        structure: StructureId(0),
        piece,
        fields: fields.to_vec(),
        entrances: None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "lists one fixture per piece kind with the fields the game writes for it"
)]
fn cases() -> Vec<Case> {
    use Field::*;
    let mut cases = vec![
        case(
            Piece::JungleTemple(JungleTemplePiece {
                bounds: PieceBox {
                    min: BlockPos::new(-32, 64, 48),
                    max: BlockPos::new(-18, 73, 59),
                },
                orientation: Orientation::East,
                height_position: 70,
            }),
            &[
                ("id", Str("minecraft:tejp")),
                ("BB", Ints(&[-32, 64, 48, -18, 73, 59])),
                ("O", Int(3)),
                ("GD", Int(0)),
                ("Width", Int(12)),
                ("Height", Int(10)),
                ("Depth", Int(15)),
                ("HPos", Int(70)),
                ("placedMainChest", Byte(0)),
                ("placedHiddenChest", Byte(0)),
                ("placedTrap1", Byte(0)),
                ("placedTrap2", Byte(0)),
            ],
        ),
        case(
            Piece::BuriedTreasure(BuriedTreasurePiece {
                bounds: PieceBox::new(BoundingBox::from_corners(
                    BlockPos::new(-23, 90, 41),
                    BlockPos::new(-23, 90, 41),
                )),
            }),
            &[
                ("id", Str("minecraft:btp")),
                ("BB", Ints(&[-23, 90, 41, -23, 90, 41])),
                ("O", Int(-1)),
                ("GD", Int(0)),
            ],
        ),
        case(
            Piece::Igloo(IglooPiece {
                template: IglooTemplate::Middle,
                position: IVec3::new(-30, 84, 52),
                rotation: Rotation::Counterclockwise90,
                bounds: PieceBox {
                    min: BlockPos::new(-30, 84, 52),
                    max: BlockPos::new(-28, 86, 54),
                },
                height: 57,
            }),
            &[
                ("id", Str("minecraft:iglu")),
                ("BB", Ints(&[-30, 84, 52, -28, 86, 54])),
                ("O", Int(2)),
                ("GD", Int(0)),
                ("TPX", Int(-30)),
                ("TPY", Int(57)),
                ("TPZ", Int(52)),
                ("Template", Str("minecraft:igloo/middle")),
                ("Rot", Str("COUNTERCLOCKWISE_90")),
            ],
        ),
    ];

    let fortress_bounds = PieceBox {
        min: BlockPos::new(-94, 53, 146),
        max: BlockPos::new(-90, 62, 153),
    };
    let fortress: [(FortressKind, &str, Fields); 6] = [
        (FortressKind::BridgeCrossing, "minecraft:nebcr", &[]),
        (
            FortressKind::BridgeEndFiller { seed: -1_234_567 },
            "minecraft:nebef",
            &[("Seed", Int(-1_234_567))],
        ),
        (
            FortressKind::SmallCorridorLeftTurn { chest: true },
            "minecraft:nesclt",
            &[("Chest", Byte(1))],
        ),
        (
            FortressKind::SmallCorridorRightTurn { chest: false },
            "minecraft:nescrt",
            &[("Chest", Byte(0))],
        ),
        (
            FortressKind::MonsterThrone,
            "minecraft:nemt",
            &[("Mob", Byte(0))],
        ),
        (FortressKind::StairsRoom, "minecraft:nesr", &[]),
    ];
    for (kind, id, extra) in fortress {
        let mut fields = vec![
            ("id", Str(id)),
            ("O", Int(1)),
            ("GD", Int(7)),
            ("BB", Ints(&[-94, 53, 146, -90, 62, 153])),
        ];
        fields.extend_from_slice(extra);
        cases.push(case(
            Piece::Fortress(FortressPiece {
                kind,
                bounds: fortress_bounds,
                orientation: Orientation::West,
                gen_depth: 7,
            }),
            &fields,
        ));
    }

    let stronghold: [(StrongholdKind, SmallDoor, &str, &str, Fields); 13] = [
        (
            StrongholdKind::Start,
            SmallDoor::Opening,
            "minecraft:shstart",
            "OPENING",
            &[("Source", Byte(1))],
        ),
        (
            StrongholdKind::StairsDown,
            SmallDoor::WoodDoor,
            "minecraft:shsd",
            "WOOD_DOOR",
            &[("Source", Byte(0))],
        ),
        (
            StrongholdKind::Straight {
                left: true,
                right: false,
            },
            SmallDoor::IronDoor,
            "minecraft:shs",
            "IRON_DOOR",
            &[("Left", Byte(1)), ("Right", Byte(0))],
        ),
        (
            StrongholdKind::PrisonHall,
            SmallDoor::IronDoor,
            "minecraft:shph",
            "IRON_DOOR",
            &[],
        ),
        (
            StrongholdKind::LeftTurn,
            SmallDoor::IronDoor,
            "minecraft:shlt",
            "IRON_DOOR",
            &[],
        ),
        (
            StrongholdKind::RightTurn,
            SmallDoor::IronDoor,
            "minecraft:shrt",
            "IRON_DOOR",
            &[],
        ),
        (
            StrongholdKind::RoomCrossing { variant: 4 },
            SmallDoor::Opening,
            "minecraft:shrc",
            "OPENING",
            &[("Type", Int(4))],
        ),
        (
            StrongholdKind::StraightStairsDown,
            SmallDoor::IronDoor,
            "minecraft:shssd",
            "IRON_DOOR",
            &[],
        ),
        (
            StrongholdKind::FiveCrossing {
                left_low: true,
                left_high: false,
                right_low: false,
                right_high: true,
            },
            SmallDoor::Grates,
            "minecraft:sh5c",
            "GRATES",
            &[
                ("leftLow", Byte(1)),
                ("leftHigh", Byte(0)),
                ("rightLow", Byte(0)),
                ("rightHigh", Byte(1)),
            ],
        ),
        (
            StrongholdKind::ChestCorridor,
            SmallDoor::Opening,
            "minecraft:shcc",
            "OPENING",
            &[("Chest", Byte(0))],
        ),
        (
            StrongholdKind::Library { tall: true },
            SmallDoor::IronDoor,
            "minecraft:shli",
            "IRON_DOOR",
            &[("Tall", Byte(1))],
        ),
        (
            StrongholdKind::PortalRoom,
            SmallDoor::Opening,
            "minecraft:shpr",
            "OPENING",
            &[("Mob", Byte(0))],
        ),
        (
            StrongholdKind::FillerCorridor { steps: 3 },
            SmallDoor::Opening,
            "minecraft:shfc",
            "OPENING",
            &[("Steps", Int(3))],
        ),
    ];
    for (kind, entry_door, id, door, extra) in stronghold {
        let mut fields = vec![
            ("id", Str(id)),
            ("O", Int(0)),
            ("GD", Int(3)),
            ("BB", Ints(&[1234, 24, -80, 1238, 28, -74])),
            ("EntryDoor", Str(door)),
        ];
        fields.extend_from_slice(extra);
        cases.push(case(
            Piece::Stronghold(StrongholdPiece {
                kind,
                entry_door,
                bounds: PieceBox {
                    min: BlockPos::new(1234, 24, -80),
                    max: BlockPos::new(1238, 28, -74),
                },
                orientation: Orientation::South,
                gen_depth: 3,
            }),
            &fields,
        ));
    }

    type MineshaftRow = (
        MineshaftKind,
        Option<Orientation>,
        i32,
        &'static str,
        i32,
        Fields,
    );
    let mineshaft: [MineshaftRow; 4] = [
        (
            MineshaftKind::Room {
                entrances: vec![mineshaft_entrance()],
            },
            None,
            0,
            "minecraft:msroom",
            -1,
            &[],
        ),
        (
            MineshaftKind::Corridor {
                has_rails: true,
                spider_corridor: false,
                num_sections: 3,
                spawner_host: None,
            },
            Some(Orientation::West),
            4,
            "minecraft:mscorridor",
            1,
            &[
                ("hr", Byte(1)),
                ("sc", Byte(0)),
                ("hps", Byte(0)),
                ("Num", Int(3)),
            ],
        ),
        (
            MineshaftKind::Crossing { two_floored: true },
            Some(Orientation::East),
            2,
            "minecraft:mscrossing",
            -1,
            &[("D", Byte(3)), ("tf", Byte(1))],
        ),
        (
            MineshaftKind::Stairs,
            Some(Orientation::South),
            7,
            "minecraft:msstairs",
            0,
            &[],
        ),
    ];
    for (kind, direction, gen_depth, id, orientation, extra) in mineshaft {
        let mut fields = vec![
            ("id", Str(id)),
            ("BB", Ints(&[18, 25, -40, 29, 33, -30])),
            ("O", Int(orientation)),
            ("GD", Int(gen_depth)),
            ("MST", Int(1)),
        ];
        fields.extend_from_slice(extra);
        let entrances = matches!(kind, MineshaftKind::Room { .. })
            .then(|| Tag::from(vec![Tag::from(vec![20, 26, -40, 22, 28, -39])]));
        cases.push(Case {
            structure: StructureId(1),
            entrances,
            ..case(
                Piece::Mineshaft(MineshaftPiece {
                    kind,
                    bounds: mineshaft_bounds(),
                    direction,
                    gen_depth,
                }),
                &fields,
            )
        });
    }
    cases
}

#[test]
fn pieces_are_written_as_the_reference_writes_them() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    for Case {
        structure,
        piece,
        fields,
        entrances,
    } in cases()
    {
        let context = PieceContext {
            frozen: &frozen,
            structure,
        };
        let fields = fields.into_iter().map(|(key, field)| (key, field.into()));
        let entrances = entrances.map(|entrances| ("Entrances", entrances));
        assert_eq!(
            written(&context, &piece),
            compound(fields.chain(entrances)),
            "{piece:?}"
        );
    }
}

fn mineshaft_bounds() -> PieceBox {
    PieceBox {
        min: BlockPos::new(18, 25, -40),
        max: BlockPos::new(29, 33, -30),
    }
}

fn mineshaft_entrance() -> PieceBox {
    PieceBox {
        min: BlockPos::new(20, 26, -40),
        max: BlockPos::new(22, 28, -39),
    }
}

#[test]
fn the_monument_building_is_written_with_its_room_graph() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    let context = PieceContext {
        frozen: &frozen,
        structure: StructureId(0),
    };
    let bounds = PieceBox {
        min: BlockPos::new(-29, 39, -29),
        max: BlockPos::new(28, 61, 28),
    };
    let piece = Piece::OceanMonument(OceanMonumentPiece {
        bounds,
        orientation: Orientation::East,
        rooms: vec![MonumentRoom {
            index: 10,
            has_opening: [false, true, true, false, false, true],
            connections: [None, Some(1), Some(2), None, None, Some(3)],
        }],
        children: vec![MonumentChild {
            kind: MonumentRoomKind::Simple {
                room: 0,
                main_design: 2,
            },
            bounds: PieceBox::new(BoundingBox::from_corners(
                BlockPos::new(-20, 39, -7),
                BlockPos::new(-20, 39, -7),
            )),
        }],
    });
    let room = compound([
        ("index", Tag::Int(10)),
        ("openings", Tag::ByteArray(vec![0, 1, 1, 0, 0, 1].into())),
        ("connections", Tag::from(vec![-1, 1, 2, -1, -1, 3])),
    ]);
    let child = compound([
        ("kind", text("simple")),
        ("bounds", Tag::from(vec![-20, 39, -7, -20, 39, -7])),
        ("room", Tag::Int(0)),
        ("design", Tag::Int(2)),
    ]);
    assert_eq!(
        written(&context, &piece),
        compound([
            ("id", text("minecraft:omb")),
            ("BB", Tag::from(vec![-29, 39, -29, 28, 61, 28])),
            ("O", Tag::Int(3)),
            ("GD", Tag::Int(0)),
            ("mcrs:rooms", Tag::from(vec![room])),
            ("mcrs:children", Tag::from(vec![child])),
        ])
    );
}

#[test]
fn a_moved_mineshaft_room_moves_its_entrances() {
    let mut room = Piece::Mineshaft(MineshaftPiece {
        kind: MineshaftKind::Room {
            entrances: vec![mineshaft_entrance()],
        },
        bounds: mineshaft_bounds(),
        direction: None,
        gen_depth: 0,
    });
    room.move_by(IVec3::new(0, 5, 0));
    let Piece::Mineshaft(MineshaftPiece {
        kind: MineshaftKind::Room { entrances },
        ..
    }) = &room
    else {
        panic!("the moved piece is a mineshaft room")
    };
    assert_eq!(entrances[0].min.y, 31);
}

fn saved_piece(id: &str, keys: Vec<(&str, Tag)>) -> Compound {
    let mut piece = Compound::new();
    piece.insert("id", format!("minecraft:{id}"));
    piece.insert("BB", Tag::from(vec![1, 2, 3, 4, 5, 6]));
    piece.insert("O", 1);
    piece.insert("GD", 3);
    for (key, value) in keys {
        piece.insert(key, value);
    }
    piece
}

fn flags(keys: &[&'static str]) -> Vec<(&'static str, Tag)> {
    keys.iter().map(|key| (*key, Tag::Byte(1))).collect()
}

fn ints(keys: &[&'static str]) -> Vec<(&'static str, Tag)> {
    keys.iter().map(|key| (*key, Tag::Int(7))).collect()
}

fn door(mut keys: Vec<(&'static str, Tag)>) -> Vec<(&'static str, Tag)> {
    keys.insert(0, ("EntryDoor", Tag::from("WOOD_DOOR".to_owned())));
    keys
}

fn template(mut keys: Vec<(&'static str, Tag)>) -> Vec<(&'static str, Tag)> {
    keys.extend(ints(&["TPX", "TPY", "TPZ"]));
    keys.push(("Template", Tag::from("minecraft:igloo/top".to_owned())));
    keys
}

fn rot(mut keys: Vec<(&'static str, Tag)>) -> Vec<(&'static str, Tag)> {
    keys.push(("Rot", Tag::from("CLOCKWISE_90".to_owned())));
    keys
}

fn size(mut keys: Vec<(&'static str, Tag)>) -> Vec<(&'static str, Tag)> {
    keys.extend(ints(&["Width", "Height", "Depth", "HPos"]));
    keys
}

#[expect(
    clippy::too_many_lines,
    reason = "one entry per piece type id of the saved layout"
)]
fn every_piece_type() -> Vec<Compound> {
    let mut pieces = Vec::new();
    let mut add = |id: &str, keys: Vec<(&str, Tag)>| pieces.push(saved_piece(id, keys));
    let mut corridor = flags(&["hr", "sc", "hps"]);
    corridor.extend(ints(&["Num", "MST"]));
    add("mscorridor", corridor);
    let mut crossing = flags(&["tf"]);
    crossing.push(("D", Tag::Byte(3)));
    crossing.push(("MST", Tag::Int(1)));
    add("mscrossing", crossing);
    add(
        "msroom",
        vec![
            (
                "Entrances",
                Tag::from(vec![Tag::from(vec![1, 2, 3, 4, 5, 6])]),
            ),
            ("MST", Tag::Int(1)),
        ],
    );
    add("msstairs", ints(&["MST"]));
    for id in [
        "nebcr",
        "nebs",
        "neccs",
        "nectb",
        "nece",
        "nescsc",
        "nesc",
        "necsr",
        "nerc",
        "nesr",
        "nestart",
        "btp",
        "omcr",
        "omdxr",
        "omdxyr",
        "omdyr",
        "omdyzr",
        "omdzr",
        "omentry",
        "ompenthouse",
        "omsimple",
        "omsimplet",
        "omwr",
    ] {
        add(id, Vec::new());
    }
    add("nebef", ints(&["Seed"]));
    add("nesclt", flags(&["Chest"]));
    add("nescrt", flags(&["Chest"]));
    add("nemt", flags(&["Mob"]));
    add("shcc", door(flags(&["Chest"])));
    add("shfc", door(ints(&["Steps"])));
    add(
        "sh5c",
        door(flags(&["leftLow", "leftHigh", "rightLow", "rightHigh"])),
    );
    for id in ["shlt", "shrt", "shph", "shssd"] {
        add(id, door(Vec::new()));
    }
    add("shli", door(flags(&["Tall"])));
    add("shpr", door(flags(&["Mob"])));
    add("shrc", door(ints(&["Type"])));
    add("shsd", door(flags(&["Source"])));
    add("shstart", door(flags(&["Source"])));
    add("shs", door(flags(&["Left", "Right"])));
    add(
        "tejp",
        size(flags(&[
            "placedMainChest",
            "placedHiddenChest",
            "placedTrap1",
            "placedTrap2",
        ])),
    );
    add(
        "tedp",
        size(flags(&[
            "hasPlacedChest0",
            "hasPlacedChest1",
            "hasPlacedChest2",
            "hasPlacedChest3",
        ])),
    );
    add("tesh", size(flags(&["Witch", "Cat"])));
    let mut room = Compound::new();
    room.insert("index", 4);
    room.insert("openings", Tag::ByteArray(vec![1, 0, 1, 0, 1, 0].into()));
    room.insert("connections", Tag::from(vec![-1, 2, -1, 3, -1, 5]));
    let child = |kind: &str, extra: &[(&str, i32)]| {
        let mut child = Compound::new();
        child.insert("kind", kind.to_owned());
        child.insert("bounds", Tag::from(vec![1, 2, 3, 4, 5, 6]));
        for (key, value) in extra {
            child.insert(*key, *value);
        }
        Tag::Compound(child)
    };
    add(
        "omb",
        vec![
            ("mcrs:rooms", Tag::from(vec![Tag::Compound(room)])),
            (
                "mcrs:children",
                Tag::from(vec![
                    child("simple", &[("room", 4), ("design", 2)]),
                    child("wing", &[("design", 1)]),
                    child("penthouse", &[]),
                    child("double_xy", &[("room", 5)]),
                ]),
            ),
        ],
    );
    add("iglu", rot(template(Vec::new())));
    add("nefos", rot(template(Vec::new())));
    let mut shipwreck = flags(&["isBeached", "height_adjusted"]);
    shipwreck.extend(template(Vec::new()));
    add("shipwreck", rot(shipwreck));
    let mut ruin = template(Vec::new());
    ruin.push(("Integrity", Tag::Float(0.5)));
    ruin.push(("BiomeType", Tag::from("COLD".to_owned())));
    ruin.extend(flags(&["IsLarge"]));
    add("orp", rot(ruin));
    add("ecp", rot(template(flags(&["OW"]))));
    let mut mansion = template(Vec::new());
    mansion.push(("Mi", Tag::from("LEFT_RIGHT".to_owned())));
    add("wmp", rot(mansion));
    let mut properties = Compound::new();
    for key in [
        "cold",
        "air_pocket",
        "overgrown",
        "vines",
        "replace_with_blackstone",
    ] {
        properties.insert(key, 1_i8);
    }
    properties.insert("mossiness", 0.25_f32);
    let mut portal = template(Vec::new());
    portal.push(("Rotation", Tag::from("CLOCKWISE_180".to_owned())));
    portal.push(("Mirror", Tag::from("FRONT_BACK".to_owned())));
    portal.push(("VerticalPlacement", Tag::from("partly_buried".to_owned())));
    portal.push(("Properties", Tag::Compound(properties)));
    add("rupo", portal);
    let mut junction = Compound::new();
    for key in ["source_x", "source_ground_y", "source_z", "delta_y"] {
        junction.insert(key, 3);
    }
    junction.insert("dest_proj", "rigid".to_owned());
    let mut element = Compound::new();
    element.insert("element_type", "minecraft:empty_pool_element".to_owned());
    let mut jigsaw = ints(&["PosX", "PosY", "PosZ", "ground_level_delta"]);
    jigsaw.push(("pool_element", Tag::Compound(element)));
    jigsaw.push(("rotation", Tag::from("NONE".to_owned())));
    jigsaw.push(("junctions", Tag::from(vec![Tag::Compound(junction)])));
    jigsaw.push((
        "liquid_settings",
        Tag::from("apply_waterlogging".to_owned()),
    ));
    add("jigsaw", jigsaw);
    pieces
}

#[test]
fn every_piece_type_loads_and_writes_the_same_compound() {
    use mcrs_minecraft_nbt_serde::tag_deserializer::from_compound;
    let pieces = every_piece_type();
    assert_eq!(
        pieces.len(),
        mcrs_minecraft_structure_piece::structure_piece_keys::StructurePieceType::ALL.len()
    );
    for piece in pieces {
        let id = piece.get_str("id").unwrap().into_owned();
        let saved: SavedPiece =
            from_compound(&piece).unwrap_or_else(|error| panic!("{id}: {error}"));
        let written = to_nbt_compound(&saved).unwrap();
        assert_eq!(
            sorted(Tag::Compound(written)),
            sorted(Tag::Compound(piece)),
            "{id}"
        );
    }
}
