use std::mem;

use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, WindowPosition};
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_client_local_world::{PlayWorld, ReadWorldList, WorldList};
use mcrs_minecraft_client_session::CurrentDimension;
use mcrs_minecraft_render::sky::SkyDrawsOnly;
use mcrs_minecraft_render_terrain::DrawMask;

use crate::dev_flight::ScriptedFlightSystems;
use crate::dev_knobs::{DevKnobs, Flight};
use crate::{dev_census, dev_entry_frame, dev_flight, dev_raster};
use mcrs_minecraft_client_column_cache::ClientTerrainSet;
use mcrs_minecraft_client_player::LocalPlayerTick;
use mcrs_minecraft_client_terrain::loader::Loader;
use mcrs_minecraft_client_terrain::stream;
use mcrs_minecraft_client_terrain::terrain_debug_entry;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnTraceBook, ColumnTracing, column_traces_received, receive_column_traces,
};
use mcrs_minecraft_gui_debug::{
    DebugScreenSet, collecting, display_fps, display_system_specs, display_version,
};

pub struct DevPlugin {
    pub preselected_world: Option<String>,
    pub knobs: DevKnobs,
}

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        let knobs = &self.knobs;
        if let Some(folder_id) = self
            .preselected_world
            .clone()
            .filter(|_| knobs.play_at_start)
        {
            app.insert_resource(PlayAtStart { folder_id })
                .add_systems(Startup, read_world_list)
                .add_systems(Update, play_at_start.run_if(resource_exists::<PlayAtStart>));
        }
        app.add_plugins(dev_raster::RasterPlugin).insert_resource(
            knobs
                .raster_fraction
                .map(dev_raster::Raster)
                .unwrap_or_default(),
        );
        if let Some(bits) = knobs.draw_mask {
            app.insert_resource(DrawMask(bits));
        }
        if let Some(only) = knobs.sky_draws_only {
            app.insert_resource(SkyDrawsOnly(only));
        }
        #[cfg(target_os = "macos")]
        app.insert_resource(crate::dev_gputrace::AutoTrace(knobs.gputrace_path.clone()))
            .init_resource::<crate::dev_gputrace::CaptureFrames>()
            .init_resource::<crate::dev_gputrace::TraceRemoval>()
            .add_systems(
                Update,
                crate::dev_gputrace::gputrace.run_if(crate::dev_gputrace::trace_due),
            );
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(level) = knobs.light_guard {
                app.add_plugins(crate::dev_light_guard::LightGuardPlugin { level });
            }
            if let Some(level) = knobs.chunk_guard {
                app.add_plugins(crate::dev_chunk_guard::ChunkGuardPlugin { level });
            }
            if knobs.hot_clocks
                && let Err(error) =
                    std::thread::Builder::new()
                        .name("hot clocks".into())
                        .spawn(|| {
                            loop {
                                std::hint::spin_loop();
                            }
                        })
            {
                error!("the hot clocks thread does not start, the client runs without it: {error}");
            }
            if !knobs.monitor_primary {
                app.add_systems(PostStartup, place_window);
            }
        }
        if let Some(interval) = knobs.census_interval {
            app.insert_resource(dev_census::Census::every(interval))
                .add_systems(Update, dev_census::census.run_if(dev_census::due));
        }
        #[cfg(feature = "telemetry-tracy")]
        if knobs.tracy_preview {
            app.init_resource::<crate::dev_tracy_preview::Preview>()
                .add_systems(
                    Update,
                    crate::dev_tracy_preview::request.run_if(crate::dev_tracy_preview::idle),
                );
        }
        app.insert_resource(ColumnTracing::On)
            .init_resource::<ColumnTraceBook>()
            .add_systems(
                Update,
                record_traces
                    .in_set(ClientTerrainSet::Build)
                    .after(stream::flush_streams)
                    .run_if(stream::can_stream)
                    .run_if(traces_pending),
            )
            .add_systems(
                Update,
                receive_column_traces
                    .after(ClientTerrainSet::Settle)
                    .before(record_traces)
                    .run_if(column_traces_received),
            )
            .insert_resource(dev_entry_frame::UploadBudget(knobs.upload_budget))
            .add_systems(
                Update,
                (
                    dev_entry_frame::display
                        .after(display_fps)
                        .before(display_version),
                    dev_entry_frame::display_triangles
                        .after(display_system_specs)
                        .before(terrain_debug_entry::display)
                        .run_if(resource_exists::<Loader>),
                )
                    .in_set(DebugScreenSet::Collect)
                    .run_if(collecting),
            );
    }
}

pub fn script_flight(app: &mut App, flight: Option<Flight>) {
    let Some(flight) = flight else {
        return;
    };
    app.insert_resource(dev_flight::ScriptedFlight {
        flying_speed: flight.speed,
        turn_at: flight.turn_after,
        turned: false,
        cruise_height: None,
    })
    .add_systems(
        FixedUpdate,
        dev_flight::fly_scripted
            .in_set(ScriptedFlightSystems)
            .before(LocalPlayerTick),
    );
}

pub fn place_window(
    monitors: Query<(&Monitor, Has<PrimaryMonitor>)>,
    window: Option<Single<&mut Window>>,
) {
    let Some(mut window) = window else {
        return;
    };
    let Some((monitor, _)) = monitors
        .iter()
        .max_by_key(|(monitor, primary)| (monitor.refresh_rate_millihertz, *primary))
    else {
        return;
    };
    let free = IVec2::new(
        monitor.physical_width as i32 - window.resolution.physical_width() as i32,
        monitor.physical_height as i32 - window.resolution.physical_height() as i32,
    );
    window.position = WindowPosition::At(monitor.physical_position + free.max(IVec2::ZERO) / 2);
    info!(
        name = monitor.name.as_deref().unwrap_or("?"),
        hz = monitor.refresh_rate_millihertz.map(|hz| hz as f32 / 1000.0),
        at = ?window.position,
        "window monitor"
    );
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn traces_pending(loader: Res<Loader>) -> bool {
    loader.has_traces()
}

fn record_traces(
    mut loader: ResMut<Loader>,
    traces: Option<ResMut<ColumnTraceBook>>,
    current: Option<Single<&CurrentDimension, With<ClientConnection>>>,
) {
    match (traces, &current) {
        (Some(mut traces), Some(current)) => {
            traces.record(current.key.as_str(), loader.drain_traces());
        }
        _ => loader.clear_traces(),
    }
}

#[derive(Resource)]
struct PlayAtStart {
    folder_id: String,
}

fn read_world_list(mut reads: MessageWriter<ReadWorldList>) {
    reads.write(ReadWorldList);
}

fn play_at_start(
    mut play: ResMut<PlayAtStart>,
    list: Res<WorldList>,
    mut plays: MessageWriter<PlayWorld>,
    mut commands: Commands,
) {
    match list.as_ref() {
        WorldList::Reading => return,
        WorldList::Ready(worlds) => {
            if worlds.iter().any(|world| world.folder_id == play.folder_id) {
                plays.write(PlayWorld {
                    folder_id: mem::take(&mut play.folder_id),
                });
            } else {
                warn!("no world {} in the world list to play", play.folder_id);
            }
        }
        WorldList::Unavailable(error) => {
            warn!("no world list to play {} from: {error}", play.folder_id);
        }
    }
    commands.remove_resource::<PlayAtStart>();
}
