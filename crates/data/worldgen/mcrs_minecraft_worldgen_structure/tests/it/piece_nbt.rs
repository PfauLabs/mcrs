use std::io::Cursor;
use std::sync::Arc;

use glam::IVec3;
use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_core::Rotation;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::deserializer::{Deserializer as NbtDeserializer, RootName};
use mcrs_minecraft_nbt_serde::{to_bytes, to_nbt_compound};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_structure_piece::piece::{Junction, SavedPiece, SmallDoor};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenElement, FrozenStructure, FrozenStructures, PoolId, StructureId,
    StructureKind, TemplateId,
};
use mcrs_minecraft_worldgen_structure::orient::Orientation;
use mcrs_minecraft_worldgen_structure::piece::{
    BuriedTreasurePiece, FortressKind, FortressPiece, IglooPiece, IglooTemplate, JigsawPiece,
    JungleTemplePiece, MineshaftKind, MineshaftPiece, MonumentChild, MonumentRoom,
    MonumentRoomKind, OceanMonumentPiece, Piece, StrongholdKind, StrongholdPiece,
};
use mcrs_minecraft_worldgen_structure::piece_nbt::{PieceContext, PieceSeed};
use mcrs_minecraft_worldgen_structure::{MineshaftType, Structure, TerrainAdaptation};
use mcrs_voxel::{BlockPos, BoundingBox};
use serde::de::DeserializeSeed;

fn frozen(liquid_settings: LiquidSettings) -> FrozenStructures {
    let mut frozen = FrozenStructures::default();
    let house = ResourceLocationBuf::read("minecraft:village/plains/houses/house_1").unwrap();
    let empty = ResourceLocationBuf::read("minecraft:empty").unwrap();
    frozen.template_ids.insert(house, TemplateId(0));
    frozen.template_ids.insert(
        rl!("minecraft:end_city/second_floor_1").to_buf(),
        TemplateId(1),
    );
    let single = |legacy: bool| FrozenElement::Single {
        template: TemplateId(0),
        legacy,
        processors: Holder::Reference(empty.clone()),
        projection: Projection::Rigid,
        liquid_settings: None,
    };
    frozen.elements.push(single(false));
    frozen.elements.push(single(true));
    frozen.elements.push(FrozenElement::List {
        elements: vec![ElementId(1)],
        projection: Projection::Rigid,
    });
    frozen.elements.push(FrozenElement::Single {
        template: TemplateId(0),
        legacy: false,
        processors: Holder::Reference(empty),
        projection: Projection::TerrainMatching,
        liquid_settings: Some(LiquidSettings::IgnoreWaterlogging),
    });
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
    frozen.structures.push(FrozenStructure {
        id: ResourceLocationBuf::read("minecraft:village_plains").unwrap(),
        step: DecorationStep::SurfaceStructures,
        step_index: 0,
        adaptation: TerrainAdaptation::BeardThin,
        biomes: Arc::default(),
        kind: StructureKind::Jigsaw {
            start_pool: PoolId(0),
            config: jigsaw,
        },
    });
    frozen.structures.push(FrozenStructure {
        id: ResourceLocationBuf::read("minecraft:mineshaft_mesa").unwrap(),
        step: DecorationStep::UndergroundStructures,
        step_index: 0,
        adaptation: TerrainAdaptation::None,
        biomes: Arc::default(),
        kind: StructureKind::Mineshaft {
            mineshaft_type: MineshaftType::Mesa,
            blocking: Arc::default(),
        },
    });
    frozen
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

fn round_trip(context: &PieceContext<'_>, piece: &Piece) -> Piece {
    let mut bytes = Vec::new();
    to_bytes(&context.nbt(piece), &mut bytes).unwrap();
    PieceSeed(*context)
        .deserialize(&mut NbtDeserializer::new(
            Cursor::new(bytes),
            RootName::Named,
        ))
        .unwrap()
}

#[test]
fn a_jigsaw_piece_round_trips_through_nbt_as_the_reference_writes_it() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    let context = PieceContext {
        frozen: &frozen,
        structure: StructureId(0),
    };
    for (element, projection) in [
        (0, Projection::Rigid),
        (1, Projection::Rigid),
        (2, Projection::Rigid),
        (3, Projection::TerrainMatching),
    ] {
        let piece = piece(element, projection);
        assert_eq!(round_trip(&context, &piece), piece);
    }

    let tag = to_nbt_compound(&context.nbt(&piece(1, Projection::Rigid))).unwrap();
    assert_eq!(tag.get_string("id"), Some("minecraft:jigsaw"));
    assert_eq!(
        tag.get_int_array("BB").map(<[i32]>::to_vec),
        Some(vec![-25, 63, 1030, -17, 90, 1041])
    );
    assert_eq!(tag.get_int("O"), Some(-1));
    assert_eq!(tag.get_int("GD"), Some(0));
    assert_eq!(tag.get_int("PosX"), Some(-17));
    assert_eq!(tag.get_int("ground_level_delta"), Some(1));
    assert_eq!(tag.get_string("rotation"), Some("CLOCKWISE_90"));
    assert!(tag.get_string("liquid_settings").is_none());
    let element = tag.get_compound("pool_element").unwrap();
    assert_eq!(
        element.get_string("element_type"),
        Some("minecraft:legacy_single_pool_element")
    );
    assert_eq!(
        element.get_string("location"),
        Some("minecraft:village/plains/houses/house_1")
    );
    assert_eq!(element.get_string("processors"), Some("minecraft:empty"));
    assert_eq!(element.get_string("projection"), Some("rigid"));
    let junction = &tag.get_list("junctions").unwrap()[0];
    let junction = junction.extract_compound().unwrap();
    assert_eq!(junction.get_int("source_ground_y"), Some(65));
    assert_eq!(junction.get_string("dest_proj"), Some("terrain_matching"));
}

#[derive(Clone, Copy)]
enum Field {
    Int(i32),
    Byte(i8),
    Str(&'static str),
    Ints(&'static [i32]),
}

type Fields = &'static [(&'static str, Field)];

struct Case {
    liquid_settings: LiquidSettings,
    structure: StructureId,
    piece: Piece,
    fields: Vec<(&'static str, Field)>,
    child_count: Option<usize>,
}

fn case(piece: Piece, fields: &[(&'static str, Field)]) -> Case {
    Case {
        liquid_settings: LiquidSettings::ApplyWaterlogging,
        structure: StructureId(0),
        piece,
        fields: fields.to_vec(),
        child_count: None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "lists one fixture per piece kind with the fields the game writes for it"
)]
fn cases() -> Vec<Case> {
    use Field::*;
    let mut cases = vec![
        Case {
            child_count: Some(12),
            ..case(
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
                    ("O", Int(3)),
                    ("GD", Int(0)),
                    ("Width", Int(12)),
                    ("Height", Int(10)),
                    ("Depth", Int(15)),
                    ("HPos", Int(70)),
                    ("placedMainChest", Byte(0)),
                    ("placedTrap2", Byte(0)),
                ],
            )
        },
        Case {
            child_count: Some(4),
            ..case(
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
            )
        },
        Case {
            child_count: Some(9),
            ..case(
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
                    ("O", Int(2)),
                    ("GD", Int(0)),
                    ("TPX", Int(-30)),
                    ("TPY", Int(57)),
                    ("TPZ", Int(52)),
                    ("Template", Str("minecraft:igloo/middle")),
                    ("Rot", Str("COUNTERCLOCKWISE_90")),
                ],
            )
        },
        Case {
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
            ..case(
                piece(0, Projection::Rigid),
                &[("liquid_settings", Str("ignore_waterlogging"))],
            )
        },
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
            &[],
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
            &[("leftLow", Byte(1)), ("rightLow", Byte(0))],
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
            &[],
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
            &[],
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
        let mut fields = vec![("id", Str(id)), ("O", Int(orientation)), ("MST", Int(1))];
        fields.extend_from_slice(extra);
        cases.push(Case {
            structure: StructureId(1),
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
fn pieces_round_trip_through_nbt_as_the_reference_writes_them() {
    for Case {
        liquid_settings,
        structure,
        piece,
        fields,
        child_count,
    } in cases()
    {
        let frozen = frozen(liquid_settings);
        let context = PieceContext {
            frozen: &frozen,
            structure,
        };
        assert_eq!(round_trip(&context, &piece), piece);
        let tag = to_nbt_compound(&context.nbt(&piece)).unwrap();
        for (key, field) in fields {
            let written = match field {
                Field::Int(value) => tag.get_int(key) == Some(value),
                Field::Byte(value) => tag.get_byte(key) == Some(value),
                Field::Str(value) => tag.get_string(key) == Some(value),
                Field::Ints(value) => tag.get_int_array(key) == Some(value),
            };
            assert!(written, "{key} of {piece:?}");
        }
        if let Some(count) = child_count {
            assert_eq!(tag.child_tags.len(), count, "{piece:?}");
        }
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
fn the_monument_building_round_trips_with_its_room_graph() {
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
    let tag = to_nbt_compound(&context.nbt(&piece)).unwrap();
    assert_eq!(tag.get_string("id"), Some("minecraft:omb"));
    assert_eq!(tag.get_int("O"), Some(3));
    assert_eq!(tag.get_int("GD"), Some(0));
    assert_eq!(tag.child_tags.len(), 6);
    let Piece::OceanMonument(loaded) = round_trip(&context, &piece) else {
        panic!("not a monument");
    };
    let Piece::OceanMonument(expected) = piece else {
        panic!("not a monument");
    };
    assert_eq!(loaded, expected);
}

#[test]
fn a_monument_saved_without_the_room_extension_loads_without_a_graph() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    let context = PieceContext {
        frozen: &frozen,
        structure: StructureId(0),
    };
    let piece = Piece::OceanMonument(OceanMonumentPiece {
        bounds: PieceBox::new(BoundingBox::from_corners(
            BlockPos::new(1, 2, 3),
            BlockPos::new(1, 2, 3),
        )),
        orientation: Orientation::North,
        rooms: vec![MonumentRoom {
            index: 10,
            has_opening: [true; 6],
            connections: [Some(0); 6],
        }],
        children: vec![MonumentChild {
            kind: MonumentRoomKind::Penthouse,
            bounds: PieceBox::new(BoundingBox::from_corners(
                BlockPos::new(1, 2, 3),
                BlockPos::new(1, 2, 3),
            )),
        }],
    });
    let mut tag = to_nbt_compound(&context.nbt(&piece)).unwrap();
    tag.child_tags
        .retain(|(name, _)| name != "mcrs:rooms" && name != "mcrs:children");
    let mut bytes = Vec::new();
    to_bytes(
        &mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(tag),
        &mut bytes,
    )
    .unwrap();
    let loaded = PieceSeed(context)
        .deserialize(&mut NbtDeserializer::new(
            Cursor::new(bytes),
            RootName::Named,
        ))
        .unwrap();
    let Piece::OceanMonument(loaded) = loaded else {
        panic!("not a monument");
    };
    assert!(loaded.rooms.is_empty());
    assert!(loaded.children.is_empty());
}

#[test]
fn a_mineshaft_room_carries_its_entrances_and_its_mineshaft_type() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    let mesa = PieceContext {
        frozen: &frozen,
        structure: StructureId(1),
    };
    let room = Piece::Mineshaft(MineshaftPiece {
        kind: MineshaftKind::Room {
            entrances: vec![mineshaft_entrance()],
        },
        bounds: mineshaft_bounds(),
        direction: None,
        gen_depth: 0,
    });
    let tag = to_nbt_compound(&mesa.nbt(&room)).unwrap();
    let entrances = tag.get_list("Entrances").unwrap();
    assert_eq!(
        entrances[0].extract_int_array().map(<[i32]>::to_vec),
        Some(vec![20, 26, -40, 22, 28, -39])
    );
    let mut moved = room.clone();
    moved.move_by(IVec3::new(0, 5, 0));
    let Piece::Mineshaft(MineshaftPiece {
        kind: MineshaftKind::Room { entrances },
        ..
    }) = &moved
    else {
        panic!("the moved piece is a mineshaft room")
    };
    assert_eq!(entrances[0].min.y, 31);

    let normal = PieceContext {
        frozen: &frozen,
        structure: StructureId(0),
    };
    let mut bytes = Vec::new();
    to_bytes(&mesa.nbt(&room), &mut bytes).unwrap();
    assert!(
        PieceSeed(normal)
            .deserialize(&mut NbtDeserializer::new(
                Cursor::new(bytes),
                RootName::Named
            ))
            .is_err(),
        "a mesa piece does not load into a normal mineshaft"
    );
}

#[test]
fn a_piece_the_frozen_set_cannot_resolve_is_refused() {
    let frozen = frozen(LiquidSettings::ApplyWaterlogging);
    let context = PieceContext {
        frozen: &frozen,
        structure: StructureId(0),
    };
    let jigsaw = |element: &str| {
        format!(
            r#"{{"id":"minecraft:jigsaw","BB":[0,0,0,1,1,1],"O":-1,"GD":0,"PosX":0,"PosY":0,"PosZ":0,"ground_level_delta":1,"pool_element":{element},"rotation":"NONE","junctions":[]}}"#
        )
    };
    for json in [
        jigsaw(
            r#"{"element_type":"minecraft:single_pool_element","location":"minecraft:nowhere","processors":"minecraft:empty","projection":"rigid"}"#,
        ),
        jigsaw(
            r#"{"element_type":"minecraft:single_pool_element","location":"minecraft:village/plains/houses/house_1","processors":"minecraft:mossify_10_percent","projection":"rigid"}"#,
        ),
        r#"{"id":"minecraft:iglu","BB":[0,0,0,1,1,1],"O":2,"GD":0,"TPX":0,"TPY":0,"TPZ":0,"Template":"minecraft:igloo/roof","Rot":"NONE"}"#.to_owned(),
    ] {
        let mut deserializer = serde_json::Deserializer::from_str(&json);
        assert!(PieceSeed(context).deserialize(&mut deserializer).is_err(), "{json}");
    }
}

fn sorted_tag(tag: &NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(compound) => {
            let mut entries: Vec<_> = compound
                .child_tags
                .iter()
                .map(|(key, value)| (key.clone(), sorted_tag(value)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            NbtTag::Compound(NbtCompound {
                child_tags: entries,
            })
        }
        NbtTag::List(items) => NbtTag::List(items.iter().map(sorted_tag).collect()),
        other => other.clone(),
    }
}

fn saved_piece(id: &str, keys: Vec<(&str, NbtTag)>) -> NbtCompound {
    let mut piece = NbtCompound::new();
    piece.put_string("id", format!("minecraft:{id}"));
    piece.put("BB", NbtTag::IntArray(vec![1, 2, 3, 4, 5, 6]));
    piece.put_int("O", 1);
    piece.put_int("GD", 3);
    for (key, value) in keys {
        piece.put(key, value);
    }
    piece
}

fn flags(keys: &[&'static str]) -> Vec<(&'static str, NbtTag)> {
    keys.iter().map(|key| (*key, NbtTag::Byte(1))).collect()
}

fn ints(keys: &[&'static str]) -> Vec<(&'static str, NbtTag)> {
    keys.iter().map(|key| (*key, NbtTag::Int(7))).collect()
}

fn door(mut keys: Vec<(&'static str, NbtTag)>) -> Vec<(&'static str, NbtTag)> {
    keys.insert(0, ("EntryDoor", NbtTag::String("WOOD_DOOR".to_owned())));
    keys
}

fn template(mut keys: Vec<(&'static str, NbtTag)>) -> Vec<(&'static str, NbtTag)> {
    keys.extend(ints(&["TPX", "TPY", "TPZ"]));
    keys.push(("Template", NbtTag::String("minecraft:igloo/top".to_owned())));
    keys
}

fn rot(mut keys: Vec<(&'static str, NbtTag)>) -> Vec<(&'static str, NbtTag)> {
    keys.push(("Rot", NbtTag::String("CLOCKWISE_90".to_owned())));
    keys
}

fn size(mut keys: Vec<(&'static str, NbtTag)>) -> Vec<(&'static str, NbtTag)> {
    keys.extend(ints(&["Width", "Height", "Depth", "HPos"]));
    keys
}

#[expect(
    clippy::too_many_lines,
    reason = "one entry per piece type id of the saved layout"
)]
fn every_piece_type() -> Vec<NbtCompound> {
    let mut pieces = Vec::new();
    let mut add = |id: &str, keys: Vec<(&str, NbtTag)>| pieces.push(saved_piece(id, keys));
    let mut corridor = flags(&["hr", "sc", "hps"]);
    corridor.extend(ints(&["Num", "MST"]));
    add("mscorridor", corridor);
    let mut crossing = flags(&["tf"]);
    crossing.push(("D", NbtTag::Byte(3)));
    crossing.push(("MST", NbtTag::Int(1)));
    add("mscrossing", crossing);
    add(
        "msroom",
        vec![
            (
                "Entrances",
                NbtTag::List(vec![NbtTag::IntArray(vec![1, 2, 3, 4, 5, 6])]),
            ),
            ("MST", NbtTag::Int(1)),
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
    let mut room = NbtCompound::new();
    room.put_int("index", 4);
    room.put("openings", NbtTag::ByteArray(vec![1, 0, 1, 0, 1, 0].into()));
    room.put("connections", NbtTag::IntArray(vec![-1, 2, -1, 3, -1, 5]));
    let child = |kind: &str, extra: &[(&str, i32)]| {
        let mut child = NbtCompound::new();
        child.put_string("kind", kind.to_owned());
        child.put("bounds", NbtTag::IntArray(vec![1, 2, 3, 4, 5, 6]));
        for (key, value) in extra {
            child.put_int(key, *value);
        }
        NbtTag::Compound(child)
    };
    add(
        "omb",
        vec![
            ("mcrs:rooms", NbtTag::List(vec![NbtTag::Compound(room)])),
            (
                "mcrs:children",
                NbtTag::List(vec![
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
    ruin.push(("Integrity", NbtTag::Float(0.5)));
    ruin.push(("BiomeType", NbtTag::String("COLD".to_owned())));
    ruin.extend(flags(&["IsLarge"]));
    add("orp", rot(ruin));
    add("ecp", rot(template(flags(&["OW"]))));
    let mut mansion = template(Vec::new());
    mansion.push(("Mi", NbtTag::String("LEFT_RIGHT".to_owned())));
    add("wmp", rot(mansion));
    let mut properties = NbtCompound::new();
    for key in [
        "cold",
        "air_pocket",
        "overgrown",
        "vines",
        "replace_with_blackstone",
    ] {
        properties.put_byte(key, 1);
    }
    properties.put_float("mossiness", 0.25);
    let mut portal = template(Vec::new());
    portal.push(("Rotation", NbtTag::String("CLOCKWISE_180".to_owned())));
    portal.push(("Mirror", NbtTag::String("FRONT_BACK".to_owned())));
    portal.push((
        "VerticalPlacement",
        NbtTag::String("partly_buried".to_owned()),
    ));
    portal.push(("Properties", NbtTag::Compound(properties)));
    add("rupo", portal);
    let mut junction = NbtCompound::new();
    for key in ["source_x", "source_ground_y", "source_z", "delta_y"] {
        junction.put_int(key, 3);
    }
    junction.put_string("dest_proj", "rigid".to_owned());
    let mut element = NbtCompound::new();
    element.put_string("element_type", "minecraft:empty_pool_element".to_owned());
    let mut jigsaw = ints(&["PosX", "PosY", "PosZ", "ground_level_delta"]);
    jigsaw.push(("pool_element", NbtTag::Compound(element)));
    jigsaw.push(("rotation", NbtTag::String("NONE".to_owned())));
    jigsaw.push(("junctions", NbtTag::List(vec![NbtTag::Compound(junction)])));
    jigsaw.push((
        "liquid_settings",
        NbtTag::String("apply_waterlogging".to_owned()),
    ));
    add("jigsaw", jigsaw);
    pieces
}

#[test]
fn every_piece_type_loads_and_writes_the_same_compound() {
    use mcrs_minecraft_nbt_serde::tag_deserializer::from_tag;
    let pieces = every_piece_type();
    assert_eq!(
        pieces.len(),
        mcrs_minecraft_structure_piece::structure_piece_keys::StructurePieceType::ALL.len()
    );
    for piece in pieces {
        let id = piece.get_string("id").unwrap().to_owned();
        let saved: SavedPiece = from_tag(NbtTag::Compound(piece.clone()))
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let written = to_nbt_compound(&saved).unwrap();
        assert_eq!(
            sorted_tag(&NbtTag::Compound(written)),
            sorted_tag(&NbtTag::Compound(piece)),
            "{id}"
        );
    }
}
