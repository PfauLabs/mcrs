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
    BuriedTreasurePiece, DesertPyramidPiece, END_CITY_TEMPLATE_PREFIX, EndCityPiece, FortressKind,
    FortressPiece, IglooPiece, JigsawPiece, JungleTemplePiece, MineshaftKind, MineshaftPiece,
    MonumentChild, MonumentRoom, MonumentRoomKind, NetherFossilPiece, OceanMonumentPiece,
    OceanRuinPiece, Piece, RuinedPortalPiece, ShipwreckPiece, StrongholdKind, StrongholdPiece,
    SwampHutPiece, WoodlandMansionPiece,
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

    fn template_name(&self, template: TemplateId) -> Option<ResourceLocationBuf> {
        self.frozen
            .template(template)
            .map(|loaded| loaded.name.clone())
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
    pub fn saved(&self, piece: &Piece) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(match piece {
            Piece::Jigsaw(piece) => piece.saved(self)?,
            Piece::DesertPyramid(piece) => piece.saved(),
            Piece::JungleTemple(piece) => piece.saved(),
            Piece::SwampHut(piece) => piece.saved(),
            Piece::BuriedTreasure(piece) => piece.saved(),
            Piece::Fortress(piece) => piece.saved(),
            Piece::Shipwreck(piece) => piece.saved(self)?,
            Piece::OceanRuin(piece) => piece.saved(self)?,
            Piece::RuinedPortal(piece) => piece.saved(self)?,
            Piece::OceanMonument(piece) => {
                SavedPiece::OceanMonumentBuilding(MonumentBuildingTag::of(piece))
            }
            Piece::Mineshaft(piece) => piece.saved(self)?,
            Piece::Igloo(piece) => piece.saved(),
            Piece::NetherFossil(piece) => piece.saved(self)?,
            Piece::EndCity(piece) => piece.saved(self)?,
            Piece::WoodlandMansion(piece) => piece.saved(self)?,
            Piece::Stronghold(piece) => piece.saved(),
        })
    }
}

impl JigsawPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        let liquid = ctx.liquid_settings();
        Ok(SavedPiece::Jigsaw {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NO_ORIENTATION,
                gen_depth: 0,
            },
            pos_x: self.position.x,
            pos_y: self.position.y,
            pos_z: self.position.z,
            ground_level_delta: self.ground_level_delta,
            pool_element: ctx.pool_element(self.element).ok_or_else(|| {
                SerError::custom("a jigsaw piece of an element no loaded pool holds")
            })?,
            rotation: self.rotation,
            junctions: self.junctions.clone(),
            liquid_settings: (liquid != LiquidSettings::default()).then_some(liquid),
        })
    }
}

impl DesertPyramidPiece {
    fn saved(&self) -> SavedPiece {
        SavedPiece::DesertPyramid {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: self.orientation.data_2d(),
                gen_depth: 0,
            },
            width: DesertPyramidPiece::WIDTH,
            height: DesertPyramidPiece::HEIGHT,
            depth: DesertPyramidPiece::DEPTH,
            height_position: self.height_position,
            has_placed_chest_0: false,
            has_placed_chest_1: false,
            has_placed_chest_2: false,
            has_placed_chest_3: false,
        }
    }
}

impl JungleTemplePiece {
    fn saved(&self) -> SavedPiece {
        SavedPiece::JungleTemple {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: self.orientation.data_2d(),
                gen_depth: 0,
            },
            width: JungleTemplePiece::WIDTH,
            height: JungleTemplePiece::HEIGHT,
            depth: JungleTemplePiece::DEPTH,
            height_position: self.height_position,
            placed_main_chest: false,
            placed_hidden_chest: false,
            placed_trap_1: false,
            placed_trap_2: false,
        }
    }
}

impl SwampHutPiece {
    fn saved(&self) -> SavedPiece {
        SavedPiece::SwampHut {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: self.orientation.data_2d(),
                gen_depth: 0,
            },
            width: SwampHutPiece::WIDTH,
            height: SwampHutPiece::HEIGHT,
            depth: SwampHutPiece::DEPTH,
            height_position: self.height_position,
            witch: false,
            cat: false,
        }
    }
}

impl BuriedTreasurePiece {
    fn saved(&self) -> SavedPiece {
        SavedPiece::BuriedTreasure {
            bounds: box_array(self.bounds),
            orientation: NO_ORIENTATION,
            gen_depth: 0,
        }
    }
}

impl FortressPiece {
    fn saved(&self) -> SavedPiece {
        let header = GridTag::of(self);
        match self.kind {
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
            FortressKind::MonsterThrone => SavedPiece::FortressMonsterThrone { header, mob: false },
            FortressKind::RoomCrossing => SavedPiece::FortressRoomCrossing(header),
            FortressKind::StairsRoom => SavedPiece::FortressStairsRoom(header),
        }
    }
}

impl ShipwreckPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::Shipwreck {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NORTH_ORIENTATION,
                gen_depth: 0,
            },
            template_x: self.position.x,
            template_y: self.height,
            template_z: self.position.z,
            template: ctx.template_name_or(self.template)?.to_string(),
            is_beached: self.is_beached,
            rotation: self.rotation,
            height_adjusted: true,
        })
    }
}

impl OceanRuinPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::OceanRuin {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: Orientation::North.data_2d(),
                gen_depth: 0,
            },
            template_x: self.position.x,
            template_y: self.floor_y,
            template_z: self.position.z,
            template: ctx.template_name_or(self.template)?.to_string(),
            rotation: self.rotation,
            integrity: self.integrity,
            biome_temp: self.biome_temp,
            large: self.large,
        })
    }
}

impl RuinedPortalPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::RuinedPortal {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: Orientation::North.data_2d(),
                gen_depth: 0,
            },
            pos_x: self.position.x,
            pos_y: self.position.y,
            pos_z: self.position.z,
            template: ctx.template_name_or(self.template)?.to_string(),
            rotation: self.rotation,
            mirror: self.mirror,
            placement: self.placement,
            properties: self.properties,
        })
    }
}

impl MineshaftPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        let header = GridTag {
            bounds: box_array(self.bounds),
            orientation: self
                .orientation()
                .map_or(NO_ORIENTATION, Orientation::data_2d),
            gen_depth: self.gen_depth,
        };
        let mineshaft_type = ctx.mineshaft_type();
        Ok(match &self.kind {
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
                direction: self
                    .direction
                    .ok_or_else(|| SerError::custom("a mineshaft crossing without a direction"))?
                    .data_2d()
                    .try_into()
                    .unwrap_or_default(),
            },
            MineshaftKind::Stairs => SavedPiece::MineshaftStairs {
                header,
                mineshaft_type,
            },
        })
    }
}

impl IglooPiece {
    fn saved(&self) -> SavedPiece {
        SavedPiece::Igloo {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NORTH_ORIENTATION,
                gen_depth: 0,
            },
            template_x: self.position.x,
            template_y: self.height,
            template_z: self.position.z,
            template: self.template.location().to_string(),
            rotation: self.rotation,
        }
    }
}

impl NetherFossilPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::NetherFossil {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NORTH_ORIENTATION,
                gen_depth: 0,
            },
            template_x: self.position.x,
            template_y: self.position.y,
            template_z: self.position.z,
            template: ctx.template_name_or(self.template)?.to_string(),
            rotation: self.rotation,
        })
    }
}

impl EndCityPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::EndCity {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NORTH_ORIENTATION,
                gen_depth: self.gen_depth,
            },
            template_x: self.position.x,
            template_y: self.position.y,
            template_z: self.position.z,
            template: ctx.template_suffix(self.template, END_CITY_TEMPLATE_PREFIX)?,
            rotation: self.rotation,
            overwrite: self.overwrite,
        })
    }
}

impl WoodlandMansionPiece {
    fn saved(&self, ctx: &PieceContext<'_>) -> Result<SavedPiece, mcrs_minecraft_nbt::Error> {
        Ok(SavedPiece::WoodlandMansion {
            header: GridTag {
                bounds: box_array(self.bounds),
                orientation: NORTH_ORIENTATION,
                gen_depth: 0,
            },
            template_x: self.position.x,
            template_y: self.position.y,
            template_z: self.position.z,
            template: ctx.template_suffix(self.template, WoodlandMansionPiece::TEMPLATE_PREFIX)?,
            rotation: self.rotation,
            mirror: self.mirror,
        })
    }
}

impl StrongholdPiece {
    fn saved(&self) -> SavedPiece {
        let door = DoorTag::of(self);
        let DoorTag { header, entry_door } = door;
        let stairs = |source| StairsDownTag {
            header,
            entry_door,
            source,
        };
        match self.kind {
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
            StrongholdKind::RoomCrossing { variant } => SavedPiece::StrongholdRoomCrossing {
                header,
                entry_door,
                variant,
            },
            StrongholdKind::StraightStairsDown => SavedPiece::StrongholdStraightStairsDown(door),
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
            StrongholdKind::FillerCorridor { steps } => SavedPiece::StrongholdFillerCorridor {
                header,
                entry_door,
                steps,
            },
        }
    }
}
