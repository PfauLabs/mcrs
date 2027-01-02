use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::support::write_block;
use bevy_app::{App, Last, Plugin, PluginGroup};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Commands, With};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_engine_link::Placement;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_cells::{AutosaveCadence, DimensionExecutor};
use mcrs_minecraft_engine_columns::LandingPace;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension};
use mcrs_minecraft_engine_dimensions::FirstStart;
use mcrs_minecraft_engine_physics_fixtures::INERT_BLOCK_TABLES;
use mcrs_minecraft_engine_section::{SectionIndex, spawn_block_entities};
use mcrs_minecraft_engine_server::WorldFolder;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{MinecraftServerPlugins, VanillaBlocksPlugin};
use mcrs_minecraft_vanilla_worldgen_noise::WorldGeneration;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::connection::configuration_registries::assets;
use crate::host_app::{Arrival, admit, player_of, send_job, session_of};

pub const OVERWORLD: &str = "minecraft:overworld";

const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockRules {
    Inert,
    Vanilla,
}

#[derive(Clone)]
struct SteadyLandingPace;

impl Plugin for SteadyLandingPace {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, |mut commands: Commands| {
            commands.insert_resource(LandingPace::default());
        });
    }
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
        if self.worlds == WorldPlacement::Inline {
            app.add_dimension_plugin(SteadyLandingPace);
        }
        DimensionJobs::add_to(&mut app, OVERWORLD.parse().expect("a valid dimension id"));
        (self.extend)(&mut app);
        app.finish();
        app.cleanup();
        crate::support::open_start_list(&mut app);
        finish_first_start(&mut app);
        app
    }
}

fn finish_first_start(app: &mut App) {
    let deadline = Instant::now() + PATIENCE;
    while app.world().contains_resource::<FirstStart>() {
        assert!(Instant::now() < deadline, "the first start never ended");
        crate::host_app::tick(app);
    }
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

pub fn in_dimension<R: Send + 'static>(
    app: &mut App,
    label: Entity,
    point: JobPoint,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> R {
    in_dimension_to(app, label, point, job, |_, _| {})
}

pub fn in_dimension_to<R: Send + 'static>(
    app: &mut App,
    label: Entity,
    point: JobPoint,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
    mut receive: impl FnMut(&mut App, &[OutboundPlayerPacket]),
) -> R {
    let (sender, answers) = mpsc::channel();
    drop(send_job(app, label, point, move |world| {
        let _ = sender.send(job(world));
    }));
    let deadline = Instant::now() + PATIENCE;
    loop {
        let packets = crate::host_app::tick(app);
        receive(app, &packets);
        if let Ok(answer) = answers.try_recv() {
            return answer;
        }
        assert!(Instant::now() < deadline, "the dimension never answered");
    }
}

pub fn tick_until(
    app: &mut App,
    label: Entity,
    what: &str,
    done: impl FnOnce(&mut World) -> bool + Clone + Send + 'static,
) {
    let deadline = Instant::now() + PATIENCE;
    while !in_dimension(app, label, JobPoint::TickEnd, done.clone()) {
        assert!(Instant::now() < deadline, "{what} never happened");
    }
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

pub fn admit_viewer(
    app: &mut App,
    label: Entity,
    position: DVec3,
    view_distance: u8,
) -> PlayerSession {
    let arrival = Arrival {
        uuid: Uuid::new_v4(),
        name: "Viewer",
        position,
        view_distance,
    };
    let anchor = admit(app, label, &arrival);
    session_of(app, anchor).expect("the viewer has a session")
}

pub fn place(
    app: &mut App,
    label: Entity,
    actor: PlayerSession,
    pos: BlockPos,
    state: BlockStateId,
) {
    in_dimension(app, label, JobPoint::TickStart, move |world| {
        assert!(
            player_of(world, actor).is_some(),
            "the actor is in the world"
        );
        write_block(world, pos, state, BlockUpdateFlags::ALL);
    });
}
