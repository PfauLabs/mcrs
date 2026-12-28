use crate::entity_snapshot::EntitySnapshot;
use crate::loot_check::LootChecker;
use bevy_ecs::{
    entity::Entity,
    prelude::{Has, Query, Res, With},
    query::QueryData,
    system::SystemParam,
};
use mcrs_minecraft_block::{block_schema::BlockProperty, definition::Blocks};
use mcrs_minecraft_command::{Lookup, LootCheck, LootDefinition, LootFault};
use mcrs_minecraft_command_argument_vanilla::{ArgumentError, BlockLookup, VanillaArgument};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTargets};
use mcrs_minecraft_command_registry::RegistryLookup;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_channel::SourceMob;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeId, HasWeather};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_entity_motion::entity_dimensions;
use mcrs_minecraft_engine_entity_motion::{Kinematics, KinematicsItem, Still};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::{EntityIndex, Mob};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_entity_key::{EntityUuid, TileKey};
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;

pub struct VanillaCommands;

impl CommandSet for VanillaCommands {
    type Argument = VanillaArgument;
    type Error = ArgumentError;
    type Lookup = VanillaWorld<'static, 'static>;

    const ROOT_ORDER: &'static [&'static str] = &[
        "attribute",
        "execute",
        "damage",
        "data",
        "difficulty",
        "effect",
        "me",
        "fill",
        "forceload",
        "gamemode",
        "gamerule",
        "kick",
        "kill",
        "list",
        "locate",
        "msg",
        "tell",
        "w",
        "say",
        "summon",
        "teleport",
        "tp",
        "tick",
        "time",
        "weather",
        "banlist",
        "ban",
        "deop",
        "op",
        "pardon",
        "stop",
        "whitelist",
        "environmentattribute",
    ];
}

pub type VanillaContext<'w, 's> = CommandContext<'w, 's, VanillaCommands>;

#[derive(SystemParam)]
pub struct VanillaWorld<'w, 's> {
    targets: Res<'w, CommandTargets>,
    bans: Option<Res<'w, BanList>>,
    registries: Option<Res<'w, CurrentRegistries>>,
    blocks: Option<Res<'w, Blocks>>,
    loot: Option<Res<'w, Baked<BakedLoot>>>,
    dimension_type: Query<'w, 's, &'static DimensionTypeId>,
    snapshots: Query<'w, 's, SnapshotItem>,
    index: Res<'w, EntityIndex>,
    placed: Query<'w, 's, Placed>,
    weather: Option<Res<'w, Weather>>,
    weather_dimensions: Query<'w, 's, (), (With<Dimension>, With<HasWeather>)>,
    clocks: Option<Res<'w, WorldClocks>>,
}

#[derive(QueryData)]
pub(crate) struct Placed {
    pub(crate) transform: &'static Transform,
    pub(crate) on_ground: Option<&'static OnGround>,
}

type SnapshotItem = (
    Entity,
    &'static MotionId,
    (&'static EntityUuid, Kinematics),
    Option<&'static Health>,
    Has<Dying>,
    (Option<&'static CustomName>, Option<&'static Mob>),
    (&'static EntityType, Option<&'static Attributes>, Has<Still>),
);

fn snapshot_size(entity_type: EntityType, attributes: Option<&Attributes>) -> Dimensions {
    entity_dimensions(entity_type, attributes).unwrap_or_else(|| {
        let size = EntitySize::of(entity_type);
        Dimensions::fixed(size.width, size.height).with_eye_height(size.eye_height)
    })
}

fn entity_snapshot<'a>(
    (
        entity,
        id,
        (key, kinematics),
        health,
        dying,
        (custom_name, mob),
        (&entity_type, attributes, still),
    ): (
        Entity,
        &MotionId,
        (&'a EntityUuid, KinematicsItem<'a, 'a>),
        Option<&'a Health>,
        bool,
        (Option<&'a CustomName>, Option<&'a Mob>),
        (&'a EntityType, Option<&'a Attributes>, bool),
    ),
) -> EntitySnapshot<'a> {
    EntitySnapshot {
        entity,
        id: id.0,
        key: *key,
        state: kinematics.state(),
        orientation: kinematics.orientation(),
        health: health.map(Health::state),
        dying,
        entity_type,
        size: snapshot_size(entity_type, attributes),
        still,
        custom_name,
        mob,
    }
}

impl VanillaWorld<'_, '_> {
    pub fn registry_lookup(&self) -> RegistryLookup<'_> {
        RegistryLookup {
            registries: self.registries.as_deref().map(|registries| &**registries),
            blocks: self.blocks.as_deref().map(|blocks| &*blocks.0),
            dimension_type: self.dimension_type.iter().next().map(|id| id.0),
        }
    }

    pub fn snapshots(&self) -> impl Iterator<Item = EntitySnapshot<'_>> {
        let mut views: Vec<EntitySnapshot<'_>> =
            self.snapshots.iter().map(entity_snapshot).collect();
        views.sort_unstable_by_key(|view| (TileKey::at(view.position()), view.id));
        views.into_iter()
    }

    pub fn snapshot(&self, source: SourceMob) -> Option<EntitySnapshot<'_>> {
        let view = self.snapshot_of(source.entity)?;
        (view.id == source.id).then_some(view)
    }

    pub(crate) fn snapshot_of(&self, entity: Entity) -> Option<EntitySnapshot<'_>> {
        self.snapshots.get(entity).ok().map(entity_snapshot)
    }

    pub(crate) fn is_player(&self, entity: Entity) -> bool {
        let mut players = self.targets.players.iter();
        players.any(|player| player.entity == Some(entity))
    }

    pub(crate) fn placed(&self, entity: Entity) -> Option<PlacedItem<'_, '_>> {
        self.placed.get(entity).ok()
    }

    pub fn snapshot_by_uuid(&self, uuid: u128) -> Option<EntitySnapshot<'_>> {
        self.snapshot_of(self.holder_of(uuid)?)
    }

    pub fn is_uuid_taken(&self, uuid: u128) -> bool {
        self.holder_of(uuid).is_some()
    }

    fn holder_of(&self, uuid: u128) -> Option<Entity> {
        self.index.get(EntityUuid::from_u128(uuid))
    }

    pub(crate) fn weather(&self) -> Option<WeatherLevel> {
        self.weather
            .as_deref()
            .filter(|_| !self.weather_dimensions.is_empty())
            .map(|weather| weather.level)
    }

    pub(crate) fn clocks(&self) -> Option<&WorldClocks> {
        self.clocks.as_deref()
    }

    pub fn blocks(&self) -> Option<&Blocks> {
        self.blocks.as_deref()
    }

    pub fn loot(&self) -> Option<&BakedLoot> {
        self.loot.as_deref().map(|loot| &**loot)
    }

    pub fn loot_checker(&self) -> Option<LootChecker<'_>> {
        Some(LootChecker {
            loot: self.loot()?,
            definitions: self.blocks.as_deref()?,
            registries: self.registries.as_deref()?,
        })
    }
}

impl Lookup for VanillaWorld<'_, '_> {
    fn entries(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registry_lookup().entries(registry)
    }

    fn tags(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registry_lookup().tags(registry)
    }

    fn tag_contains(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
        entry: ResourceLocation<'static>,
    ) -> bool {
        self.registry_lookup().tag_contains(registry, tag, entry)
    }

    fn check_loot(
        &self,
        check: LootCheck,
        definition: LootDefinition<'_>,
    ) -> Result<(), LootFault> {
        let Some(checker) = self.loot_checker() else {
            return Err(LootFault::Unresolved("the loot tables are not loaded"));
        };
        checker.check(check, definition)
    }

    fn player_names(&self) -> impl Iterator<Item = &str> {
        self.targets
            .players
            .iter()
            .map(|player| player.name.as_str())
    }

    fn banned_names(&self) -> impl Iterator<Item = &str> {
        self.bans
            .as_deref()
            .into_iter()
            .flat_map(BanList::entries)
            .map(|entry| entry.name.as_str())
            .filter(|name| !name.is_empty())
    }

    fn dimensions(&self) -> impl Iterator<Item = &str> {
        self.targets
            .dimensions
            .iter()
            .map(|dimension| dimension.key.as_str())
    }

    fn tag_entries(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
    ) -> impl Iterator<Item = &str> {
        self.registry_lookup().tag_entries(registry, tag)
    }
}

impl BlockLookup for VanillaWorld<'_, '_> {
    fn block_properties(&self, block: ResourceLocation<'_>) -> Option<&[BlockProperty]> {
        self.registry_lookup().block_properties(block)
    }

    fn has_block_entity(&self, block: ResourceLocation<'_>) -> bool {
        self.registry_lookup().has_block_entity(block)
    }
}
