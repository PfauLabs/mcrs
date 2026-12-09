use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_structure_piece::piece::{
    DoorTag, GridTag, MonumentBuildingTag, MonumentChildTag, MonumentRoomTag, RegistryId,
    SavedPiece, SavedPoolElement, SavedProcessors, SavedSingleElement, StairsDownTag,
};
use std::fmt;

use crate::piece_box::PieceBox;
use glam::IVec3;
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_voxel::ColumnPos;
use serde::de::DeserializeSeed;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::MineshaftType;
use crate::frozen::{
    ElementId, FrozenElement, FrozenStructures, StructureId, StructureKind, TemplateId,
};
use crate::hardcoded::ocean_monument;
use crate::orient::Orientation;
use crate::piece::{
    BuriedTreasurePiece, DesertPyramidPiece, END_CITY_TEMPLATE_PREFIX, EndCityPiece, FortressKind,
    FortressPiece, IglooPiece, IglooTemplate, JigsawPiece, JungleTemplePiece, MineshaftKind,
    MineshaftPiece, MonumentChild, MonumentRoom, MonumentRoomKind, NetherFossilPiece,
    OceanMonumentPiece, OceanRuinPiece, Piece, RuinedPortalPiece, ShipwreckPiece, StrongholdKind,
    StrongholdPiece, SwampHutPiece, WoodlandMansionPiece,
};
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_worldgen_feature::pool::LiquidSettings;
use mcrs_minecraft_worldgen_feature::proto::{ProcessorList, StructureProcessor, processor_list};

enum WantedProcessors<'a> {
    Reference(&'a RegistryId),
    Inline(Vec<StructureProcessor>),
}

enum WantedElement<'a> {
    Single {
        saved: &'a SavedSingleElement,
        legacy: bool,
        processors: WantedProcessors<'a>,
    },
    List {
        elements: Vec<WantedElement<'a>>,
        projection: Projection,
    },
    Feature {
        feature: &'a RegistryId,
        projection: Projection,
    },
    Empty,
}

impl<'a> WantedElement<'a> {
    fn parse<E: serde::de::Error>(saved: &'a SavedPoolElement) -> Result<Self, E> {
        Ok(match saved {
            SavedPoolElement::Single(single) | SavedPoolElement::LegacySingle(single) => {
                let processors = match &single.processors {
                    SavedProcessors::Reference(id) => WantedProcessors::Reference(id),
                    SavedProcessors::Inline(compounds) => {
                        let mut parsed = Vec::with_capacity(compounds.len());
                        for compound in compounds {
                            parsed.push(
                                mcrs_minecraft_nbt_serde::from_tag::<StructureProcessor>(
                                    NbtTag::Compound(compound.clone()),
                                )
                                .map_err(|error| E::custom(format!("`processors`: {error}")))?,
                            );
                        }
                        WantedProcessors::Inline(parsed)
                    }
                };
                WantedElement::Single {
                    saved: single,
                    legacy: matches!(saved, SavedPoolElement::LegacySingle(_)),
                    processors,
                }
            }
            SavedPoolElement::List {
                elements,
                projection,
            } => WantedElement::List {
                elements: elements.iter().map(Self::parse).collect::<Result<_, E>>()?,
                projection: *projection,
            },
            SavedPoolElement::Feature {
                feature,
                projection,
            } => WantedElement::Feature {
                feature,
                projection: *projection,
            },
            SavedPoolElement::Empty {} => WantedElement::Empty,
        })
    }
}

fn processors_match(loaded: &Holder<ProcessorList>, wanted: &WantedProcessors) -> bool {
    match (loaded, wanted) {
        (Holder::Reference(id), WantedProcessors::Reference(wanted)) => *id == wanted.0,
        (Holder::Inline(list), WantedProcessors::Inline(wanted)) => {
            let loaded = processor_list(list);
            loaded.len() == wanted.len()
                && loaded
                    .iter()
                    .zip(wanted)
                    .all(|(processor, wanted)| wanted == processor)
        }
        (Holder::Reference(_), WantedProcessors::Inline(_))
        | (Holder::Inline(_), WantedProcessors::Reference(_)) => false,
    }
}

#[derive(Clone, Copy)]
pub struct PieceContext<'a> {
    pub frozen: &'a FrozenStructures,
    pub structure: StructureId,
}

impl PieceContext<'_> {
    pub fn nbt<'a>(&'a self, piece: &'a Piece) -> PieceNbt<'a> {
        PieceNbt {
            piece,
            context: self,
        }
    }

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

    fn mineshaft<E: serde::de::Error>(
        &self,
        mineshaft_type: i32,
        piece: MineshaftPiece,
    ) -> Result<Piece, E> {
        if mineshaft_type != self.mineshaft_type() {
            return Err(E::custom("a mineshaft piece of another mineshaft type"));
        }
        Ok(Piece::Mineshaft(piece))
    }

    pub fn template_name(&self, template: TemplateId) -> Option<ResourceLocationBuf> {
        self.frozen
            .template_ids
            .iter()
            .find(|(_, id)| **id == template)
            .map(|(location, _)| location.clone())
    }

    fn template_name_or<E: serde::ser::Error>(
        &self,
        template: TemplateId,
    ) -> Result<ResourceLocationBuf, E> {
        self.template_name(template)
            .ok_or_else(|| E::custom("a piece names a template no loaded pool holds"))
    }

    fn template_suffix<E: serde::ser::Error>(
        &self,
        template: TemplateId,
        prefix: &str,
    ) -> Result<String, E> {
        let name = self.template_name_or::<E>(template)?;
        name.path()
            .strip_prefix(prefix)
            .map(str::to_owned)
            .ok_or_else(|| E::custom(format!("the piece's template {name} is not under {prefix}")))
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

    fn element_id<E: serde::de::Error>(
        &self,
        saved: &SavedPoolElement,
    ) -> Result<(ElementId, &FrozenElement), E> {
        let wanted = WantedElement::parse::<E>(saved)?;
        self.frozen
            .elements
            .iter()
            .enumerate()
            .find(|(_, element)| self.element_matches(element, &wanted))
            .map(|(index, element)| (ElementId(index as u32), element))
            .ok_or_else(|| E::custom("the pool element is not one any loaded pool holds"))
    }

    fn element_matches(&self, element: &FrozenElement, wanted: &WantedElement) -> bool {
        match (element, wanted) {
            (
                FrozenElement::Single {
                    template,
                    legacy,
                    processors,
                    projection,
                    liquid_settings,
                },
                WantedElement::Single {
                    saved,
                    legacy: wanted_legacy,
                    processors: wanted_processors,
                },
            ) => {
                self.frozen.template_ids.get(&saved.location) == Some(template)
                    && legacy == wanted_legacy
                    && processors_match(processors, wanted_processors)
                    && *projection == saved.projection
                    && *liquid_settings == saved.override_liquid_settings
            }
            (
                FrozenElement::List {
                    elements,
                    projection,
                },
                WantedElement::List {
                    elements: wanted,
                    projection: wanted_projection,
                },
            ) => {
                *projection == *wanted_projection
                    && elements.len() == wanted.len()
                    && elements.iter().zip(wanted).all(|(id, wanted)| {
                        self.frozen
                            .element(*id)
                            .is_some_and(|element| self.element_matches(element, wanted))
                    })
            }
            (
                FrozenElement::Feature {
                    feature,
                    projection,
                },
                WantedElement::Feature {
                    feature: wanted,
                    projection: wanted_projection,
                },
            ) => {
                matches!(feature, Holder::Reference(id) if *id == wanted.0)
                    && *projection == *wanted_projection
            }
            (FrozenElement::Empty, WantedElement::Empty) => true,
            _ => false,
        }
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

fn box_of(array: [i32; 6]) -> PieceBox {
    PieceBox {
        min: IVec3::new(array[0], array[1], array[2]).into(),
        max: IVec3::new(array[3], array[4], array[5]).into(),
    }
}

trait DoorTagExt: Sized {
    fn of(piece: &StrongholdPiece) -> Self;
    fn piece<E: serde::de::Error>(self, kind: StrongholdKind) -> Result<Piece, E>;
}

trait MonumentBuildingTagExt: Sized {
    fn of(piece: &OceanMonumentPiece) -> Self;
    fn piece<E: serde::de::Error>(self) -> Result<OceanMonumentPiece, E>;
}

trait MonumentRoomTagExt: Sized {
    fn of(room: &MonumentRoom) -> Self;
    fn room<E: serde::de::Error>(self) -> Result<MonumentRoom, E>;
}

trait MonumentChildTagExt: Sized {
    fn of(child: &MonumentChild) -> Self;
    fn child<E: serde::de::Error>(self) -> Result<MonumentChild, E>;
}

trait GridTagExt: Sized {
    fn of(piece: &FortressPiece) -> Self;
    fn piece<E: serde::de::Error>(self, kind: FortressKind) -> Result<Piece, E>;
    fn oriented<E: serde::de::Error>(&self) -> Result<Orientation, E>;
}

fn room_byte<E: serde::de::Error>(value: i32) -> Result<u8, E> {
    u8::try_from(value).map_err(|_| E::custom("a monument room is not a byte"))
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

    fn piece<E: serde::de::Error>(self, kind: StrongholdKind) -> Result<Piece, E> {
        Ok(Piece::Stronghold(StrongholdPiece {
            kind,
            entry_door: self.entry_door,
            bounds: box_of(self.header.bounds),
            orientation: Orientation::from_data_2d(self.header.orientation)
                .ok_or_else(|| E::custom("a stronghold piece without an orientation"))?,
            gen_depth: self.header.gen_depth,
        }))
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

    fn piece<E: serde::de::Error>(self) -> Result<OceanMonumentPiece, E> {
        Ok(OceanMonumentPiece {
            bounds: box_of(self.header.bounds),
            orientation: Orientation::from_data_2d(self.header.orientation)
                .ok_or_else(|| E::custom("a monument without an orientation"))?,
            rooms: self
                .rooms
                .into_iter()
                .map(MonumentRoomTag::room)
                .collect::<Result<_, _>>()?,
            children: self
                .children
                .into_iter()
                .map(MonumentChildTag::child)
                .collect::<Result<_, _>>()?,
        })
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

    fn room<E: serde::de::Error>(self) -> Result<MonumentRoom, E> {
        let mut openings = [false; 6];
        for (open, saved) in openings.iter_mut().zip(self.openings) {
            *open = match saved {
                0 => false,
                1 => true,
                _ => return Err(E::custom("a monument room opening is not a flag")),
            };
        }
        let mut connections = [None; 6];
        for (connection, saved) in connections.iter_mut().zip(self.connections) {
            *connection = match saved {
                -1 => None,
                0..=255 => Some(room_byte(saved)?),
                _ => return Err(E::custom("a monument room connection is not a room")),
            };
        }
        Ok(MonumentRoom {
            index: self.index,
            has_opening: openings,
            connections,
        })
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

    fn child<E: serde::de::Error>(self) -> Result<MonumentChild, E> {
        let (bounds, kind) = match self {
            Self::Entry { bounds, room } => (
                bounds,
                MonumentRoomKind::Entry {
                    room: room_byte(room)?,
                },
            ),
            Self::Core { bounds, room } => (
                bounds,
                MonumentRoomKind::Core {
                    room: room_byte(room)?,
                },
            ),
            Self::DoubleX { bounds, room } => (
                bounds,
                MonumentRoomKind::DoubleX {
                    room: room_byte(room)?,
                },
            ),
            Self::DoubleXY { bounds, room } => (
                bounds,
                MonumentRoomKind::DoubleXY {
                    room: room_byte(room)?,
                },
            ),
            Self::DoubleY { bounds, room } => (
                bounds,
                MonumentRoomKind::DoubleY {
                    room: room_byte(room)?,
                },
            ),
            Self::DoubleYZ { bounds, room } => (
                bounds,
                MonumentRoomKind::DoubleYZ {
                    room: room_byte(room)?,
                },
            ),
            Self::DoubleZ { bounds, room } => (
                bounds,
                MonumentRoomKind::DoubleZ {
                    room: room_byte(room)?,
                },
            ),
            Self::Simple {
                bounds,
                room,
                design,
            } => (
                bounds,
                MonumentRoomKind::Simple {
                    room: room_byte(room)?,
                    main_design: design,
                },
            ),
            Self::SimpleTop { bounds, room } => (
                bounds,
                MonumentRoomKind::SimpleTop {
                    room: room_byte(room)?,
                },
            ),
            Self::Wing { bounds, design } => (
                bounds,
                MonumentRoomKind::Wing {
                    main_design: design,
                },
            ),
            Self::Penthouse { bounds } => (bounds, MonumentRoomKind::Penthouse),
        };
        Ok(MonumentChild {
            kind,
            bounds: box_of(bounds),
        })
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

    fn piece<E: serde::de::Error>(self, kind: FortressKind) -> Result<Piece, E> {
        Ok(Piece::Fortress(FortressPiece {
            kind,
            bounds: box_of(self.bounds),
            orientation: self.oriented()?,
            gen_depth: self.gen_depth,
        }))
    }

    fn oriented<E: serde::de::Error>(&self) -> Result<Orientation, E> {
        Orientation::from_data_2d(self.orientation)
            .ok_or_else(|| E::custom("a grid piece without an orientation"))
    }
}

pub struct PieceNbt<'a> {
    piece: &'a Piece,
    context: &'a PieceContext<'a>,
}

impl Serialize for PieceNbt<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.context
            .saved::<S::Error>(self.piece)?
            .serialize(serializer)
    }
}

impl PieceContext<'_> {
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per piece kind, each writing that kind's tag, in the reference's kind order"
    )]
    pub fn saved<E: serde::ser::Error>(&self, piece: &Piece) -> Result<SavedPiece, E> {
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
                        E::custom("a jigsaw piece of an element no loaded pool holds")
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
                template: self.template_name_or::<E>(piece.template)?.to_string(),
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
                template: self.template_name_or::<E>(piece.template)?.to_string(),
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
                template: self.template_name_or::<E>(piece.template)?.to_string(),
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
                            .ok_or_else(|| E::custom("a mineshaft crossing without a direction"))?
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
                template: self.template_name_or::<E>(piece.template)?.to_string(),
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
                template: self.template_suffix::<E>(piece.template, END_CITY_TEMPLATE_PREFIX)?,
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
                    .template_suffix::<E>(piece.template, WoodlandMansionPiece::TEMPLATE_PREFIX)?,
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

impl fmt::Debug for PieceNbt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.piece.fmt(f)
    }
}

pub struct PieceSeed<'a>(pub PieceContext<'a>);

impl<'de> DeserializeSeed<'de> for PieceSeed<'_> {
    type Value = Piece;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Piece, D::Error> {
        self.0
            .piece(<SavedPiece as Deserialize>::deserialize(deserializer)?)
    }
}

fn location<E: serde::de::Error>(text: &str) -> Result<ResourceLocationBuf, E> {
    ResourceLocationBuf::read(text)
        .map_err(|_| E::custom(format!("`{text}` is not a resource location")))
}

impl PieceContext<'_> {
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per piece tag, each rebuilding that kind's piece, in the reference's kind order"
    )]
    pub fn piece<E: serde::de::Error>(&self, saved: SavedPiece) -> Result<Piece, E> {
        match saved {
            SavedPiece::Jigsaw {
                header: GridTag { bounds, .. },
                pos_x,
                pos_y,
                pos_z,
                ground_level_delta,
                pool_element,
                rotation,
                junctions,
                ..
            } => {
                let (element, frozen_element) = self.element_id(&pool_element)?;
                let projection = frozen_element
                    .projection()
                    .ok_or_else(|| E::custom("a jigsaw piece of an empty element"))?;
                Ok(Piece::Jigsaw(JigsawPiece {
                    element,
                    position: IVec3::new(pos_x, pos_y, pos_z),
                    rotation,
                    bounds: box_of(bounds),
                    projection,
                    ground_level_delta,
                    junctions,
                }))
            }
            SavedPiece::DesertPyramid {
                header:
                    GridTag {
                        bounds,
                        orientation,
                        ..
                    },
                height_position,
                ..
            } => Ok(Piece::DesertPyramid(DesertPyramidPiece {
                bounds: box_of(bounds),
                orientation: Orientation::from_data_2d(orientation)
                    .ok_or_else(|| E::custom("a desert pyramid without an orientation"))?,
                height_position,
            })),
            SavedPiece::JungleTemple {
                header:
                    GridTag {
                        bounds,
                        orientation,
                        ..
                    },
                height_position,
                ..
            } => Ok(Piece::JungleTemple(JungleTemplePiece {
                bounds: box_of(bounds),
                orientation: Orientation::from_data_2d(orientation)
                    .ok_or_else(|| E::custom("a jungle temple without an orientation"))?,
                height_position,
            })),
            SavedPiece::SwampHut {
                header:
                    GridTag {
                        bounds,
                        orientation,
                        ..
                    },
                height_position,
                ..
            } => Ok(Piece::SwampHut(SwampHutPiece {
                bounds: box_of(bounds),
                orientation: Orientation::from_data_2d(orientation)
                    .ok_or_else(|| E::custom("a swamp hut without an orientation"))?,
                height_position,
            })),
            SavedPiece::BuriedTreasure { bounds, .. } => {
                Ok(Piece::BuriedTreasure(BuriedTreasurePiece {
                    bounds: box_of(bounds),
                }))
            }
            SavedPiece::FortressBridgeCrossing(grid) => grid.piece(FortressKind::BridgeCrossing),
            SavedPiece::FortressBridgeEndFiller { header, seed } => {
                header.piece(FortressKind::BridgeEndFiller { seed })
            }
            SavedPiece::FortressBridgeStraight(grid) => grid.piece(FortressKind::BridgeStraight),
            SavedPiece::FortressCorridorStairs(grid) => grid.piece(FortressKind::CorridorStairs),
            SavedPiece::FortressCorridorBalcony(grid) => grid.piece(FortressKind::CorridorBalcony),
            SavedPiece::FortressCastleEntrance(grid) => grid.piece(FortressKind::CastleEntrance),
            SavedPiece::FortressSmallCorridorCrossing(grid) => {
                grid.piece(FortressKind::SmallCorridorCrossing)
            }
            SavedPiece::FortressSmallCorridorLeftTurn { header, chest } => {
                header.piece(FortressKind::SmallCorridorLeftTurn { chest })
            }
            SavedPiece::FortressSmallCorridor(grid) => grid.piece(FortressKind::SmallCorridor),
            SavedPiece::FortressSmallCorridorRightTurn { header, chest } => {
                header.piece(FortressKind::SmallCorridorRightTurn { chest })
            }
            SavedPiece::FortressStalkRoom(grid) => grid.piece(FortressKind::StalkRoom),
            SavedPiece::FortressMonsterThrone { header, .. } => {
                header.piece(FortressKind::MonsterThrone)
            }
            SavedPiece::FortressRoomCrossing(grid) => grid.piece(FortressKind::RoomCrossing),
            SavedPiece::FortressStairsRoom(grid) => grid.piece(FortressKind::StairsRoom),
            SavedPiece::Shipwreck {
                header: GridTag { bounds, .. },
                template_x,
                template_y,
                template_z,
                template,
                is_beached,
                rotation,
                ..
            } => {
                let bounds = box_of(bounds);
                let template = location::<E>(&template)?;
                let template =
                    *self.frozen.template_ids.get(&template).ok_or_else(|| {
                        E::custom(format!("the template {template} is not loaded"))
                    })?;
                Ok(Piece::Shipwreck(ShipwreckPiece {
                    template,
                    position: IVec3::new(template_x, bounds.min.y, template_z),
                    rotation,
                    is_beached,
                    bounds,
                    height: template_y,
                }))
            }
            SavedPiece::OceanRuin {
                header: GridTag { bounds, .. },
                template_x,
                template_y,
                template_z,
                template,
                rotation,
                integrity,
                biome_temp,
                large,
                ..
            } => {
                let template = location::<E>(&template)?;
                let template =
                    *self.frozen.template_ids.get(&template).ok_or_else(|| {
                        E::custom(format!("the template {template} is not loaded"))
                    })?;
                let bounds = box_of(bounds);
                Ok(Piece::OceanRuin(OceanRuinPiece {
                    template,
                    position: IVec3::new(template_x, bounds.min.y, template_z),
                    rotation,
                    bounds,
                    integrity,
                    biome_temp,
                    large,
                    floor_y: template_y,
                }))
            }
            SavedPiece::RuinedPortal {
                header: GridTag { bounds, .. },
                pos_x,
                pos_y,
                pos_z,
                template,
                rotation,
                mirror,
                placement,
                properties,
                ..
            } => {
                let template = location::<E>(&template)?;
                let template = *self.frozen.template_ids.get(&template).ok_or_else(|| {
                    E::custom(format!(
                        "the template {template} is not one any loaded structure draws"
                    ))
                })?;
                Ok(Piece::RuinedPortal(RuinedPortalPiece {
                    template,
                    position: IVec3::new(pos_x, pos_y, pos_z),
                    rotation,
                    mirror,
                    bounds: box_of(bounds),
                    placement,
                    properties,
                }))
            }
            SavedPiece::FortressStart(_)
            | SavedPiece::OceanMonumentEntry(_)
            | SavedPiece::OceanMonumentCore(_)
            | SavedPiece::OceanMonumentDoubleX(_)
            | SavedPiece::OceanMonumentDoubleXY(_)
            | SavedPiece::OceanMonumentDoubleY(_)
            | SavedPiece::OceanMonumentDoubleYZ(_)
            | SavedPiece::OceanMonumentDoubleZ(_)
            | SavedPiece::OceanMonumentPenthouse(_)
            | SavedPiece::OceanMonumentSimple(_)
            | SavedPiece::OceanMonumentSimpleTop(_)
            | SavedPiece::OceanMonumentWing(_) => Err(E::custom("the piece has no runtime form")),
            SavedPiece::OceanMonumentBuilding(tag) => tag.piece().map(Piece::OceanMonument),
            SavedPiece::MineshaftRoom {
                header: GridTag {
                    bounds, gen_depth, ..
                },
                mineshaft_type,
                entrances,
                ..
            } => self.mineshaft(
                mineshaft_type,
                MineshaftPiece {
                    kind: MineshaftKind::Room {
                        entrances: entrances.into_iter().map(box_of).collect(),
                    },
                    bounds: box_of(bounds),
                    direction: None,
                    gen_depth,
                },
            ),
            SavedPiece::MineshaftCorridor {
                header:
                    GridTag {
                        bounds,
                        orientation,
                        gen_depth,
                    },
                mineshaft_type,
                has_rails,
                spider_corridor,
                num_sections,
                ..
            } => self.mineshaft(
                mineshaft_type,
                MineshaftPiece {
                    kind: MineshaftKind::Corridor {
                        has_rails,
                        spider_corridor,
                        num_sections,
                        spawner_host: None,
                    },
                    bounds: box_of(bounds),
                    direction: Some(facing(orientation, "a mineshaft corridor")?),
                    gen_depth,
                },
            ),
            SavedPiece::MineshaftCrossing {
                header: GridTag {
                    bounds, gen_depth, ..
                },
                mineshaft_type,
                two_floored,
                direction,
                ..
            } => self.mineshaft(
                mineshaft_type,
                MineshaftPiece {
                    kind: MineshaftKind::Crossing { two_floored },
                    bounds: box_of(bounds),
                    direction: Some(facing(i32::from(direction), "a mineshaft crossing")?),
                    gen_depth,
                },
            ),
            SavedPiece::MineshaftStairs {
                header:
                    GridTag {
                        bounds,
                        orientation,
                        gen_depth,
                    },
                mineshaft_type,
            } => self.mineshaft(
                mineshaft_type,
                MineshaftPiece {
                    kind: MineshaftKind::Stairs,
                    bounds: box_of(bounds),
                    direction: Some(facing(orientation, "mineshaft stairs")?),
                    gen_depth,
                },
            ),
            SavedPiece::Igloo {
                header: GridTag { bounds, .. },
                template_x,
                template_y,
                template_z,
                template,
                rotation,
                ..
            } => {
                let bounds = box_of(bounds);
                let template = location::<E>(&template)?;
                Ok(Piece::Igloo(IglooPiece {
                    template: IglooTemplate::from_location(&template)
                        .ok_or_else(|| E::custom(format!("{template} is not an igloo template")))?,
                    position: IVec3::new(template_x, bounds.min.y, template_z),
                    rotation,
                    bounds,
                    height: template_y,
                }))
            }
            SavedPiece::NetherFossil {
                header: GridTag { bounds, .. },
                template_x,
                template_y,
                template_z,
                template,
                rotation,
                ..
            } => {
                let template = location::<E>(&template)?;
                Ok(Piece::NetherFossil(NetherFossilPiece {
                    template: *self.frozen.template_ids.get(&template).ok_or_else(|| {
                        E::custom(format!("the template {template} is not loaded"))
                    })?,
                    position: IVec3::new(template_x, template_y, template_z),
                    rotation,
                    bounds: box_of(bounds),
                }))
            }
            SavedPiece::EndCity {
                header: GridTag {
                    bounds, gen_depth, ..
                },
                template_x,
                template_y,
                template_z,
                template,
                rotation,
                overwrite,
                ..
            } => {
                let location = ResourceLocationBuf::minecraft(&format!(
                    "{END_CITY_TEMPLATE_PREFIX}{template}"
                ))
                .map_err(E::custom)?;
                let template = *self.frozen.template_ids.get(&location).ok_or_else(|| {
                    E::custom(format!("the end city template {location} is not loaded"))
                })?;
                Ok(Piece::EndCity(EndCityPiece {
                    template,
                    position: IVec3::new(template_x, template_y, template_z),
                    rotation,
                    overwrite,
                    bounds: box_of(bounds),
                    gen_depth,
                }))
            }
            SavedPiece::WoodlandMansion {
                header: GridTag { bounds, .. },
                template_x,
                template_y,
                template_z,
                template,
                rotation,
                mirror,
                ..
            } => {
                let name = ResourceLocationBuf::minecraft(&format!(
                    "{}{template}",
                    WoodlandMansionPiece::TEMPLATE_PREFIX
                ))
                .map_err(E::custom)?;
                let template = *self.frozen.template_ids.get(&name).ok_or_else(|| {
                    E::custom(format!("the mansion template {name} is not loaded"))
                })?;
                Ok(Piece::WoodlandMansion(WoodlandMansionPiece {
                    template,
                    position: IVec3::new(template_x, template_y, template_z),
                    rotation,
                    mirror,
                    bounds: box_of(bounds),
                }))
            }
            SavedPiece::StrongholdStart(tag) | SavedPiece::StrongholdStairsDown(tag) => DoorTag {
                header: tag.header,
                entry_door: tag.entry_door,
            }
            .piece(if tag.source {
                StrongholdKind::Start
            } else {
                StrongholdKind::StairsDown
            }),
            SavedPiece::StrongholdStraight {
                header,
                entry_door,
                left,
                right,
            } => DoorTag { header, entry_door }.piece(StrongholdKind::Straight { left, right }),
            SavedPiece::StrongholdPrisonHall(door) => door.piece(StrongholdKind::PrisonHall),
            SavedPiece::StrongholdLeftTurn(door) => door.piece(StrongholdKind::LeftTurn),
            SavedPiece::StrongholdRightTurn(door) => door.piece(StrongholdKind::RightTurn),
            SavedPiece::StrongholdRoomCrossing {
                header,
                entry_door,
                variant,
            } => DoorTag { header, entry_door }.piece(StrongholdKind::RoomCrossing { variant }),
            SavedPiece::StrongholdStraightStairsDown(door) => {
                door.piece(StrongholdKind::StraightStairsDown)
            }
            SavedPiece::StrongholdFiveCrossing {
                header,
                entry_door,
                left_low,
                left_high,
                right_low,
                right_high,
            } => DoorTag { header, entry_door }.piece(StrongholdKind::FiveCrossing {
                left_low,
                left_high,
                right_low,
                right_high,
            }),
            SavedPiece::StrongholdChestCorridor {
                header, entry_door, ..
            } => DoorTag { header, entry_door }.piece(StrongholdKind::ChestCorridor),
            SavedPiece::StrongholdLibrary {
                header,
                entry_door,
                tall,
            } => DoorTag { header, entry_door }.piece(StrongholdKind::Library { tall }),
            SavedPiece::StrongholdPortalRoom {
                header, entry_door, ..
            } => DoorTag { header, entry_door }.piece(StrongholdKind::PortalRoom),
            SavedPiece::StrongholdFillerCorridor {
                header,
                entry_door,
                steps,
            } => DoorTag { header, entry_door }.piece(StrongholdKind::FillerCorridor { steps }),
        }
    }
}

fn facing<E: serde::de::Error>(value: i32, what: &str) -> Result<Orientation, E> {
    Orientation::from_data_2d(value).ok_or_else(|| E::custom(format!("{what} without a facing")))
}
