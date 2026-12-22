use crate::body_view::BodyView;
use crate::loot_check::LootChecker;
use bevy_ecs::{
    entity::Entity,
    prelude::{Has, Query, Res, With},
    system::SystemParam,
};
use bevy_math::DVec3;
use mcrs_minecraft_block::{block_schema::BlockProperty, definition::Blocks};
use mcrs_minecraft_command::{Lookup, LootCheck, LootDefinition, LootFault};
use mcrs_minecraft_command_argument::TimeLookup;
use mcrs_minecraft_command_argument_vanilla::{ArgumentError, BlockLookup, VanillaArgument};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTargets};
use mcrs_minecraft_command_registry::RegistryLookup;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_channel::SourceMob;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeId, HasWeather};
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation, Still};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::{Mob, MobIndex};
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_entity_key::{EntityUuid, TileKey};
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_loot_table::BakedLoot;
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
    loot: Option<Res<'w, BakedLoot>>,
    dimension_type: Query<'w, 's, &'static DimensionTypeId>,
    bodies: Query<'w, 's, BodyItem>,
    index: Option<Res<'w, MobIndex>>,
    grounded: Query<'w, 's, &'static ClientOnGround>,
    weather: Option<Res<'w, Weather>>,
    weather_dimensions: Query<'w, 's, (), (With<Dimension>, With<HasWeather>)>,
    clocks: Option<Res<'w, WorldClocks>>,
}

type BodyItem = (
    Entity,
    &'static MotionId,
    (
        &'static EntityUuid,
        &'static Body,
        Option<&'static Orientation>,
    ),
    Option<&'static Health>,
    Has<Dying>,
    (Option<&'static CustomName>, Option<&'static Mob>),
    (&'static EntityType, &'static EntitySize, Has<Still>),
);

fn body_view<'a>(
    (
        entity,
        id,
        (key, body, orientation),
        health,
        dying,
        (custom_name, mob),
        (&entity_type, &size, still),
    ): (
        Entity,
        &MotionId,
        (&'a EntityUuid, &'a Body, Option<&'a Orientation>),
        Option<&'a Health>,
        bool,
        (Option<&'a CustomName>, Option<&'a Mob>),
        (&'a EntityType, &'a EntitySize, bool),
    ),
) -> BodyView<'a> {
    BodyView {
        entity,
        id: id.0,
        key: *key,
        body: body.state(),
        orientation: orientation.map(Orientation::state),
        health: health.map(Health::state),
        dying,
        entity_type,
        size,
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

    pub fn bodies(&self) -> impl Iterator<Item = BodyView<'_>> {
        let mut views: Vec<BodyView<'_>> = self.bodies.iter().map(body_view).collect();
        views.sort_unstable_by_key(|view| (TileKey::at(view.position()), view.id));
        views.into_iter()
    }

    pub fn body(&self, source: SourceMob) -> Option<BodyView<'_>> {
        let view = self.body_of(source.entity)?;
        (view.id == source.id).then_some(view)
    }

    pub(crate) fn body_of(&self, entity: Entity) -> Option<BodyView<'_>> {
        self.bodies.get(entity).ok().map(body_view)
    }

    pub(crate) fn player_of(&self, entity: Entity) -> Option<PlayerView> {
        let player = self
            .targets
            .players
            .iter()
            .find(|player| player.entity == Some(entity))?;
        Some(PlayerView {
            position: player.transform.translation,
            on_ground: self.grounded.get(entity).is_ok_and(|ground| ground.0),
        })
    }

    pub fn body_by_uuid(&self, uuid: u128) -> Option<BodyView<'_>> {
        let key = EntityUuid::from_u128(uuid);
        if let Some(entity) = self.index.as_deref().and_then(|index| index.get(key)) {
            return self.body_of(entity);
        }
        self.bodies
            .iter()
            .find(|(_, _, (body_key, ..), ..)| **body_key == key)
            .map(body_view)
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
        self.loot.as_deref()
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

impl TimeLookup for VanillaWorld<'_, '_> {
    fn suggested_time_markers(
        &self,
        clock: Option<ResourceLocation<'_>>,
    ) -> impl Iterator<Item = &str> {
        self.registry_lookup().suggested_time_markers(clock)
    }

    fn timelines_of_clock(
        &self,
        clock: Option<ResourceLocation<'_>>,
    ) -> impl Iterator<Item = &str> {
        self.registry_lookup().timelines_of_clock(clock)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayerView {
    pub(crate) position: DVec3,
    pub(crate) on_ground: bool,
}
