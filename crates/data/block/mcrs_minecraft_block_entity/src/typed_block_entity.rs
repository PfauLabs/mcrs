use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_codec::is_default;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_game_registries::banner_pattern::BannerPattern;
use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_nbt::CompoundRef;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt_serde::{from_compound, from_tag, nbt_flag, nbt_int_array};
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_value_provider::Weighted;
use mcrs_voxel::BlockPos;

use serde::{Deserialize, Deserializer, Serialize};

use crate::client_data::CAMPFIRE_SLOTS;
use crate::{
    BeeOccupant, ContainerData, EMPTY_LABEL, EndGatewayData, FurnaceData, HopperData, Joint,
    SavedItem, SignText, Text, VaultConfig,
};

const EMPTY_TEMPLATE_POOL: ResourceLocation<'static> = rl!("minecraft:empty");

fn empty_id() -> String {
    EMPTY_LABEL.to_string()
}

fn empty_pool() -> String {
    EMPTY_TEMPLATE_POOL.to_string()
}

fn air_id() -> String {
    Block::Air.as_static_str().to_owned()
}

#[data_value(registry = mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType, key = "id", only)]
#[derive(Clone, Debug, PartialEq)]
pub enum TypedBlockEntity {
    Beehive {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        bees: Vec<BeeOccupant>,
    },
    Chest(ContainerData),
    TrappedChest(ContainerData),
    EnderChest {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Barrel(ContainerData),
    Dispenser(ContainerData),
    Hopper(HopperData),
    Furnace(FurnaceData),
    BlastFurnace(FurnaceData),
    Smoker(FurnaceData),
    BrewingStand {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "BrewTime", default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        brew_time: i32,
        #[serde(default = "brew_time_total")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        total_brew_time: i32,
        #[serde(rename = "Items", default)]
        items: Vec<NbtCompound>,
        #[serde(rename = "Fuel", default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        fuel: i32,
        #[serde(default = "fuel_total")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        total_fuel: i32,
        #[serde(default = "one_f32")]
        speed_multiplier: f32,
        #[serde(
            rename = "CustomName",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        custom_name: Option<Text>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lock: Option<NbtTag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Campfire {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "Items", default)]
        items: Vec<NbtCompound>,
        #[serde(rename = "CookingTimes", default, serialize_with = "nbt_int_array")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        cooking_times: [i32; CAMPFIRE_SLOTS],
        #[serde(
            rename = "CookingTotalTimes",
            default,
            serialize_with = "nbt_int_array"
        )]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        cooking_total_times: [i32; CAMPFIRE_SLOTS],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Comparator {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "OutputSignal", default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        output_signal: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Bell {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    CopperGolemStatue {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Lectern {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "Book", default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "stack_that_decodes")]
        book: Option<SavedItem>,
        #[serde(rename = "Page", default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        page: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Jigsaw {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default = "empty_id")]
        name: String,
        #[serde(default = "empty_id")]
        target: String,
        #[serde(default = "empty_pool")]
        pool: String,
        #[serde(default = "air_id")]
        final_state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        joint: Option<Joint>,
        #[serde(default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        placement_priority: i32,
        #[serde(default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        selection_priority: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    CreakingHeart {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        creaking: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    DecoratedPot {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sherds: Option<NbtCompound>,
        #[serde(rename = "LootTable", default, skip_serializing_if = "Option::is_none")]
        loot_table: Option<String>,
        #[serde(rename = "LootTableSeed", default, skip_serializing_if = "is_default")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        loot_table_seed: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "stack_that_decodes")]
        item: Option<SavedItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    BrushableBlock {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "LootTable", default, skip_serializing_if = "Option::is_none")]
        loot_table: Option<String>,
        #[serde(rename = "LootTableSeed", default, skip_serializing_if = "is_default")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        loot_table_seed: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "stack_that_decodes")]
        item: Option<SavedItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Banner {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        patterns: Vec<BannerLayer>,
        #[serde(
            rename = "CustomName",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        custom_name: Option<Text>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Sign {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default)]
        front_text: SignText,
        #[serde(default)]
        back_text: SignText,
        #[serde(default, deserialize_with = "nbt_flag")]
        is_waxed: bool,
        #[serde(
            default,
            skip_serializing_if = "std::ops::Not::not",
            deserialize_with = "nbt_flag"
        )]
        allow_op_features: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Skull {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<NbtTag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note_block_sound: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custom_name: Option<Text>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    SculkSensor {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        last_vibration_frequency: i32,
        #[serde(default = "fresh_listener")]
        listener: NbtCompound,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    MobSpawner {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(rename = "Delay", default = "spawner_delay")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        delay: i16,
        #[serde(rename = "MinSpawnDelay", default = "spawner_min_spawn_delay")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        min_spawn_delay: i16,
        #[serde(rename = "MaxSpawnDelay", default = "spawner_max_spawn_delay")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        max_spawn_delay: i16,
        #[serde(rename = "SpawnCount", default = "spawner_spawn_count")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        spawn_count: i16,
        #[serde(rename = "MaxNearbyEntities", default = "spawner_max_nearby_entities")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        max_nearby_entities: i16,
        #[serde(
            rename = "RequiredPlayerRange",
            default = "spawner_required_player_range"
        )]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        required_player_range: i16,
        #[serde(rename = "SpawnRange", default = "spawner_spawn_range")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        spawn_range: i16,
        #[serde(rename = "SpawnData", default, skip_serializing_if = "Option::is_none")]
        spawn_data: Option<SpawnData>,
        #[serde(rename = "SpawnPotentials", default)]
        spawn_potentials: Vec<Weighted<SpawnData>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    TrialSpawner {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        normal_config: Option<NbtTag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ominous_config: Option<NbtTag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        target_cooldown_length: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        required_player_range: Option<i32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        registered_players: Vec<Uuid>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        current_mobs: Vec<Uuid>,
        #[serde(default, skip_serializing_if = "is_default")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        cooldown_ends_at: i64,
        #[serde(default, skip_serializing_if = "is_default")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        next_mob_spawns_at: i64,
        #[serde(default, skip_serializing_if = "is_default")]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        total_mobs_spawned: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spawn_data: Option<SpawnData>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ejecting_loot_table: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    Vault {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        x: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        y: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        z: i32,
        #[serde(default)]
        config: VaultConfig,
        #[serde(default)]
        shared_data: NbtCompound,
        #[serde(default)]
        server_data: NbtCompound,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        components: Option<NbtCompound>,
    },
    EndGateway(EndGatewayData),
}

fn stack_that_decodes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SavedItem>, D::Error> {
    let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
    Ok(from_tag(tag).ok())
}

fn one_f32() -> f32 {
    1.0
}

fn brew_time_total() -> i32 {
    400
}

fn fuel_total() -> i32 {
    20
}

pub(crate) fn fresh_listener() -> NbtCompound {
    let mut selector = NbtCompound::new();
    selector.insert("tick", -1_i64);
    let mut listener = NbtCompound::new();
    listener.insert("selector", selector);
    listener.insert("event_delay", 0);
    listener
}

fn spawner_delay() -> i16 {
    20
}

fn spawner_min_spawn_delay() -> i16 {
    200
}

fn spawner_max_spawn_delay() -> i16 {
    800
}

fn spawner_spawn_count() -> i16 {
    4
}

fn spawner_max_nearby_entities() -> i16 {
    6
}

fn spawner_required_player_range() -> i16 {
    16
}

fn spawner_spawn_range() -> i16 {
    4
}

impl TypedBlockEntity {
    pub fn kind_of(id: &str) -> Option<BlockEntityType> {
        BlockEntityType::read(id).filter(|kind| Self::KINDS.contains(kind))
    }

    pub fn position(&self) -> BlockPos {
        match self {
            TypedBlockEntity::Beehive { x, y, z, .. }
            | TypedBlockEntity::BrewingStand { x, y, z, .. }
            | TypedBlockEntity::Campfire { x, y, z, .. }
            | TypedBlockEntity::Comparator { x, y, z, .. }
            | TypedBlockEntity::Bell { x, y, z, .. }
            | TypedBlockEntity::EnderChest { x, y, z, .. }
            | TypedBlockEntity::CopperGolemStatue { x, y, z, .. }
            | TypedBlockEntity::Lectern { x, y, z, .. }
            | TypedBlockEntity::Jigsaw { x, y, z, .. }
            | TypedBlockEntity::CreakingHeart { x, y, z, .. }
            | TypedBlockEntity::DecoratedPot { x, y, z, .. }
            | TypedBlockEntity::BrushableBlock { x, y, z, .. }
            | TypedBlockEntity::Banner { x, y, z, .. }
            | TypedBlockEntity::Sign { x, y, z, .. }
            | TypedBlockEntity::Skull { x, y, z, .. }
            | TypedBlockEntity::SculkSensor { x, y, z, .. }
            | TypedBlockEntity::MobSpawner { x, y, z, .. }
            | TypedBlockEntity::TrialSpawner { x, y, z, .. }
            | TypedBlockEntity::Vault { x, y, z, .. } => BlockPos::new(*x, *y, *z),
            TypedBlockEntity::Chest(c)
            | TypedBlockEntity::TrappedChest(c)
            | TypedBlockEntity::Barrel(c)
            | TypedBlockEntity::Dispenser(c) => BlockPos::new(c.x, c.y, c.z),
            TypedBlockEntity::Hopper(h) => {
                BlockPos::new(h.container.x, h.container.y, h.container.z)
            }
            TypedBlockEntity::Furnace(f)
            | TypedBlockEntity::BlastFurnace(f)
            | TypedBlockEntity::Smoker(f) => BlockPos::new(f.x, f.y, f.z),
            TypedBlockEntity::EndGateway(gateway) => BlockPos::new(gateway.x, gateway.y, gateway.z),
        }
    }

    pub fn from_compound<'a>(
        compound: impl Into<CompoundRef<'a>>,
    ) -> Result<Self, mcrs_minecraft_nbt::Error> {
        from_compound(compound)
    }

    pub fn chest(pos: BlockPos, loot_table: String, loot_table_seed: i64) -> Self {
        TypedBlockEntity::Chest(ContainerData::looted(pos, loot_table, loot_table_seed))
    }

    pub fn mob_spawner(pos: BlockPos, entity_id: &str) -> Self {
        let mut entity = NbtCompound::new();
        entity.insert("id", entity_id.to_owned());
        TypedBlockEntity::MobSpawner {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            delay: spawner_delay(),
            min_spawn_delay: spawner_min_spawn_delay(),
            max_spawn_delay: spawner_max_spawn_delay(),
            spawn_count: spawner_spawn_count(),
            max_nearby_entities: spawner_max_nearby_entities(),
            required_player_range: spawner_required_player_range(),
            spawn_range: spawner_spawn_range(),
            spawn_data: Some(SpawnData {
                entity,
                custom_spawn_rules: None,
                equipment: None,
            }),
            spawn_potentials: Vec::new(),
            components: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BannerLayer {
    pub pattern: Holder<BannerPattern>,
    pub color: DyeColor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnData {
    pub entity: NbtCompound,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_spawn_rules: Option<NbtCompound>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<NbtCompound>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Uuid(#[serde(serialize_with = "nbt_int_array")] pub [i32; 4]);
