use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_structure_piece::piece::{
    DoorTag, GridTag, MonumentBuildingTag, MonumentChildTag, MonumentRoomTag, RegistryId,
    SavedPiece, SavedPoolElement, SavedProcessors, SavedSingleElement, StairsDownTag,
};

use crate::piece_box::PieceBox;
use mcrs_voxel::ColumnPos;
use serde::ser::Error as SerError;

use crate::MineshaftType;
use crate::frozen::{
    ElementId, FrozenElement, FrozenStructures, StructureId, StructureKind, TemplateId,
};
use crate::hardcoded::ocean_monument;
use crate::orient::Orientation;
use crate::piece::{
    DesertPyramidPiece, END_CITY_TEMPLATE_PREFIX, FortressKind, FortressPiece, JungleTemplePiece,
    MineshaftKind, MonumentChild, MonumentRoom, MonumentRoomKind, OceanMonumentPiece, Piece,
    StrongholdKind, StrongholdPiece, SwampHutPiece, WoodlandMansionPiece,
};
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::proto::processor_list;

#[derive(Clone, Copy)]
pub struct PieceContext<'a> {
    pub frozen: &'a FrozenStructures,
    pub structure: StructureId,
}

impl PieceContext<'_> {
    fn kind(&self) -> Option<&StructureKind> {
        self.frozen
            .structure(self.structure)
            .map(|structure| &structure.kind)
    }

    fn liquid_settings(&self) -> LiquidSettings {
        match self.kind() {
            Some(StructureKind::Jigsaw { config, .. }) => config.liquid_settings,
            _ => LiquidSettings::default(),
        }
    }

    fn mineshaft_type(&self) -> i32 {
        match self.kind() {
            Some(StructureKind::Mineshaft {
                mineshaft_type: MineshaftType::Mesa,
                ..
            }) => 1,
            _ => 0,
        }
    }

    pub fn template_name(&self, template: TemplateId) -> Option<ResourceLocationBuf> {
        self.frozen
            .template_ids
            .iter()
            .find(|(_, id)| **id == template)
            .map(|(location, _)| location.clone())
    }

    fn template_name_or(
        &self,
        template: TemplateId,
    ) -> Result<ResourceLocationBuf, mcrs_minecraft_nbt::Error> {
        self.template_name(template)
            .ok_or_else(|| SerError::custom("a piece names a template no loaded pool holds"))
    }

    fn template_suffix(
        &self,
        template: TemplateId,
        prefix: &str,
    ) -> Result<String, mcrs_minecraft_nbt::Error> {
        let name = self.template_name_or(template)?;
        name.path()
            .strip_prefix(prefix)
            .map(str::to_owned)
            .ok_or_else(|| {
                SerError::custom(format!("the piece's template {name} is not under {prefix}"))
            })
    }

    fn pool_element(&self, element: ElementId) -> Option<SavedPoolElement> {
        Some(match self.frozen.element(element)? {
            FrozenElement::Single {
                template,
                legacy,
                processors,
                projection,
                liquid_settings,
            } => {
                let processors = match processors {
                    Holder::Reference(id) => SavedProcessors::Reference(RegistryId(id.clone())),
                    Holder::Inline(list) => SavedProcessors::Inline(
                        processor_list(list)
                            .iter()
                            .map(|processor| {
                                mcrs_minecraft_nbt_serde::to_nbt_compound(processor).ok()
                            })
                            .collect::<Option<_>>()?,
                    ),
                };
                let single = SavedSingleElement {
                    location: self.template_name(*template)?,
                    processors,
                    projection: *projection,
                    override_liquid_settings: *liquid_settings,
                };
                if *legacy {
                    SavedPoolElement::LegacySingle(single)
                } else {
                    SavedPoolElement::Single(single)
                }
            }
            FrozenElement::List {
                elements,
                projection,
            } => SavedPoolElement::List {
                elements: elements
                    .iter()
                    .map(|id| self.pool_element(*id))
                    .collect::<Option<_>>()?,
                projection: *projection,
            },
            FrozenElement::Feature {
                feature,
                projection,
            } => {
                let Holder::Reference(feature) = feature else {
                    return None;
                };
                SavedPoolElement::Feature {
                    feature: RegistryId(feature.clone()),
                    projection: *projection,
                }
            }
            FrozenElement::Empty => SavedPoolElement::Empty {},
        })
    }
}

const NORTH_ORIENTATION: i32 = 2;

const NO_ORIENTATION: i32 = -1;

fn box_array(bounds: PieceBox) -> [i32; 6] {
    [
        bounds.min.x,
        bounds.min.y,
        bounds.min.z,
        bounds.max.x,
        bounds.max.y,
        bounds.max.z,
    ]
}

trait DoorTagExt: Sized {
    fn of(piece: &StrongholdPiece) -> Self;
}

trait MonumentBuildingTagExt: Sized {
    fn of(piece: &OceanMonumentPiece) -> Self;
}

trait MonumentRoomTagExt: Sized {
    fn of(room: &MonumentRoom) -> Self;
}

trait MonumentChildTagExt: Sized {
    fn of(child: &MonumentChild) -> Self;
}

trait GridTagExt: Sized {
    fn of(piece: &FortressPiece) -> Self;
}

impl DoorTagExt for DoorTag {
    fn of(piece: &StrongholdPiece) -> Self {
        DoorTag {
            header: GridTag {
                bounds: box_array(piece.bounds),
                orientation: piece.orientation.data_2d(),
                gen_depth: piece.gen_depth,
            },
            entry_door: piece.entry_door,
        }
    }
}

pub fn rebuild_monument_rooms(
    seed: i64,
    chunk: ColumnPos,
    saved: &mut MonumentBuildingTag,
) -> bool {
    let Some(built) = ocean_monument::rebuild(seed, chunk) else {
        return false;
    };
    let built = MonumentBuildingTag::of(&built);
    if built.header.bounds != saved.header.bounds
        || built.header.orientation != saved.header.orientation
    {
        return false;
    }
    *saved = built;
    true
}

impl MonumentBuildingTagExt for MonumentBuildingTag {
    fn of(piece: &OceanMonumentPiece) -> Self {
        MonumentBuildingTag {
            header: GridTag {
                bounds: box_array(piece.bounds),
                orientation: piece.orientation.data_2d(),
                gen_depth: 0,
            },
            rooms: piece.rooms.iter().map(MonumentRoomTag::of).collect(),
            children: piece.children.iter().map(MonumentChildTag::of).collect(),
        }
    }
}

impl MonumentRoomTagExt for MonumentRoomTag {
    fn of(room: &MonumentRoom) -> Self {
        let mut openings = [0; 6];
        for (saved, open) in openings.iter_mut().zip(room.has_opening) {
            *saved = i8::from(open);
        }
        MonumentRoomTag {
            index: room.index,
            openings,
            connections: room.connections.map(|room| room.map_or(-1, i32::from)),
        }
    }
}

impl MonumentChildTagExt for MonumentChildTag {
    fn of(child: &MonumentChild) -> Self {
        let bounds = box_array(child.bounds);
        match child.kind {
            MonumentRoomKind::Entry { room } => Self::Entry {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::Core { room } => Self::Core {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::DoubleX { room } => Self::DoubleX {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::DoubleXY { room } => Self::DoubleXY {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::DoubleY { room } => Self::DoubleY {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::DoubleYZ { room } => Self::DoubleYZ {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::DoubleZ { room } => Self::DoubleZ {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::Simple { room, main_design } => Self::Simple {
                bounds,
                room: i32::from(room),
                design: main_design,
            },
            MonumentRoomKind::SimpleTop { room } => Self::SimpleTop {
                bounds,
                room: i32::from(room),
            },
            MonumentRoomKind::Wing { main_design } => Self::Wing {
                bounds,
                design: main_design,
            },
            MonumentRoomKind::Penthouse => Self::Penthouse { bounds },
        }
    }
}

impl GridTagExt for GridTag {
    fn of(piece: &FortressPiece) -> Self {
        GridTag {
            bounds: box_array(piece.bounds),
            orientation: piece.orientation.data_2d(),
            gen_depth: piece.gen_depth,
        }
    }
}

impl PieceContext<'_> {
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per piece kind, each writing that kind's tag, in the reference's kind order"
    )]
    pub fn saved(&self, piece: &Piece) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        let tag = match piece {
            Piece::Jigsaw(piece) => {
                let liquid = self.liquid_settings();
                SavedPiece::Jigsaw {
                    header: GridTag {
                        bounds: box_array(piece.bounds),
                        orientation: NO_ORIENTATION,
                        gen_depth: 0,
                    },
                    pos_x: piece.position.x,
                    pos_y: piece.position.y,
                    pos_z: piece.position.z,
                    ground_level_delta: piece.ground_level_delta,
                    pool_element: self.pool_element(piece.element).ok_or_else(|| {
                        SerError::custom("a jigsaw piece of an element no loaded pool holds")
                    })?,
                    rotation: piece.rotation,
                    junctions: piece.junctions.clone(),
                    liquid_settings: (liquid != LiquidSettings::default()).then_some(liquid),
                }
            }
            Piece::DesertPyramid(piece) => SavedPiece::DesertPyramid {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: piece.orientation.data_2d(),
                    gen_depth: 0,
                },
                width: DesertPyramidPiece::WIDTH,
                height: DesertPyramidPiece::HEIGHT,
                depth: DesertPyramidPiece::DEPTH,
                height_position: piece.height_position,
                has_placed_chest_0: false,
                has_placed_chest_1: false,
                has_placed_chest_2: false,
                has_placed_chest_3: false,
            },
            Piece::JungleTemple(piece) => SavedPiece::JungleTemple {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: piece.orientation.data_2d(),
                    gen_depth: 0,
                },
                width: JungleTemplePiece::WIDTH,
                height: JungleTemplePiece::HEIGHT,
                depth: JungleTemplePiece::DEPTH,
                height_position: piece.height_position,
                placed_main_chest: false,
                placed_hidden_chest: false,
                placed_trap_1: false,
                placed_trap_2: false,
            },
            Piece::SwampHut(piece) => SavedPiece::SwampHut {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: piece.orientation.data_2d(),
                    gen_depth: 0,
                },
                width: SwampHutPiece::WIDTH,
                height: SwampHutPiece::HEIGHT,
                depth: SwampHutPiece::DEPTH,
                height_position: piece.height_position,
                witch: false,
                cat: false,
            },
            Piece::BuriedTreasure(piece) => SavedPiece::BuriedTreasure {
                bounds: box_array(piece.bounds),
                orientation: NO_ORIENTATION,
                gen_depth: 0,
            },
            Piece::Fortress(piece) => {
                let header = GridTag::of(piece);
                match piece.kind {
                    FortressKind::BridgeCrossing => SavedPiece::FortressBridgeCrossing(header),
                    FortressKind::BridgeEndFiller { seed } => {
                        SavedPiece::FortressBridgeEndFiller { header, seed }
                    }
                    FortressKind::BridgeStraight => SavedPiece::FortressBridgeStraight(header),
                    FortressKind::CorridorStairs => SavedPiece::FortressCorridorStairs(header),
                    FortressKind::CorridorBalcony => SavedPiece::FortressCorridorBalcony(header),
                    FortressKind::CastleEntrance => SavedPiece::FortressCastleEntrance(header),
                    FortressKind::SmallCorridorCrossing => {
                        SavedPiece::FortressSmallCorridorCrossing(header)
                    }
                    FortressKind::SmallCorridorLeftTurn { chest } => {
                        SavedPiece::FortressSmallCorridorLeftTurn { header, chest }
                    }
                    FortressKind::SmallCorridor => SavedPiece::FortressSmallCorridor(header),
                    FortressKind::SmallCorridorRightTurn { chest } => {
                        SavedPiece::FortressSmallCorridorRightTurn { header, chest }
                    }
                    FortressKind::StalkRoom => SavedPiece::FortressStalkRoom(header),
                    FortressKind::MonsterThrone => {
                        SavedPiece::FortressMonsterThrone { header, mob: false }
                    }
                    FortressKind::RoomCrossing => SavedPiece::FortressRoomCrossing(header),
                    FortressKind::StairsRoom => SavedPiece::FortressStairsRoom(header),
                }
            }
            Piece::Shipwreck(piece) => SavedPiece::Shipwreck {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: NORTH_ORIENTATION,
                    gen_depth: 0,
                },
                template_x: piece.position.x,
                template_y: piece.height,
                template_z: piece.position.z,
                template: self.template_name_or(piece.template)?.to_string(),
                is_beached: piece.is_beached,
                rotation: piece.rotation,
                height_adjusted: true,
            },
            Piece::OceanRuin(piece) => SavedPiece::OceanRuin {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: Orientation::North.data_2d(),
                    gen_depth: 0,
                },
                template_x: piece.position.x,
                template_y: piece.floor_y,
                template_z: piece.position.z,
                template: self.template_name_or(piece.template)?.to_string(),
                rotation: piece.rotation,
                integrity: piece.integrity,
                biome_temp: piece.biome_temp,
                large: piece.large,
            },
            Piece::RuinedPortal(piece) => SavedPiece::RuinedPortal {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: Orientation::North.data_2d(),
                    gen_depth: 0,
                },
                pos_x: piece.position.x,
                pos_y: piece.position.y,
                pos_z: piece.position.z,
                template: self.template_name_or(piece.template)?.to_string(),
                rotation: piece.rotation,
                mirror: piece.mirror,
                placement: piece.placement,
                properties: piece.properties,
            },
            Piece::OceanMonument(piece) => {
                SavedPiece::OceanMonumentBuilding(MonumentBuildingTag::of(piece))
            }
            Piece::Mineshaft(piece) => {
                let header = GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: piece
                        .orientation()
                        .map_or(NO_ORIENTATION, Orientation::data_2d),
                    gen_depth: piece.gen_depth,
                };
                let mineshaft_type = self.mineshaft_type();
                match &piece.kind {
                    MineshaftKind::Room { entrances } => SavedPiece::MineshaftRoom {
                        header,
                        mineshaft_type,
                        entrances: entrances.iter().map(|b| box_array(*b)).collect(),
                    },
                    MineshaftKind::Corridor {
                        has_rails,
                        spider_corridor,
                        num_sections,
                        spawner_host: _,
                    } => SavedPiece::MineshaftCorridor {
                        header,
                        mineshaft_type,
                        has_rails: *has_rails,
                        spider_corridor: *spider_corridor,
                        has_placed_spider: false,
                        num_sections: *num_sections,
                    },
                    MineshaftKind::Crossing { two_floored } => SavedPiece::MineshaftCrossing {
                        header,
                        mineshaft_type,
                        two_floored: *two_floored,
                        direction: piece
                            .direction
                            .ok_or_else(|| {
                                SerError::custom("a mineshaft crossing without a direction")
                            })?
                            .data_2d()
                            .try_into()
                            .unwrap_or_default(),
                    },
                    MineshaftKind::Stairs => SavedPiece::MineshaftStairs {
                        header,
                        mineshaft_type,
                    },
                }
            }
            Piece::Igloo(piece) => SavedPiece::Igloo {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: NORTH_ORIENTATION,
                    gen_depth: 0,
                },
                template_x: piece.position.x,
                template_y: piece.height,
                template_z: piece.position.z,
                template: piece.template.location().to_string(),
                rotation: piece.rotation,
            },
            Piece::NetherFossil(piece) => SavedPiece::NetherFossil {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: NORTH_ORIENTATION,
                    gen_depth: 0,
                },
                template_x: piece.position.x,
                template_y: piece.position.y,
                template_z: piece.position.z,
                template: self.template_name_or(piece.template)?.to_string(),
                rotation: piece.rotation,
            },
            Piece::EndCity(piece) => SavedPiece::EndCity {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: NORTH_ORIENTATION,
                    gen_depth: piece.gen_depth,
                },
                template_x: piece.position.x,
                template_y: piece.position.y,
                template_z: piece.position.z,
                template: self.template_suffix(piece.template, END_CITY_TEMPLATE_PREFIX)?,
                rotation: piece.rotation,
                overwrite: piece.overwrite,
            },
            Piece::WoodlandMansion(piece) => SavedPiece::WoodlandMansion {
                header: GridTag {
                    bounds: box_array(piece.bounds),
                    orientation: NORTH_ORIENTATION,
                    gen_depth: 0,
                },
                template_x: piece.position.x,
                template_y: piece.position.y,
                template_z: piece.position.z,
                template: self
                    .template_suffix(piece.template, WoodlandMansionPiece::TEMPLATE_PREFIX)?,
                rotation: piece.rotation,
                mirror: piece.mirror,
            },
            Piece::Stronghold(piece) => {
                let door = DoorTag::of(piece);
                let DoorTag { header, entry_door } = door;
                let stairs = |source| StairsDownTag {
                    header,
                    entry_door,
                    source,
                };
                match piece.kind {
                    StrongholdKind::Start => SavedPiece::StrongholdStart(stairs(true)),
                    StrongholdKind::StairsDown => SavedPiece::StrongholdStairsDown(stairs(false)),
                    StrongholdKind::Straight { left, right } => SavedPiece::StrongholdStraight {
                        header,
                        entry_door,
                        left,
                        right,
                    },
                    StrongholdKind::PrisonHall => SavedPiece::StrongholdPrisonHall(door),
                    StrongholdKind::LeftTurn => SavedPiece::StrongholdLeftTurn(door),
                    StrongholdKind::RightTurn => SavedPiece::StrongholdRightTurn(door),
                    StrongholdKind::RoomCrossing { variant } => {
                        SavedPiece::StrongholdRoomCrossing {
                            header,
                            entry_door,
                            variant,
                        }
                    }
                    StrongholdKind::StraightStairsDown => {
                        SavedPiece::StrongholdStraightStairsDown(door)
                    }
                    StrongholdKind::FiveCrossing {
                        left_low,
                        left_high,
                        right_low,
                        right_high,
                    } => SavedPiece::StrongholdFiveCrossing {
                        header,
                        entry_door,
                        left_low,
                        left_high,
                        right_low,
                        right_high,
                    },
                    StrongholdKind::ChestCorridor => SavedPiece::StrongholdChestCorridor {
                        header,
                        entry_door,
                        chest: false,
                    },
                    StrongholdKind::Library { tall } => SavedPiece::StrongholdLibrary {
                        header,
                        entry_door,
                        tall,
                    },
                    StrongholdKind::PortalRoom => SavedPiece::StrongholdPortalRoom {
                        header,
                        entry_door,
                        mob: false,
                    },
                    StrongholdKind::FillerCorridor { steps } => {
                        SavedPiece::StrongholdFillerCorridor {
                            header,
                            entry_door,
                            steps,
                        }
                    }
                }
            }
        };
        Ok(tag)
    }
}
