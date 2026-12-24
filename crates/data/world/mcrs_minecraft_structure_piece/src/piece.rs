use mcrs_minecraft_core::{HeightmapName, Mirror, Rotation, mirror, rotation};
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_dispatch::{MapFormDeserializer, SeqFormDeserializer};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt_serde::{nbt_byte_array, nbt_int_array};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    Rigid,
    TerrainMatching,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiquidSettings {
    IgnoreWaterlogging,
    #[default]
    ApplyWaterlogging,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Junction {
    pub source_x: i32,
    pub source_ground_y: i32,
    pub source_z: i32,
    #[serde(default)]
    pub delta_y: i32,
    #[serde(rename = "dest_proj")]
    pub dest_projection: Projection,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortalProperties {
    pub cold: bool,
    pub mossiness: f32,
    pub air_pocket: bool,
    pub overgrown: bool,
    pub vines: bool,
    pub replace_with_blackstone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortalPlacement {
    OnLandSurface,
    PartlyBuried,
    OnOceanFloor,
    InMountain,
    Underground,
    InNether,
}

impl PortalPlacement {
    #[must_use]
    pub const fn heightmap(self) -> HeightmapName {
        match self {
            Self::OnOceanFloor => HeightmapName::OceanFloorWg,
            _ => HeightmapName::WorldSurfaceWg,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OceanTemperature {
    Warm,
    Cold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SmallDoor {
    Opening,
    WoodDoor,
    Grates,
    IronDoor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryId(pub ResourceLocationBuf);

impl Serialize for RegistryId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

fn registry_id<'de, D: Deserializer<'de>>(
    deserializer: D,
    key: &'static str,
) -> Result<RegistryId, D::Error> {
    struct Id(&'static str);
    impl serde::de::Visitor<'_> for Id {
        type Value = RegistryId;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "`{}` as a registry id, not an inline value", self.0)
        }

        fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<RegistryId, E> {
            read_registry_id(self.0, text)
        }
    }
    deserializer.deserialize_any(Id(key))
}

fn read_registry_id<E: serde::de::Error>(key: &str, text: &str) -> Result<RegistryId, E> {
    ResourceLocationBuf::read(text)
        .map(RegistryId)
        .map_err(|_| E::custom(format!("`{key}`: `{text}` is not a resource location")))
}

#[derive(Debug, Clone, PartialEq)]
pub enum SavedProcessors {
    Reference(RegistryId),
    Inline(Vec<NbtCompound>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrappedProcessors<P> {
    processors: P,
}

impl Serialize for SavedProcessors {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Reference(id) => id.serialize(serializer),
            Self::Inline(processors) => WrappedProcessors { processors }.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for SavedProcessors {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Processors(bool);
        impl<'de> serde::de::Visitor<'de> for Processors {
            type Value = SavedProcessors;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("`processors` as a registry id, a compound with the list `processors` or a list")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<SavedProcessors, E> {
                read_registry_id("processors", text).map(SavedProcessors::Reference)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<SavedProcessors, A::Error> {
                let processors: Vec<NbtCompound> =
                    Deserialize::deserialize(SeqFormDeserializer::new(seq, self.0))?;
                Ok(SavedProcessors::Inline(processors))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<SavedProcessors, A::Error> {
                let wrapped: WrappedProcessors<Vec<NbtCompound>> =
                    Deserialize::deserialize(MapFormDeserializer::new(map, self.0))?;
                Ok(SavedProcessors::Inline(wrapped.processors))
            }
        }
        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(Processors(human_readable))
    }
}

fn feature_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<RegistryId, D::Error> {
    registry_id(deserializer, "feature")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSingleElement {
    pub location: ResourceLocationBuf,
    pub processors: SavedProcessors,
    pub projection: Projection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_liquid_settings: Option<LiquidSettings>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "element_type", deny_unknown_fields)]
pub enum SavedPoolElement {
    #[serde(rename = "minecraft:single_pool_element")]
    Single(SavedSingleElement),
    #[serde(rename = "minecraft:legacy_single_pool_element")]
    LegacySingle(SavedSingleElement),
    #[serde(rename = "minecraft:list_pool_element")]
    List {
        elements: Vec<SavedPoolElement>,
        projection: Projection,
    },
    #[serde(rename = "minecraft:feature_pool_element")]
    Feature {
        #[serde(deserialize_with = "feature_id")]
        feature: RegistryId,
        projection: Projection,
    },
    #[serde(rename = "minecraft:empty_pool_element")]
    Empty {},
}

fn serialize_byte<S: Serializer>(value: &u8, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_i8(i8::try_from(*value).unwrap_or(0))
}

fn deserialize_direction<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    struct Direction;
    impl serde::de::Visitor<'_> for Direction {
        type Value = u8;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a number")
        }

        fn visit_i64<E>(self, value: i64) -> Result<u8, E> {
            Ok(u8::try_from((value % 4).abs()).unwrap_or(0))
        }

        fn visit_u64<E>(self, value: u64) -> Result<u8, E> {
            Ok(u8::try_from(value % 4).unwrap_or(0))
        }

        fn visit_f64<E>(self, value: f64) -> Result<u8, E> {
            Ok(((value as i64) % 4).unsigned_abs() as u8)
        }
    }
    deserializer.deserialize_any(Direction)
}

#[data_value(registry = crate::structure_piece_keys::StructurePieceType, key = "id")]
#[derive(Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum SavedPiece {
    Jigsaw {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "PosX")]
        pos_x: i32,
        #[serde(rename = "PosY")]
        pos_y: i32,
        #[serde(rename = "PosZ")]
        pos_z: i32,
        ground_level_delta: i32,
        pool_element: SavedPoolElement,
        #[serde(
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(default)]
        junctions: Vec<Junction>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquid_settings: Option<LiquidSettings>,
    },
    #[data_value(Tedp)]
    DesertPyramid {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Width", default)]
        width: i32,
        #[serde(rename = "Height", default)]
        height: i32,
        #[serde(rename = "Depth", default)]
        depth: i32,
        #[serde(rename = "HPos", default)]
        height_position: i32,
        #[serde(rename = "hasPlacedChest0", default)]
        has_placed_chest_0: bool,
        #[serde(rename = "hasPlacedChest1", default)]
        has_placed_chest_1: bool,
        #[serde(rename = "hasPlacedChest2", default)]
        has_placed_chest_2: bool,
        #[serde(rename = "hasPlacedChest3", default)]
        has_placed_chest_3: bool,
    },
    #[data_value(Tejp)]
    JungleTemple {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Width", default)]
        width: i32,
        #[serde(rename = "Height", default)]
        height: i32,
        #[serde(rename = "Depth", default)]
        depth: i32,
        #[serde(rename = "HPos", default)]
        height_position: i32,
        #[serde(rename = "placedMainChest", default)]
        placed_main_chest: bool,
        #[serde(rename = "placedHiddenChest", default)]
        placed_hidden_chest: bool,
        #[serde(rename = "placedTrap1", default)]
        placed_trap_1: bool,
        #[serde(rename = "placedTrap2", default)]
        placed_trap_2: bool,
    },
    #[data_value(Tesh)]
    SwampHut {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Width", default)]
        width: i32,
        #[serde(rename = "Height", default)]
        height: i32,
        #[serde(rename = "Depth", default)]
        depth: i32,
        #[serde(rename = "HPos", default)]
        height_position: i32,
        #[serde(rename = "Witch", default)]
        witch: bool,
        #[serde(rename = "Cat", default)]
        cat: bool,
    },
    #[data_value(Btp)]
    BuriedTreasure {
        #[serde(rename = "BB", serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        #[serde(rename = "O", default)]
        orientation: i32,
        #[serde(rename = "GD", default)]
        gen_depth: i32,
    },
    #[data_value(Nestart)]
    FortressStart(GridTag),
    #[data_value(Omcr)]
    OceanMonumentCore(GridTag),
    #[data_value(Omdxr)]
    OceanMonumentDoubleX(GridTag),
    #[data_value(Omdxyr)]
    OceanMonumentDoubleXY(GridTag),
    #[data_value(Omdyr)]
    OceanMonumentDoubleY(GridTag),
    #[data_value(Omdyzr)]
    OceanMonumentDoubleYZ(GridTag),
    #[data_value(Omdzr)]
    OceanMonumentDoubleZ(GridTag),
    #[data_value(Omentry)]
    OceanMonumentEntry(GridTag),
    #[data_value(Ompenthouse)]
    OceanMonumentPenthouse(GridTag),
    #[data_value(Omsimple)]
    OceanMonumentSimple(GridTag),
    #[data_value(Omsimplet)]
    OceanMonumentSimpleTop(GridTag),
    #[data_value(Omwr)]
    OceanMonumentWing(GridTag),
    Shipwreck {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(rename = "isBeached", default)]
        is_beached: bool,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(default)]
        height_adjusted: bool,
    },
    #[data_value(Nebcr)]
    FortressBridgeCrossing(GridTag),
    #[data_value(Nebef)]
    FortressBridgeEndFiller {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Seed", default)]
        seed: i32,
    },
    #[data_value(Nebs)]
    FortressBridgeStraight(GridTag),
    #[data_value(Neccs)]
    FortressCorridorStairs(GridTag),
    #[data_value(Nectb)]
    FortressCorridorBalcony(GridTag),
    #[data_value(Nece)]
    FortressCastleEntrance(GridTag),
    #[data_value(Nescsc)]
    FortressSmallCorridorCrossing(GridTag),
    #[data_value(Nesclt)]
    FortressSmallCorridorLeftTurn {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Chest", default)]
        chest: bool,
    },
    #[data_value(Nesc)]
    FortressSmallCorridor(GridTag),
    #[data_value(Nescrt)]
    FortressSmallCorridorRightTurn {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Chest", default)]
        chest: bool,
    },
    #[data_value(Necsr)]
    FortressStalkRoom(GridTag),
    #[data_value(Nemt)]
    FortressMonsterThrone {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "Mob", default)]
        mob: bool,
    },
    #[data_value(Nerc)]
    FortressRoomCrossing(GridTag),
    #[data_value(Nesr)]
    FortressStairsRoom(GridTag),
    #[data_value(Orp)]
    OceanRuin {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(rename = "Integrity", default)]
        integrity: f32,
        #[serde(rename = "BiomeType", with = "biome_type")]
        biome_temp: OceanTemperature,
        #[serde(rename = "IsLarge", default)]
        large: bool,
    },
    #[data_value(Rupo)]
    RuinedPortal {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        pos_x: i32,
        #[serde(rename = "TPY", default)]
        pos_y: i32,
        #[serde(rename = "TPZ", default)]
        pos_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rotation",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(
            rename = "Mirror",
            serialize_with = "mirror::serialize_legacy",
            deserialize_with = "mirror::deserialize_legacy"
        )]
        mirror: Mirror,
        #[serde(rename = "VerticalPlacement")]
        placement: PortalPlacement,
        #[serde(rename = "Properties")]
        properties: PortalProperties,
    },
    #[data_value(Omb)]
    OceanMonumentBuilding(MonumentBuildingTag),
    #[data_value(Msroom)]
    MineshaftRoom {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "MST", default)]
        mineshaft_type: i32,
        #[serde(rename = "Entrances", default, serialize_with = "nbt_int_arrays")]
        entrances: Vec<[i32; 6]>,
    },
    #[data_value(Mscorridor)]
    MineshaftCorridor {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "MST", default)]
        mineshaft_type: i32,
        #[serde(rename = "hr", default)]
        has_rails: bool,
        #[serde(rename = "sc", default)]
        spider_corridor: bool,
        #[serde(rename = "hps", default)]
        has_placed_spider: bool,
        #[serde(rename = "Num", default)]
        num_sections: i32,
    },
    #[data_value(Mscrossing)]
    MineshaftCrossing {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "MST", default)]
        mineshaft_type: i32,
        #[serde(rename = "tf", default)]
        two_floored: bool,
        #[serde(
            rename = "D",
            default,
            serialize_with = "serialize_byte",
            deserialize_with = "deserialize_direction"
        )]
        direction: u8,
    },
    #[data_value(Msstairs)]
    MineshaftStairs {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "MST", default)]
        mineshaft_type: i32,
    },
    #[data_value(Iglu)]
    Igloo {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
    },
    #[data_value(Nefos)]
    NetherFossil {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
    },
    #[data_value(Ecp)]
    EndCity {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(rename = "OW", default)]
        overwrite: bool,
    },
    #[data_value(Shstart)]
    StrongholdStart(StairsDownTag),
    #[data_value(Shsd)]
    StrongholdStairsDown(StairsDownTag),
    #[data_value(Shs)]
    StrongholdStraight {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Left", default)]
        left: bool,
        #[serde(rename = "Right", default)]
        right: bool,
    },
    #[data_value(Shph)]
    StrongholdPrisonHall(DoorTag),
    #[data_value(Shlt)]
    StrongholdLeftTurn(DoorTag),
    #[data_value(Shrt)]
    StrongholdRightTurn(DoorTag),
    #[data_value(Shrc)]
    StrongholdRoomCrossing {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Type", default)]
        variant: i32,
    },
    #[data_value(Shssd)]
    StrongholdStraightStairsDown(DoorTag),
    #[data_value(Sh5c)]
    StrongholdFiveCrossing {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "leftLow", default)]
        left_low: bool,
        #[serde(rename = "leftHigh", default)]
        left_high: bool,
        #[serde(rename = "rightLow", default)]
        right_low: bool,
        #[serde(rename = "rightHigh", default)]
        right_high: bool,
    },
    #[data_value(Shcc)]
    StrongholdChestCorridor {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Chest", default)]
        chest: bool,
    },
    #[data_value(Shli)]
    StrongholdLibrary {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Tall", default)]
        tall: bool,
    },
    #[data_value(Shpr)]
    StrongholdPortalRoom {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Mob", default)]
        mob: bool,
    },
    #[data_value(Shfc)]
    StrongholdFillerCorridor {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "EntryDoor")]
        entry_door: SmallDoor,
        #[serde(rename = "Steps", default)]
        steps: i32,
    },
    #[data_value(Wmp)]
    WoodlandMansion {
        #[serde(flatten)]
        header: GridTag,
        #[serde(rename = "TPX", default)]
        template_x: i32,
        #[serde(rename = "TPY", default)]
        template_y: i32,
        #[serde(rename = "TPZ", default)]
        template_z: i32,
        #[serde(rename = "Template", default)]
        template: String,
        #[serde(
            rename = "Rot",
            serialize_with = "rotation::serialize_legacy",
            deserialize_with = "rotation::deserialize_legacy"
        )]
        rotation: Rotation,
        #[serde(
            rename = "Mi",
            serialize_with = "mirror::serialize_legacy",
            deserialize_with = "mirror::deserialize_legacy"
        )]
        mirror: Mirror,
    },
}

mod biome_type {
    use super::*;

    pub fn serialize<S: Serializer>(
        temp: &OceanTemperature,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match temp {
            OceanTemperature::Warm => "WARM",
            OceanTemperature::Cold => "COLD",
        })
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<OceanTemperature, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "WARM" => Ok(OceanTemperature::Warm),
            "COLD" => Ok(OceanTemperature::Cold),
            name => Err(D::Error::custom(format!("No value with id: {name}"))),
        }
    }
}

struct IntArray<'a>(&'a [i32; 6]);

impl Serialize for IntArray<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        nbt_int_array(self.0, serializer)
    }
}

fn nbt_int_arrays<S: Serializer>(boxes: &[[i32; 6]], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(boxes.iter().map(IntArray))
}

#[data_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoorTag {
    #[serde(flatten)]
    pub header: GridTag,
    #[serde(rename = "EntryDoor")]
    pub entry_door: SmallDoor,
}

#[data_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StairsDownTag {
    #[serde(flatten)]
    pub header: GridTag,
    #[serde(rename = "EntryDoor")]
    pub entry_door: SmallDoor,
    #[serde(rename = "Source", default)]
    pub source: bool,
}

#[data_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonumentBuildingTag {
    #[serde(flatten)]
    pub header: GridTag,
    #[serde(rename = "mcrs:rooms", default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<MonumentRoomTag>,
    #[serde(
        rename = "mcrs:children",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub children: Vec<MonumentChildTag>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonumentRoomTag {
    pub index: i32,
    #[serde(serialize_with = "nbt_byte_array")]
    pub openings: [i8; 6],
    #[serde(serialize_with = "nbt_int_array")]
    pub connections: [i32; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MonumentChildTag {
    Entry {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    Core {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    DoubleX {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    #[serde(rename = "double_xy")]
    DoubleXY {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    DoubleY {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    #[serde(rename = "double_yz")]
    DoubleYZ {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    DoubleZ {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    Simple {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
        design: i32,
    },
    SimpleTop {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        room: i32,
    },
    Wing {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
        design: i32,
    },
    Penthouse {
        #[serde(serialize_with = "nbt_int_array")]
        bounds: [i32; 6],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridTag {
    #[serde(rename = "BB", serialize_with = "nbt_int_array")]
    pub bounds: [i32; 6],
    #[serde(rename = "O", default)]
    pub orientation: i32,
    #[serde(rename = "GD", default)]
    pub gen_depth: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_nbt::nbt_tag::NbtTag;

    fn piece(id: &str, keys: Vec<(&str, NbtTag)>) -> NbtCompound {
        let mut piece = NbtCompound::new();
        piece.put_string("id", id.to_owned());
        piece.put("BB", NbtTag::IntArray(vec![0, 1, 2, 3, 4, 5]));
        for (key, value) in keys {
            piece.put(key, value);
        }
        piece
    }

    fn read(piece: NbtCompound) -> SavedPiece {
        mcrs_minecraft_nbt_serde::from_tag(NbtTag::Compound(piece)).unwrap()
    }

    fn written(piece: &SavedPiece) -> NbtCompound {
        let mut bytes = Vec::new();
        mcrs_minecraft_nbt_serde::to_bytes(piece, &mut bytes).unwrap();
        mcrs_minecraft_nbt_serde::from_bytes(std::io::Cursor::new(&bytes[..])).unwrap()
    }

    #[test]
    fn a_crossing_direction_of_any_number_type_reads_modulo_four_and_writes_a_byte() {
        for (tag, expected) in [
            (NbtTag::Int(5), 1),
            (NbtTag::Int(-6), 2),
            (NbtTag::Long(7), 3),
            (NbtTag::Byte(2), 2),
            (NbtTag::Short(-4), 0),
        ] {
            let saved = read(piece("minecraft:mscrossing", vec![("D", tag)]));
            let SavedPiece::MineshaftCrossing { direction, .. } = &saved else {
                panic!("{saved:?}");
            };
            assert_eq!(*direction, expected);
            assert_eq!(
                written(&saved).get("D"),
                Some(&NbtTag::Byte(expected as i8))
            );
        }
    }

    #[test]
    fn a_ruined_portal_without_a_template_position_reads_zero_and_writes_every_key() {
        let mut properties = NbtCompound::new();
        for key in [
            "cold",
            "air_pocket",
            "overgrown",
            "vines",
            "replace_with_blackstone",
        ] {
            properties.put_byte(key, 0);
        }
        properties.put("mossiness", NbtTag::Float(0.5));
        let saved = read(piece(
            "minecraft:rupo",
            vec![
                ("Rotation", NbtTag::String("NONE".into())),
                ("Mirror", NbtTag::String("NONE".into())),
                (
                    "VerticalPlacement",
                    NbtTag::String("on_land_surface".into()),
                ),
                ("Properties", NbtTag::Compound(properties)),
            ],
        ));
        let out = written(&saved);
        for key in ["TPX", "TPY", "TPZ"] {
            assert_eq!(out.get(key), Some(&NbtTag::Int(0)), "{key}");
        }
        assert_eq!(out.get("Template"), Some(&NbtTag::String(String::new())));
    }

    fn jigsaw(element: NbtCompound) -> NbtCompound {
        piece(
            "minecraft:jigsaw",
            vec![
                ("PosX", NbtTag::Int(0)),
                ("PosY", NbtTag::Int(0)),
                ("PosZ", NbtTag::Int(0)),
                ("ground_level_delta", NbtTag::Int(1)),
                ("rotation", NbtTag::String("NONE".into())),
                ("pool_element", NbtTag::Compound(element)),
            ],
        )
    }

    #[test]
    fn a_saved_processor_list_round_trips_as_an_id_or_a_wrapped_inline_list() {
        let mut processor = NbtCompound::new();
        processor.put_string("processor_type", "minecraft:gravity".to_owned());
        processor.put_string("heightmap", "WORLD_SURFACE_WG".to_owned());
        processor.put_int("offset", -1);
        let entries = vec![NbtTag::Compound(processor)];
        let mut wrapped = NbtCompound::new();
        wrapped.put_list("processors", entries.clone());
        let mut empty = NbtCompound::new();
        empty.put_list("processors", vec![]);
        for (saved, expected) in [
            (
                NbtTag::String("minecraft:mossify_10_percent".into()),
                NbtTag::String("minecraft:mossify_10_percent".into()),
            ),
            (
                NbtTag::Compound(wrapped.clone()),
                NbtTag::Compound(wrapped.clone()),
            ),
            (NbtTag::List(entries), NbtTag::Compound(wrapped.clone())),
            (NbtTag::List(vec![]), NbtTag::Compound(empty)),
        ] {
            let mut element = NbtCompound::new();
            element.put_string(
                "element_type",
                "minecraft:legacy_single_pool_element".to_owned(),
            );
            element.put_string("location", "minecraft:a".to_owned());
            element.put_string("projection", "rigid".to_owned());
            element.put("processors", saved.clone());
            let out = written(&read(jigsaw(element)));
            let Some(NbtTag::Compound(element)) = out.get("pool_element") else {
                panic!("{out:?}");
            };
            assert_eq!(element.get("processors"), Some(&expected), "{saved:?}");
        }
    }

    #[test]
    fn compound_without_its_list_fails_the_load_naming_the_key() {
        let element = |key: &str, element_type: &str| {
            let mut element = NbtCompound::new();
            element.put_string("element_type", element_type.to_owned());
            element.put_string("projection", "rigid".to_owned());
            if key == "processors" {
                element.put_string("location", "minecraft:a".to_owned());
            }
            element.put_component(key, NbtCompound::new());
            element
        };
        for (key, element_type) in [
            ("processors", "minecraft:single_pool_element"),
            ("feature", "minecraft:feature_pool_element"),
        ] {
            let error = mcrs_minecraft_nbt_serde::from_tag::<SavedPiece>(NbtTag::Compound(jigsaw(
                element(key, element_type),
            )))
            .unwrap_err();
            assert!(error.to_string().contains(key), "{error}");
        }
    }
}
