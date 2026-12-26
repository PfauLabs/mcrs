use std::sync::Arc;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::AsyncComputeTaskPool;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::{
    CameraSectionReady, ClientTerrainSet, ColumnChange, ColumnStore,
};
use mcrs_minecraft_client_options::BlendRadius;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::ColumnPos;

use crate::block_catalog::{BlockCatalog, bake_catalog, bake_pending};
use crate::cave::{self, CaveCull};
use crate::loader::Loader;
use crate::section_drawn::SectionDrawn;
use crate::stream_focus::StreamFocus;
use crate::tint::{self, BiomeTints};
use mcrs_minecraft_client_session::{CurrentDimension, LocalPlayer, SessionSet, session_boundary};
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_column_lifecycle::ColumnTracing;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_debug::ReloadChunks;
use mcrs_minecraft_mesh::MeshTables;
use mcrs_minecraft_mesh_block::smooth_light::SmoothLight;
use mcrs_minecraft_render_frame::TerrainShade;
use mcrs_minecraft_render_terrain::{Budget, Uploads};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightOptions {
    pub smooth_light: SmoothLight,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BiomeBlend {
    pub radius: BlendRadius,
}

#[derive(Resource, Clone, Copy)]
pub struct MeshPacing {
    pub per_frame: usize,
    pub in_flight: usize,
}

#[derive(Resource, Clone, Copy)]
struct UploadBacklog {
    limit: usize,
}

const BACKLOG_FRAMES: usize = 4;

pub struct StreamPlugin {
    budget: Arc<Budget>,
    uploads: Uploads,
    pacing: MeshPacing,
}

impl StreamPlugin {
    pub fn new(budget: Arc<Budget>, uploads: Uploads, pacing: MeshPacing) -> Self {
        Self {
            budget,
            uploads,
            pacing,
        }
    }
}

impl Plugin for StreamPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Loader::new(&self.budget))
            .init_resource::<StreamFocus>()
            .init_resource::<ColumnTracing>()
            .add_message::<SectionDrawn>()
            .add_message::<ReloadChunks>()
            .insert_resource(BlockCatalog::new())
            .insert_resource(self.uploads.clone())
            .insert_resource(self.pacing)
            .insert_resource(UploadBacklog {
                limit: self.budget.sprites.upload.saturating_mul(BACKLOG_FRAMES),
            })
            .init_resource::<LightOptions>()
            .init_resource::<BiomeBlend>()
            .init_resource::<TerrainShade>()
            .init_resource::<CameraSectionReady>()
            .add_systems(
                Update,
                apply_dimension_shade
                    .before(ClientTerrainSet::Build)
                    .run_if(resource_exists::<CurrentRegistries>),
            )
            .add_systems(
                Update,
                (
                    follow_camera,
                    remesh_on_light_options,
                    reload_chunks.run_if(on_message::<ReloadChunks>),
                    bake_catalog
                        .run_if(resource_exists::<ActiveResourceSet>.and_then(bake_pending)),
                    remesh_on_biome_tints,
                    place_meshes,
                    project_camera_section_ready,
                    flush_streams,
                    admit_meshing,
                )
                    .chain()
                    .in_set(ClientTerrainSet::Build)
                    .run_if(can_stream),
            )
            .add_systems(
                PostUpdate,
                cave::record_drawn_sections
                    .before(cave::cave_cull)
                    .run_if(resource_exists::<CaveCull>),
            )
            .add_systems(
                Update,
                clear_biome_tints
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            )
            .add_systems(
                Update,
                derive_biome_tints
                    .in_set(SessionSet::Derive)
                    .after(bake_catalog)
                    .before(remesh_on_biome_tints)
                    .run_if(resource_exists::<CurrentRegistries>)
                    .run_if(resource_exists::<ActiveResourceSet>),
            )
            .add_systems(
                Update,
                adopt_columns
                    .in_set(ClientTerrainSet::Build)
                    .after(remesh_on_light_options)
                    .before(bake_catalog)
                    .run_if(resource_exists::<Blocks>)
                    .run_if(resource_exists::<ColumnStore>),
            )
            .add_systems(
                Update,
                trace_column_changes
                    .in_set(ClientTerrainSet::Build)
                    .before(adopt_columns)
                    .run_if(resource_equals(ColumnTracing::On))
                    .run_if(resource_exists::<Time<Real>>)
                    .run_if(resource_exists::<Blocks>)
                    .run_if(resource_exists::<ColumnStore>),
            );
    }
}

pub fn can_stream(
    store: Option<Res<ColumnStore>>,
    blocks: Option<Res<Blocks>>,
    cameras: Query<(), With<Camera3d>>,
) -> bool {
    store.is_some() && blocks.is_some() && cameras.single().is_ok()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the queue buckets are allocated once, and the eviction heap is rebuilt only when the camera enters another section"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
fn follow_camera(
    mut loader: ResMut<Loader>,
    mut focus: ResMut<StreamFocus>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
) {
    let next = refocus(&mut loader, *focus, camera.translation());
    focus.set_if_neq(next);
}

pub(crate) fn refocus(loader: &mut Loader, mut focus: StreamFocus, eye: Vec3) -> StreamFocus {
    if focus.look_from(eye) {
        loader.rebuild_blended();
    }
    loader.reanchor(eye, &focus);
    focus
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only on a frame with column changes, and the early return skips the other frames"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
fn adopt_columns(
    mut changes: MessageReader<ColumnChange>,
    mut loader: ResMut<Loader>,
    mut catalog: ResMut<BlockCatalog>,
    mut drawn: ResMut<Messages<SectionDrawn>>,
    focus: Res<StreamFocus>,
    store: Res<ColumnStore>,
    definitions: Res<Blocks>,
) {
    if changes.is_empty() {
        return;
    }
    let _adopting = info_span!("stream adopt").entered();
    catalog.cover(&definitions);
    loader.adopt(changes.read(), &store, &mut catalog, &focus, &mut drawn);
}

fn trace_column_changes(
    mut changes: MessageReader<ColumnChange>,
    mut loader: ResMut<Loader>,
    time: Res<Time<Real>>,
) {
    let at = frame_start(&time);
    for change in changes.read() {
        loader.trace_change(change, at);
    }
}

fn frame_start(time: &Time<Real>) -> Instant {
    time.last_update().unwrap_or(time.startup())
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the tints are derived only after the registries change"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(7))]
fn derive_biome_tints(
    registries: Res<CurrentRegistries>,
    pack: Res<ActiveResourceSet>,
    current: Option<ResMut<BiomeTints>>,
    mut commands: Commands,
) {
    if !registries.is_changed() {
        return;
    }
    if let Some((tints, failures)) = tint::derive_tints(&pack, &registries) {
        for failure in &failures {
            warn!("{failure}");
        }
        if let Some(mut current) = current {
            current.set_if_neq(tints);
        } else {
            commands.insert_resource(tints);
        }
    } else {
        error!("the session registries hold no biomes to tint columns by");
        commands.remove_resource::<BiomeTints>();
    }
}

fn clear_biome_tints(mut commands: Commands) {
    commands.remove_resource::<BiomeTints>();
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only when meshes land or sections go stale, and the geometry moves into the upload queue"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(6))]
fn place_meshes(
    mut loader: ResMut<Loader>,
    mut drawn: ResMut<Messages<SectionDrawn>>,
    focus: Res<StreamFocus>,
    store: Res<ColumnStore>,
    tracing: Res<ColumnTracing>,
    time: Option<Res<Time<Real>>>,
) {
    let _placing = info_span!("stream place").entered();
    let trace_at = match (*tracing, time) {
        (ColumnTracing::On, Some(time)) => Some(frame_start(&time)),
        _ => None,
    };
    loader.place_ready(&store, &focus, &mut drawn, trace_at);
}

fn project_camera_section_ready(
    loader: Res<Loader>,
    focus: Res<StreamFocus>,
    store: Res<ColumnStore>,
    modes: Query<&PlayerGameMode, With<LocalPlayer>>,
    mut ready: ResMut<CameraSectionReady>,
) {
    let spectator = modes.iter().any(|mode| mode.0 == GameMode::Spectator);
    ready.set_if_neq(CameraSectionReady(
        spectator || loader.camera_section_drawable(&store, &focus),
    ));
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only when the geometry is dirty, and the runs move into the upload queue of the render world"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(9))]
pub fn flush_streams(mut loader: ResMut<Loader>, focus: Res<StreamFocus>, uploads: Res<Uploads>) {
    let _flushing = info_span!("stream flush").entered();
    loader.flush_to(&uploads, &focus);
}

fn apply_dimension_shade(
    current: Single<&CurrentDimension, Changed<CurrentDimension>>,
    registries: Res<CurrentRegistries>,
    mut shade: ResMut<TerrainShade>,
) {
    let Some(dimension_types) = registries.registry::<DimensionTypeFile>() else {
        return;
    };
    let table = Id::checked(current.dimension_type.number(), dimension_types.len())
        .and_then(|id| dimension_types.get(id))
        .map_or(CardinalLight::Default, |file| file.cardinal_light);
    shade.set_if_neq(TerrainShade(table));
}

fn remesh_on_light_options(
    options: Res<LightOptions>,
    shade: Res<TerrainShade>,
    blend: Res<BiomeBlend>,
    mut loader: ResMut<Loader>,
) {
    let options_changed = options.is_changed() && !options.is_added();
    let shade_changed = shade.is_changed() && !shade.is_added();
    let blend_changed = blend.is_changed() && !blend.is_added();
    if !options_changed && !shade_changed && !blend_changed {
        return;
    }
    loader.mark_all_stale();
}

fn remesh_on_biome_tints(tints: Option<Res<BiomeTints>>, mut loader: ResMut<Loader>) {
    if tints.is_some_and(|tints| tints.is_changed()) {
        loader.mark_all_stale();
    }
}

fn reload_chunks(mut requests: MessageReader<ReloadChunks>, mut loader: ResMut<Loader>) {
    if requests.read().count() > 0 {
        loader.mark_all_stale();
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only while sections wait to mesh, within the per-frame mesh budget"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(3))]
fn admit_meshing(
    mut loader: ResMut<Loader>,
    catalog: Res<BlockCatalog>,
    tints: Option<Res<BiomeTints>>,
    store: Res<ColumnStore>,
    pacing: Res<MeshPacing>,
    options: Res<LightOptions>,
    shade: Res<TerrainShade>,
    blend: Res<BiomeBlend>,
    focus: Res<StreamFocus>,
    uploads: Option<Res<Uploads>>,
    backlog: Res<UploadBacklog>,
) {
    let Some(tints) = tints.filter(|_| catalog.caught_up()) else {
        return;
    };
    if uploads.is_some_and(|uploads| uploads.waiting_bytes() > backlog.limit) {
        return;
    }
    let _admitting = info_span!("stream admit").entered();
    let loader = &mut *loader;
    let pool = AsyncComputeTaskPool::get();
    let room = loader.meshing_room(pacing.in_flight);
    let wanted = loader.take_wanted(room.min(pacing.per_frame), &store, &focus);
    for (taken, &at) in wanted.iter().enumerate() {
        let Some(slot) = loader.take_slot() else {
            for &back in wanted.iter().skip(taken) {
                loader.enqueue(back, &focus);
            }
            break;
        };
        let world = store.around(ColumnPos::new(at[0], at[2]));
        let blocks = catalog.shared_blocks();
        let tints = BiomeTints::clone(&tints);
        let smooth_light = options.smooth_light;
        let shade = shade.0;
        let blend_radius = blend.radius;
        loader.start_meshing(at, slot, |mut scratch| {
            pool.spawn(async move {
                let tables = MeshTables {
                    blocks: &blocks,
                    biomes: &tints,
                    unknown_biome: tints.plains(),
                    blend_radius,
                };
                let mesh = scratch.mesh_section(&world, tables, at, slot, smooth_light, shade);
                (mesh, scratch)
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cave::NO_SLOT;
    use crate::loader::Status;
    use crate::loader::tests::{
        HYSTERESIS, budget, finish_meshes, resident, start_mesh, stone_column, waits_for_room,
    };
    use crate::streaming::Streaming;
    use mcrs_minecraft_biome_file::BiomeFile;
    use mcrs_minecraft_client_column::Columns;
    use mcrs_minecraft_client_session::LastConfiguration;
    use mcrs_minecraft_registries::ClientPacks;
    use mcrs_minecraft_registry_fixtures::{sent_by, test_registries};
    use mcrs_minecraft_registry_receive::Received;
    use mcrs_minecraft_render_sprites::SpriteBudget;
    use mcrs_minecraft_render_terrain::{Placement, Upload};
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_minecraft_volume::ColumnLayout;

    fn session(edit: impl FnOnce(&mut Received)) -> CurrentRegistries {
        let mut configuration = LastConfiguration {
            received: sent_by(test_registries(), ClientPacks::Unknown),
            ..LastConfiguration::default()
        };
        edit(&mut configuration.received);
        let (registries, _) = mcrs_minecraft_client_session::load_registries(&configuration, None)
            .unwrap_or_else(|error| panic!("{error}"));
        CurrentRegistries::new(registries)
    }

    #[test]
    fn entering_configuration_drops_the_tint_table() {
        use mcrs_minecraft_protocol::ConnectionState;

        let mut app = App::new();
        app.add_message::<mcrs_minecraft_client_connection::ConnectionEnded>()
            .add_systems(Update, clear_biome_tints.run_if(session_boundary));
        app.insert_resource(BiomeTints::default());
        let connection = app.world_mut().spawn(ConnectionState::Game).id();
        app.update();
        assert!(app.world().get_resource::<BiomeTints>().is_some());

        app.world_mut()
            .entity_mut(connection)
            .insert(ConnectionState::Configuration);
        app.update();
        assert!(
            app.world().get_resource::<BiomeTints>().is_none(),
            "a new registry set renumbers the biomes the table is indexed by"
        );
    }

    mod jar {
        use super::*;
        use mcrs_minecraft_resource::ResourceLocationBuf;

        #[test]
        fn the_tint_table_follows_the_session_biomes() {
            let mut app = App::new();
            app.add_systems(
                Update,
                derive_biome_tints
                    .run_if(resource_exists::<CurrentRegistries>)
                    .run_if(resource_exists::<ActiveResourceSet>),
            );
            app.update();
            assert!(app.world().get_resource::<BiomeTints>().is_none());

            let first = session(|_| {});
            app.insert_resource(first.clone());
            app.update();
            assert!(
                app.world().get_resource::<BiomeTints>().is_none(),
                "the colormaps are read from the pack, which is not in yet"
            );

            app.insert_resource(ActiveResourceSet(ResourceSet::shared_corpus().unwrap()));
            app.update();
            let tints = app.world().resource::<BiomeTints>().clone();
            fn biomes(set: &CurrentRegistries) -> &mcrs_minecraft_registries::Registry<BiomeFile> {
                set.registry::<BiomeFile>().unwrap()
            }
            assert_eq!(tints.len(), biomes(&first).len());

            let second = session(|received| {
                received
                    .registries
                    .iter_mut()
                    .find(|(sent, _)| sent.as_str() == "minecraft:worldgen/biome")
                    .expect("a server syncs its biomes")
                    .1
                    .reverse();
            });
            app.insert_resource(second.clone());
            app.update();
            let replaced = app.world().resource::<BiomeTints>();
            assert_eq!(replaced.len(), biomes(&second).len());

            let swamp = |set: &CurrentRegistries| {
                biomes(set)
                    .by_name(&ResourceLocationBuf::read("minecraft:swamp").unwrap())
                    .unwrap()
            };
            assert_ne!(swamp(&first), swamp(&second), "the swamp is numbered anew");
            assert_eq!(
                replaced[swamp(&second).index()],
                tints[swamp(&first).index()],
                "each biome keeps its tint at its new number"
            );
        }
    }

    fn stream_app(budget: Budget, pacing: MeshPacing) -> App {
        let mut app = App::new();
        app.add_plugins((
            bevy::app::TaskPoolPlugin::default(),
            StreamPlugin::new(Arc::new(budget), Uploads::default(), pacing),
        ))
        .init_resource::<ColumnStore>()
        .init_resource::<BiomeTints>()
        .insert_resource(Blocks(Arc::clone(
            &mcrs_minecraft_registry_fixtures::test_corpus().0.0,
        )))
        .insert_resource(CaveCull::new(1 << 8, true))
        .add_message::<ColumnChange>()
        .add_message::<mcrs_minecraft_client_connection::ConnectionEnded>();
        app.world_mut().spawn((
            Camera3d::default(),
            GlobalTransform::from_translation(Vec3::splat(8.0)),
        ));
        app.update();
        app
    }

    fn status(app: &mut App) -> Status {
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut()
            .run_system_once(|streaming: Streaming| streaming.status())
            .expect("the stream resources exist")
    }

    fn insert_columns(app: &mut App, columns: impl IntoIterator<Item = ColumnPos>, sections: u32) {
        let mut changes = Vec::new();
        let mut store = app.world_mut().resource_mut::<ColumnStore>();
        if store.extent().is_none() {
            store.enter(ColumnLayout::new(0, sections).expect("a column extent"));
        }
        for pos in columns {
            store.insert(pos, stone_column(sections));
        }
        store.drain_changes(&mut changes);
        app.world_mut().write_message_batch(changes);
        app.update();
    }

    fn around_origin() -> impl Iterator<Item = ColumnPos> {
        (-1..=1).flat_map(|x| (-1..=1).map(move |z| ColumnPos::new(x, z)))
    }

    fn catch_up_catalog(app: &mut App) {
        app.world_mut().resource_mut::<BlockCatalog>().catch_up();
    }

    fn room_for_one_mesh() -> Budget {
        Budget {
            quads: 4,
            ..budget()
        }
    }

    const ONE_AT_A_TIME: MeshPacing = MeshPacing {
        per_frame: 1,
        in_flight: 1,
    };

    const FAR: [i32; 3] = [40, 0, 0];
    const NEAR: [i32; 3] = [0, 0, 0];

    fn land_far_then_near(app: &mut App) {
        for at in [FAR, NEAR] {
            start_mesh(app, at);
            finish_meshes(app);
            app.update();
        }
    }

    #[test]
    fn a_mesh_with_no_room_takes_the_place_of_the_farthest_resident_in_the_frame_it_lands() {
        let mut app = stream_app(room_for_one_mesh(), ONE_AT_A_TIME);
        land_far_then_near(&mut app);

        assert!(
            resident(&app, NEAR),
            "the near mesh is placed in the frame it lands"
        );
        assert!(!resident(&app, FAR), "in the room of the far one");
        assert_eq!(status(&mut app).evicted, 1);
        assert!(
            waits_for_room(&app, FAR),
            "the far section waits for room to come back"
        );
    }

    #[test]
    fn a_section_that_waited_for_room_is_queued_again_when_the_anchor_moves() {
        let mut app = stream_app(room_for_one_mesh(), ONE_AT_A_TIME);
        land_far_then_near(&mut app);
        let move_camera = |app: &mut App, x: f32| {
            let mut camera = app
                .world_mut()
                .query_filtered::<&mut GlobalTransform, With<Camera3d>>();
            *camera.single_mut(app.world_mut()).expect("one camera") =
                GlobalTransform::from_translation(Vec3::new(x, 8.0, 8.0));
            app.update();
            status(app).queued
        };

        assert_eq!(
            move_camera(&mut app, 8.0 + HYSTERESIS - 1.0),
            0,
            "a camera inside the hysteresis keeps the anchor"
        );
        assert_eq!(
            move_camera(&mut app, 8.0 + HYSTERESIS + 1.0),
            1,
            "a camera past it moves the anchor and queues the section that waited"
        );
    }

    #[test]
    fn a_section_laid_and_evicted_in_one_frame_reaches_the_cave_in_that_order() {
        let mut app = stream_app(room_for_one_mesh(), ONE_AT_A_TIME);
        let far = start_mesh(&mut app, FAR);
        let near = start_mesh(&mut app, NEAR);
        finish_meshes(&app);
        app.update();

        let told: Vec<SectionDrawn> = {
            let messages = app.world().resource::<Messages<SectionDrawn>>();
            messages.get_cursor().read(messages).copied().collect()
        };
        assert_eq!(
            told,
            [
                SectionDrawn::Laid {
                    section: FAR,
                    slot: far,
                    connectivity: mcrs_minecraft_mesh::OPEN,
                },
                SectionDrawn::Forgotten { section: FAR },
                SectionDrawn::Laid {
                    section: NEAR,
                    slot: near,
                    connectivity: mcrs_minecraft_mesh::OPEN,
                },
            ]
        );
        let mut cave = app.world_mut().resource_mut::<CaveCull>();
        assert_eq!(
            [cave.walked_slot(FAR), cave.walked_slot(NEAR)],
            [Some(NO_SLOT), Some(near)],
            "the cave forgets the section the stream laid and evicted, and draws the one in its place"
        );
    }

    #[test]
    fn a_column_sent_again_ends_with_its_sections_queued() {
        let mut app = stream_app(budget(), ONE_AT_A_TIME);
        insert_columns(&mut app, around_origin(), 1);
        assert_eq!(status(&mut app).queued, 1, "only the centre is surrounded");
        start_mesh(&mut app, NEAR);
        finish_meshes(&app);
        app.update();
        assert!(
            resident(&app, NEAR),
            "the centre is drawn before it is sent again"
        );

        insert_columns(&mut app, [ColumnPos::new(0, 0)], 1);
        let after = status(&mut app);
        assert!(
            !resident(&app, NEAR),
            "the mesh of the column it replaced is gone"
        );
        assert_eq!(
            after.queued, 1,
            "and the section of the column sent again is meshed again"
        );
        assert_eq!(after.columns, 9);
    }

    #[test]
    fn a_section_held_back_by_the_slots_or_the_pacing_is_admitted_in_the_frame_room_frees() {
        let one_slot = Budget {
            sections: 1,
            ..budget()
        };
        let plenty = MeshPacing {
            per_frame: 4,
            in_flight: 4,
        };
        for (case, budget, pacing) in [
            ("one slot", one_slot, plenty),
            ("one in flight", budget(), ONE_AT_A_TIME),
        ] {
            let mut app = stream_app(budget, pacing);
            insert_columns(&mut app, around_origin(), 2);
            catch_up_catalog(&mut app);
            app.update();
            let first = status(&mut app);
            assert_eq!(
                [first.meshing, first.queued],
                [1, 1],
                "{case}: one section is admitted and the other waits"
            );

            finish_meshes(&app);
            app.update();
            let second = status(&mut app);
            assert_eq!(
                [second.meshing, second.queued, second.sections],
                [1, 0, 1],
                "{case}: the frame that collects the first mesh admits the second"
            );
        }
    }

    #[test]
    fn a_section_waits_while_the_upload_backlog_passes_four_frames_of_budget() {
        let budget = Budget {
            sprites: SpriteBudget { upload: 16 },
            ..budget()
        };
        let mut app = stream_app(budget, ONE_AT_A_TIME);
        app.world()
            .resource::<Uploads>()
            .push(Upload::Geometry(Placement {
                vertices: (0, vec![0; 17]),
                ..Placement::default()
            }));
        insert_columns(&mut app, around_origin(), 1);
        catch_up_catalog(&mut app);
        app.update();
        let held = status(&mut app);
        assert_eq!(
            [held.meshing, held.queued],
            [0, 1],
            "68 bytes wait against a limit of 64, so nothing is admitted"
        );

        let drained = app.world().resource::<Uploads>().pop();
        assert!(drained.is_some(), "the upload is still waiting");
        app.update();
        assert_eq!(
            status(&mut app).meshing,
            1,
            "the frame after the backlog drains admits the section"
        );
    }

    #[test]
    fn the_terrain_around_the_focus_is_meshed_while_far_columns_still_stream() {
        let mut app = stream_app(budget(), ONE_AT_A_TIME);
        let meshed = |app: &App| {
            let world = app.world();
            world.resource::<Loader>().meshed_around(
                world.resource::<ColumnStore>(),
                ColumnPos::new(0, 0),
                0,
            )
        };
        insert_columns(&mut app, around_origin(), 1);
        catch_up_catalog(&mut app);
        assert!(!meshed(&app), "the centre section is queued, not meshed");
        for _ in 0..100 {
            if meshed(&app) {
                break;
            }
            finish_meshes(&app);
            app.update();
        }
        assert!(meshed(&app), "the centre section is meshed");

        let far = around_origin().map(|pos| ColumnPos::new(pos.x + 20, pos.z));
        insert_columns(&mut app, far, 1);
        let far_work = status(&mut app);
        assert!(
            far_work.queued + far_work.meshing > 0,
            "a far section waits for its mesh"
        );
        assert!(
            meshed(&app),
            "work on far columns does not take back the terrain around the focus"
        );
    }
}
