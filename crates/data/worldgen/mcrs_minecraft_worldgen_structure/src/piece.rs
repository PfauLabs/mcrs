use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
pub use mcrs_minecraft_structure_piece::piece::SavedPiece;

use glam::IVec3;
use mcrs_minecraft_core::{Direction, Mirror, Rotation};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_voxel::{BlockPos, BoundingBox, ColumnPos};

use crate::TerrainAdaptation;
use crate::frozen::{ElementId, FrozenStructures, StructureId, TemplateId};
use crate::orient::{Boxed, Orientation, union_of};
use crate::piece_box::PieceBox;
use mcrs_minecraft_structure_piece::piece::{
    Junction, OceanTemperature, PortalPlacement, PortalProperties, SmallDoor,
};

pub const TERRAIN_MARGIN: i32 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JigsawPiece {
    pub element: ElementId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: PieceBox,
    pub projection: Projection,
    pub ground_level_delta: i32,
    pub junctions: Vec<Junction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesertPyramidPiece {
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub height_position: i32,
}

impl DesertPyramidPiece {
    pub const WIDTH: i32 = 21;
    pub const HEIGHT: i32 = 15;
    pub const DEPTH: i32 = 21;
    pub const LAYOUT_FLOOR: i32 = 64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JungleTemplePiece {
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub height_position: i32,
}

impl JungleTemplePiece {
    pub const WIDTH: i32 = 12;
    pub const HEIGHT: i32 = 10;
    pub const DEPTH: i32 = 15;
    pub const LAYOUT_FLOOR: i32 = 64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwampHutPiece {
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub height_position: i32,
}

impl SwampHutPiece {
    pub const WIDTH: i32 = 7;
    pub const HEIGHT: i32 = 7;
    pub const DEPTH: i32 = 9;
    pub const LAYOUT_FLOOR: i32 = 64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuriedTreasurePiece {
    pub bounds: PieceBox,
}

impl BuriedTreasurePiece {
    pub const LAYOUT_Y: i32 = 90;
    pub const CHUNK_OFFSET: i32 = 9;

    pub fn in_chunk(chunk: ColumnPos) -> Self {
        let corner = chunk.min_block(Self::LAYOUT_Y);
        let offset = BlockPos::new(
            corner.x + Self::CHUNK_OFFSET,
            corner.y,
            corner.z + Self::CHUNK_OFFSET,
        );
        BuriedTreasurePiece {
            bounds: PieceBox::new(BoundingBox::from_corners(offset, offset)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortressKind {
    BridgeCrossing,
    BridgeEndFiller { seed: i32 },
    BridgeStraight,
    CorridorStairs,
    CorridorBalcony,
    CastleEntrance,
    SmallCorridorCrossing,
    SmallCorridorLeftTurn { chest: bool },
    SmallCorridor,
    SmallCorridorRightTurn { chest: bool },
    StalkRoom,
    MonsterThrone,
    RoomCrossing,
    StairsRoom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MineshaftKind {
    Room {
        entrances: Vec<PieceBox>,
    },
    Corridor {
        has_rails: bool,
        spider_corridor: bool,
        num_sections: i32,
        spawner_host: Option<ColumnPos>,
    },
    Crossing {
        two_floored: bool,
    },
    Stairs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MineshaftPiece {
    pub kind: MineshaftKind,
    pub bounds: PieceBox,
    pub direction: Option<Orientation>,
    pub gen_depth: i32,
}

impl MineshaftPiece {
    pub fn orientation(&self) -> Option<Orientation> {
        match self.kind {
            MineshaftKind::Corridor { .. } | MineshaftKind::Stairs => self.direction,
            MineshaftKind::Room { .. } | MineshaftKind::Crossing { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FortressPiece {
    pub kind: FortressKind,
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub gen_depth: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShipwreckPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub is_beached: bool,
    pub bounds: PieceBox,
    pub height: i32,
}

impl ShipwreckPiece {
    pub const LAYOUT_FLOOR: i32 = 90;
    pub const PIVOT: IVec3 = IVec3::new(4, 0, 15);

    pub fn placed_position(&self) -> IVec3 {
        IVec3::new(self.position.x, self.height, self.position.z)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OceanRuinPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: PieceBox,
    pub integrity: f32,
    pub biome_temp: OceanTemperature,
    pub large: bool,
    pub floor_y: i32,
}

impl OceanRuinPiece {
    pub const LAYOUT_FLOOR: i32 = 90;
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuinedPortalPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub bounds: PieceBox,
    pub placement: PortalPlacement,
    pub properties: PortalProperties,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonumentRoom {
    pub index: i32,
    pub has_opening: [bool; 6],
    pub connections: [Option<u8>; 6],
}

impl MonumentRoom {
    pub const GRID_FLOOR: i32 = 25;
    pub const LEFT_WING: i32 = 1001;
    pub const RIGHT_WING: i32 = 1002;
    pub const ROOF: i32 = 1003;

    pub fn is_special(&self) -> bool {
        self.index >= 75
    }

    pub fn connection(&self, direction: Direction) -> Option<usize> {
        face(&self.connections, direction).map(usize::from)
    }

    pub fn set_connection(&mut self, direction: Direction, room: u8) {
        *face_mut(&mut self.connections, direction) = Some(room);
    }

    pub fn opens(&self, direction: Direction) -> bool {
        face(&self.has_opening, direction)
    }

    pub fn set_opening(&mut self, direction: Direction, open: bool) {
        *face_mut(&mut self.has_opening, direction) = open;
    }
}

fn face<T: Copy>(faces: &[T; 6], direction: Direction) -> T {
    let [down, up, north, south, west, east] = *faces;
    match direction {
        Direction::Down => down,
        Direction::Up => up,
        Direction::North => north,
        Direction::South => south,
        Direction::West => west,
        Direction::East => east,
    }
}

fn face_mut<T>(faces: &mut [T; 6], direction: Direction) -> &mut T {
    let [down, up, north, south, west, east] = faces;
    match direction {
        Direction::Down => down,
        Direction::Up => up,
        Direction::North => north,
        Direction::South => south,
        Direction::West => west,
        Direction::East => east,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonumentRoomKind {
    Entry { room: u8 },
    Core { room: u8 },
    DoubleX { room: u8 },
    DoubleXY { room: u8 },
    DoubleY { room: u8 },
    DoubleYZ { room: u8 },
    DoubleZ { room: u8 },
    Simple { room: u8, main_design: i32 },
    SimpleTop { room: u8 },
    Wing { main_design: i32 },
    Penthouse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonumentChild {
    pub kind: MonumentRoomKind,
    pub bounds: PieceBox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OceanMonumentPiece {
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub rooms: Vec<MonumentRoom>,
    pub children: Vec<MonumentChild>,
}

impl OceanMonumentPiece {
    pub const WIDTH: i32 = 58;
    pub const HEIGHT: i32 = 23;
    pub const DEPTH: i32 = 58;
    pub const FLOOR: i32 = 39;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IglooPiece {
    pub template: IglooTemplate,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: PieceBox,
    pub height: i32,
}

impl IglooPiece {
    pub fn placed_position(&self) -> IVec3 {
        IVec3::new(self.position.x, self.height, self.position.z)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetherFossilPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: PieceBox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndCityPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub overwrite: bool,
    pub bounds: PieceBox,
    pub gen_depth: i32,
}

pub const END_CITY_TEMPLATE_PREFIX: &str = "end_city/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrongholdKind {
    Start,
    StairsDown,
    Straight {
        left: bool,
        right: bool,
    },
    PrisonHall,
    LeftTurn,
    RightTurn,
    RoomCrossing {
        variant: i32,
    },
    StraightStairsDown,
    FiveCrossing {
        left_low: bool,
        left_high: bool,
        right_low: bool,
        right_high: bool,
    },
    ChestCorridor,
    Library {
        tall: bool,
    },
    PortalRoom,
    FillerCorridor {
        steps: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrongholdPiece {
    pub kind: StrongholdKind,
    pub entry_door: SmallDoor,
    pub bounds: PieceBox,
    pub orientation: Orientation,
    pub gen_depth: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WoodlandMansionPiece {
    pub template: TemplateId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub bounds: PieceBox,
}

impl WoodlandMansionPiece {
    pub const TEMPLATE_PREFIX: &'static str = "woodland_mansion/";
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Jigsaw(JigsawPiece),
    DesertPyramid(DesertPyramidPiece),
    JungleTemple(JungleTemplePiece),
    SwampHut(SwampHutPiece),
    BuriedTreasure(BuriedTreasurePiece),
    Fortress(FortressPiece),
    Shipwreck(ShipwreckPiece),
    OceanRuin(OceanRuinPiece),
    RuinedPortal(RuinedPortalPiece),
    OceanMonument(OceanMonumentPiece),
    Mineshaft(MineshaftPiece),
    Igloo(IglooPiece),
    NetherFossil(NetherFossilPiece),
    EndCity(EndCityPiece),
    Stronghold(StrongholdPiece),
    WoodlandMansion(WoodlandMansionPiece),
}

impl Piece {
    pub fn bounds(&self) -> PieceBox {
        match self {
            Piece::Jigsaw(piece) => piece.bounds,
            Piece::DesertPyramid(piece) => piece.bounds,
            Piece::JungleTemple(piece) => piece.bounds,
            Piece::SwampHut(piece) => piece.bounds,
            Piece::BuriedTreasure(piece) => piece.bounds,
            Piece::Fortress(piece) => piece.bounds,
            Piece::Shipwreck(piece) => piece.bounds,
            Piece::OceanRuin(piece) => piece.bounds,
            Piece::RuinedPortal(piece) => piece.bounds,
            Piece::OceanMonument(piece) => piece.bounds,
            Piece::Mineshaft(piece) => piece.bounds,
            Piece::Igloo(piece) => piece.bounds,
            Piece::NetherFossil(piece) => piece.bounds,
            Piece::Stronghold(piece) => piece.bounds,
            Piece::EndCity(piece) => piece.bounds,
            Piece::WoodlandMansion(piece) => piece.bounds,
        }
    }

    pub fn move_by(&mut self, delta: IVec3) {
        match self {
            Piece::Jigsaw(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
            }
            Piece::DesertPyramid(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::JungleTemple(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::SwampHut(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::BuriedTreasure(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::Fortress(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::Shipwreck(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
                piece.height += delta.y;
            }
            Piece::OceanRuin(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
                piece.floor_y += delta.y;
            }
            Piece::RuinedPortal(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
            }
            Piece::OceanMonument(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                for child in &mut piece.children {
                    child.bounds = child.bounds.moved(delta);
                }
            }
            Piece::Mineshaft(piece) => Boxed::move_by(piece, delta),
            Piece::Igloo(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
                piece.height += delta.y;
            }
            Piece::NetherFossil(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
            }
            Piece::Stronghold(piece) => piece.bounds = piece.bounds.moved(delta),
            Piece::EndCity(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
            }
            Piece::WoodlandMansion(piece) => {
                piece.bounds = piece.bounds.moved(delta);
                piece.position += delta;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub structure: StructureId,
    pub pieces: Vec<Piece>,
    pub bounds: BoundingBox,
}

impl Start {
    pub fn new(
        frozen: &FrozenStructures,
        structure: StructureId,
        pieces: Vec<Piece>,
    ) -> Option<Self> {
        let union = union_of(&pieces)?.block_box();
        let bounds = if frozen.structure(structure)?.adaptation == TerrainAdaptation::None {
            union
        } else {
            union.inflated(TERRAIN_MARGIN)
        };
        Some(Start {
            structure,
            pieces,
            bounds,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IglooTemplate {
    Top,
    Middle,
    Bottom,
}

impl IglooTemplate {
    pub const fn location(self) -> ResourceLocation<'static> {
        match self {
            IglooTemplate::Top => rl!("minecraft:igloo/top"),
            IglooTemplate::Middle => rl!("minecraft:igloo/middle"),
            IglooTemplate::Bottom => rl!("minecraft:igloo/bottom"),
        }
    }

    pub fn from_location(location: &ResourceLocationBuf) -> Option<Self> {
        [Self::Top, Self::Middle, Self::Bottom]
            .into_iter()
            .find(|template| template.location() == *location)
    }

    pub fn id(self, frozen: &FrozenStructures) -> Option<TemplateId> {
        frozen.template_id(self.location())
    }

    pub const fn pivot(self) -> IVec3 {
        match self {
            IglooTemplate::Top => IVec3::new(3, 5, 5),
            IglooTemplate::Middle => IVec3::new(1, 3, 1),
            IglooTemplate::Bottom => IVec3::new(3, 6, 7),
        }
    }

    pub const fn offset(self) -> IVec3 {
        match self {
            IglooTemplate::Top => IVec3::ZERO,
            IglooTemplate::Middle => IVec3::new(2, -3, 4),
            IglooTemplate::Bottom => IVec3::new(0, -3, -2),
        }
    }
}

impl Boxed for Piece {
    fn bounds(&self) -> PieceBox {
        Piece::bounds(self)
    }

    fn move_by(&mut self, delta: IVec3) {
        Piece::move_by(self, delta);
    }
}

impl Boxed for FortressPiece {
    fn bounds(&self) -> PieceBox {
        self.bounds
    }

    fn move_by(&mut self, delta: IVec3) {
        self.bounds = self.bounds.moved(delta);
    }
}

impl Boxed for StrongholdPiece {
    fn bounds(&self) -> PieceBox {
        self.bounds
    }

    fn move_by(&mut self, delta: IVec3) {
        self.bounds = self.bounds.moved(delta);
    }
}

impl Boxed for MineshaftPiece {
    fn bounds(&self) -> PieceBox {
        self.bounds
    }

    fn move_by(&mut self, delta: IVec3) {
        self.bounds = self.bounds.moved(delta);
        if let MineshaftKind::Room { entrances } = &mut self.kind {
            for entrance in entrances {
                *entrance = entrance.moved(delta);
            }
        }
    }
}
