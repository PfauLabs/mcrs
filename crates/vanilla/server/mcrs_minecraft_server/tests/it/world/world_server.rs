use std::time::{Duration, Instant};

use crate::support::write_block;
use bevy_app::{App, PluginGroup};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use bevy_tasks::block_on;
use mcrs_engine_link::Placement;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_core::MaxViewDistance;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_cells::{AutosaveCadence, DimCells, DimensionExecutor};
use mcrs_minecraft_engine_columns::LandingPace;
use mcrs_minecraft_engine_dimension::{Dimension, InDimension};
use mcrs_minecraft_engine_dimensions::FirstStart;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_physics_fixtures::INERT_BLOCK_TABLES;
use mcrs_minecraft_engine_section::{SectionIndex, spawn_block_entities};
use mcrs_minecraft_engine_server::WorldFolder;
use mcrs_minecraft_engine_session::{Owner, PlayerSession, PlayerViewDistance, SentChunkView};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{MinecraftServerPlugins, VanillaBlocksPlugin};
use mcrs_minecraft_vanilla_light::{ColdLightLink, LightLink};
use mcrs_minecraft_vanilla_worldgen_noise::WorldGeneration;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::connection::configuration_registries::assets;

pub const OVERWORLD: &str = "minecraft:overworld";

const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockRules {
    Inert,
    Vanilla,
}

pub struct WorldServer {
    pub blocks: BlockRules,
    pub default_op_level: u8,
    pub worlds: WorldPlacement,
    pub executor: DimensionExecutor,
    pub world: Option<WorldFolder>,
    pub extend: fn(&mut App),
}

impl Default for WorldServer {
    fn default() -> Self {
        Self {
            blocks: BlockRules::Inert,
            default_op_level: 0,
            worlds: WorldPlacement::Inline,
            executor: DimensionExecutor::default(),
            world: None,
            extend: |_| {},
        }
    }
}

impl WorldServer {
    pub fn start(self) -> App {
        let mut plugins = MinecraftServerPlugins::embedded().with_local_packs(["beta".to_owned()]);
        plugins.core.asset_path = Some(assets().display().to_string());
        plugins.core.worlds = self.worlds;
        plugins.core.muxer = Placement::Inline;
        plugins.network.announce_on_lan = false;
        plugins.worlds.seed = 4;
        plugins.worlds.level_entropy = Some(4);
        plugins.worlds.preset = "beta".to_owned();
        plugins.worlds.world = self.world;
        plugins.worlds.default_op_level = self.default_op_level;
        plugins.worlds.dimension_executor = self.executor;
        let mut app = App::new();
        match self.blocks {
            BlockRules::Inert => {
                app.add_plugins(plugins.build().disable::<VanillaBlocksPlugin>());
                app.add_plugins(INERT_BLOCK_TABLES);
            }
            BlockRules::Vanilla => {
                app.add_plugins(plugins);
            }
        }
        (self.extend)(&mut app);
        app.finish();
        app.cleanup();
        crate::support::open_start_list(&mut app);
        finish_first_start_in_lockstep(&mut app);
        app
    }
}

fn finish_first_start_in_lockstep(app: &mut App) {
    let label = crate::host_app::label_of(app, OVERWORLD);
    let deadline = Instant::now() + PATIENCE;
    while app.world().contains_resource::<FirstStart>() {
        assert!(Instant::now() < deadline, "the first start never ended");
        lockstep_tick(app, label);
    }
}

pub fn cell_worlds(app: &mut App, label: Entity) -> Vec<&mut World> {
    app.world_mut()
        .resource_mut::<DimCells>()
        .into_inner()
        .cell_sub_apps_mut(label)
        .map(bevy_app::SubApp::world_mut)
        .into_iter()
        .collect()
}

pub fn wait_for_generation(app: &mut App, label: Entity) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        app.insert_resource(AutosaveCadence::default());
        if app.world().get::<WorldGeneration>(label).is_some() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the generation context never loaded"
        );
        crate::host_app::tick(app);
    }
}

pub fn wait_for_steps(app: &mut App, label: Entity) {
    block_on(app.world_mut().resource_mut::<DimCells>().stores_answered());
    if let Some(mut generation) = app.world_mut().get_mut::<WorldGeneration>(label) {
        block_on(generation.answered());
    }
    for world in cell_worlds(app, label) {
        if let Some(mut light) = world.get_resource_mut::<LightLink>() {
            block_on(light.answered());
        }
        if let Some(mut light) = world.get_resource_mut::<ColdLightLink>() {
            block_on(light.answered());
        }
    }
}

pub fn lockstep_tick(app: &mut App, label: Entity) -> Vec<OutboundPlayerPacket> {
    for world in cell_worlds(app, label) {
        world.insert_resource(LandingPace::default());
    }
    let packets = crate::host_app::tick(app);
    wait_for_steps(app, label);
    packets
}

pub fn tick_until(app: &mut App, label: Entity, what: &str, done: impl Fn(&mut World) -> bool) {
    tick_host_until(app, what, |app| done(crate::host_app::world(app, label)));
}

pub fn tick_host_until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done(app) {
        assert!(Instant::now() < deadline, "{what} never happened");
        crate::host_app::tick(app);
    }
}

pub fn block_state(app: &App, name: &str) -> BlockStateId {
    app.world()
        .resource::<Blocks>()
        .block(name)
        .unwrap_or_else(|| panic!("{name} is declared"))
        .default_state_id
}

pub fn dimension_of(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<Dimension>>()
        .single(world)
        .expect("the dimension entity")
}

pub fn place_block_entity(world: &mut World, entry: TypedBlockEntity) {
    let pos = entry.position();
    let entry = SavedBlockEntity::from_typed(entry).expect("serialises");
    let dimension = dimension_of(world);
    let section = world
        .get::<SectionIndex>(dimension)
        .and_then(|index| index.get(SectionPos::from(pos)))
        .unwrap_or_else(|| panic!("the section of {pos:?} is loaded"));
    spawn_block_entities(world.commands(), section, [entry]);
    world.flush();
}

pub fn spawn_viewer(
    world: &mut World,
    session: PlayerSession,
    position: DVec3,
    view_distance: u8,
) -> Entity {
    let dimension = dimension_of(world);
    world
        .spawn((
            Player,
            Transform::from_translation(position),
            PlayerViewDistance::new(view_distance, MaxViewDistance::default()),
            SentChunkView::default(),
            InDimension(dimension),
            Owner(session),
        ))
        .id()
}

pub fn place(
    app: &mut App,
    label: Entity,
    actor: PlayerSession,
    pos: BlockPos,
    state: BlockStateId,
) {
    let world = crate::host_app::world(app, label);
    assert!(
        world
            .query_filtered::<&Owner, With<Player>>()
            .iter(world)
            .any(|owner| owner.0 == actor),
        "the actor is in the world"
    );
    write_block(world, pos, state, BlockUpdateFlags::ALL);
}
