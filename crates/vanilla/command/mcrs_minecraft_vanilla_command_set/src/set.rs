use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Query, Res};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::definition::schema::BlockProperty;
use mcrs_minecraft_command::{Lookup, LootCheck, LootDefinition, LootFault};
use mcrs_minecraft_command_argument::TimeLookup;
use mcrs_minecraft_command_argument_vanilla::{ArgumentError, BlockLookup, VanillaArgument};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTargets};
use mcrs_minecraft_command_registry::RegistryLookup;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_block::BlockDropRules;
use mcrs_minecraft_engine_channel::SourceMob;
use mcrs_minecraft_engine_dimension::DimensionTypeId;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_loot_table::LootTables;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_vanilla_block_drops::VanillaBlockDrops;

use crate::loot_check::LootChecker;
use crate::mob_view::MobView;
use crate::player_view::PlayerView;

pub struct VanillaCommands;

impl CommandSet for VanillaCommands {
    type Argument = VanillaArgument;
    type Error = ArgumentError;
    type Lookup = VanillaWorld<'static, 'static>;

    const ROOT_ORDER: &'static [&'static str] = &[
        "execute",
        "gamemode",
        "teleport",
        "tp",
        "locate",
        "summon",
        "kill",
        "damage",
        "attribute",
        "data",
        "time",
        "ban",
        "pardon",
        "banlist",
        "op",
        "deop",
        "list",
        "whitelist",
        "fill",
        "forceload",
        "gamerule",
        "weather",
        "tick",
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
    drops: Option<Res<'w, BlockDropRules<VanillaBlockDrops>>>,
    dimension_type: Query<'w, 's, &'static DimensionTypeId>,
    mobs: Query<'w, 's, MobItem>,
    index: Option<Res<'w, MobIndex>>,
    grounded: Query<'w, 's, &'static ClientOnGround>,
    weather: Option<Res<'w, Weather>>,
    clocks: Option<Res<'w, WorldClocks>>,
}

type MobItem = (
    Entity,
    &'static MotionId,
    &'static MotionState,
    Option<&'static Vitals>,
    &'static Mob,
);

fn mob_view<'a>(
    (entity, id, state, vitals, mob): (
        Entity,
        &MotionId,
        &'a MotionState,
        Option<&'a Vitals>,
        &'a Mob,
    ),
) -> MobView<'a> {
    MobView {
        entity,
        id: id.0,
        state: &state.0,
        vitals,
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

    pub fn mobs(&self) -> impl Iterator<Item = MobView<'_>> {
        let mut views: Vec<MobView<'_>> = self
            .mobs
            .iter()
            .map(mob_view)
            .filter(|view| view.state.living.is_some())
            .collect();
        views.sort_unstable_by_key(|view| (TileKey::at(view.position()), view.id));
        views.into_iter()
    }

    pub fn mob(&self, source: SourceMob) -> Option<MobView<'_>> {
        let view = self.mobs.get(source.entity).ok().map(mob_view)?;
        (view.id == source.id).then_some(view)
    }

    pub(crate) fn mob_of(&self, entity: Entity) -> Option<MobView<'_>> {
        self.mobs.get(entity).ok().map(mob_view)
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

    pub fn mob_by_uuid(&self, uuid: u128) -> Option<MobView<'_>> {
        let entity = self.index.as_deref()?.get(EntityUuid::from_u128(uuid))?;
        self.mobs.get(entity).ok().map(mob_view)
    }

    pub(crate) fn weather(&self) -> Option<&Weather> {
        self.weather.as_deref()
    }

    pub(crate) fn clocks(&self) -> Option<&WorldClocks> {
        self.clocks.as_deref()
    }

    pub fn blocks(&self) -> Option<&Blocks> {
        self.blocks.as_deref()
    }

    pub fn loot(&self) -> Option<&LootTables> {
        self.drops.as_deref().map(|rules| rules.0.loot())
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
