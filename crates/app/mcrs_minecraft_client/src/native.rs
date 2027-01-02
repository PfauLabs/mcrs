use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

use bevy::app::PluginGroupBuilder;
#[cfg(feature = "scene")]
use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::AssetPlugin;
use bevy::asset::io::AssetSourceId;
use bevy::asset::io::file::FileAssetReader;
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::WgpuFeatures;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuSettings;
use bevy::window::ExitCondition;
use bevy::window::{
    Monitor, MonitorSelection, PrimaryMonitor, WindowLevel, WindowPosition, WindowResolution,
};
use bevy::winit::WinitPlugin;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_client_terrain::block_outline::{BlockOutlinePlugin, VanillaOutlineRulePlugin};
use mcrs_minecraft_datapack::DirectoryPacks;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_container::menu_screen_kind::MenuScreenKind;
use mcrs_minecraft_gui_in_world::PauseScreen;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_render::block_outline::OutlineRenderPlugin;
use mcrs_minecraft_render::texture_side;

use mcrs_minecraft_assets::packs::PackRoots;
use mcrs_minecraft_client::config::{Knobs, TerrainLimits};
use mcrs_minecraft_client::{
    ClientPlugins, ClientTerrainPlugin, CullKeys, config,
    game_directory::{GameDirectory, Platform},
    vanilla, window_options,
};
use mcrs_minecraft_client_capture::{OffscreenPlugin, ScreenshotPlugin};
use mcrs_minecraft_client_chat::ClientChatPlugin;
use mcrs_minecraft_client_connection::JoinRequest;
use mcrs_minecraft_client_headless::ClientCorePlugins;
use mcrs_minecraft_client_headless::HeadlessClientPlugin;
#[cfg(feature = "singleplayer")]
use mcrs_minecraft_client_local_world::{WorldList, WorldStoreError};
use mcrs_minecraft_client_player::{LookOverride, PositionOverride};
#[cfg(feature = "scene")]
use mcrs_minecraft_client_scene_capture::SceneCapturePlugin;
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, LocalPlayer, asset_source};
use mcrs_minecraft_client_sky::SkyPlugin;
use mcrs_minecraft_environment::WorldClock;
use mcrs_minecraft_gui_in_world::{DeathScreenPlugin, PausePlugin};
use mcrs_minecraft_gui_menu::MenuPlugin;
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_options::OptionsPlugin;
use mcrs_minecraft_gui_screen::WorldShown;
use mcrs_minecraft_gui_session::{SessionScreensPlugin, TitlePlugin};
use mcrs_minecraft_gui_worlds::WorldsPlugin;
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;

#[cfg(feature = "telemetry-tracy")]
#[global_allocator]
static ALLOC: tracing_tracy::client::ProfiledAllocator<std::alloc::System> =
    tracing_tracy::client::ProfiledAllocator::new(std::alloc::System, 8);

#[cfg(feature = "telemetry-tracy")]
fn tracy_layer(_: &mut App) -> Option<BoxedLayer> {
    Some(Box::new(tracing_tracy::TracyLayer::default()))
}

#[cfg(not(feature = "telemetry-tracy"))]
fn tracy_layer(_: &mut App) -> Option<BoxedLayer> {
    None
}

#[cfg(feature = "telemetry-tracy")]
fn frame_mark() {
    tracing_tracy::client::frame_mark();
}

#[cfg(feature = "scene")]
const SCENE_SIZE: UVec2 = UVec2::new(854, 480);

enum Surface {
    Window,
    Offscreen(UVec2),
    #[cfg(feature = "scene")]
    Scene(PathBuf),
}

impl Surface {
    fn of(knobs: &Knobs) -> Self {
        #[cfg(feature = "scene")]
        if let Some(dir) = knobs.scene_dir() {
            return Self::Scene(dir);
        }
        knobs.offscreen().map_or(Self::Window, Self::Offscreen)
    }

    const fn is_scene(&self) -> bool {
        match self {
            Self::Window | Self::Offscreen(_) => false,
            #[cfg(feature = "scene")]
            Self::Scene(_) => true,
        }
    }
}

struct Launch {
    knobs: Knobs,
    game_directory: Option<GameDirectory>,
    world: Option<PathBuf>,
    packs: PackRoots,
    surface: Surface,
}

impl Launch {
    fn window(&self) -> Window {
        let resolution = if let Surface::Offscreen(size) = self.surface {
            Some((size.x, size.y))
        } else {
            self.knobs.resolution()
        };
        Window {
            title: match &self.world {
                Some(world) => format!("mcrs — {}", world.display()),
                None => "mcrs".to_owned(),
            },
            mode: window_options::window_mode(self.knobs.fullscreen()),
            position: WindowPosition::Centered(MonitorSelection::Primary),
            window_level: if self.knobs.resolution().is_some() {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            },
            resolution: resolution.map_or_else(WindowResolution::default, |(width, height)| {
                WindowResolution::new(width, height).with_scale_factor_override(1.0)
            }),
            present_mode: window_options::present_mode(self.knobs.vsync()),
            #[cfg(feature = "dev")]
            desired_maximum_frame_latency: self.knobs.frame_latency(),
            ..default()
        }
    }

    fn default_plugins(&self) -> PluginGroupBuilder {
        let mut task_pool_options = bevy::app::TaskPoolOptions::default();
        task_pool_options.async_compute.max_threads = self.knobs.async_threads();
        task_pool_options.async_compute.percent = 1.0;
        task_pool_options.io.max_threads = config::IO_THREADS;
        let plugins = DefaultPlugins
            .set(bevy::app::TaskPoolPlugin { task_pool_options })
            .set(AssetPlugin {
                file_path: self.packs.assets.clone(),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: wgpu_settings().into(),
                ..default()
            })
            .set(LogPlugin {
                custom_layer: tracy_layer,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: (!self.surface.is_scene()).then(|| self.window()),
                exit_condition: if matches!(self.surface, Surface::Window) {
                    ExitCondition::OnAllClosed
                } else {
                    ExitCondition::DontExit
                },
                ..default()
            });
        match self.surface {
            Surface::Window => plugins,
            Surface::Offscreen(_) => plugins.disable::<WinitPlugin>(),
            #[cfg(feature = "scene")]
            Surface::Scene(_) => plugins
                .disable::<WinitPlugin>()
                .add(ScheduleRunnerPlugin::default()),
        }
    }

    fn client_plugins(&self) -> PluginGroupBuilder {
        let plugins = ClientPlugins(self.knobs.clone())
            .build()
            .add_before::<SkyPlugin>(mcrs_minecraft_gui_slots::SlotIconPlugin)
            .add_before::<SkyPlugin>(self.knobs.gui())
            .add_before::<SkyPlugin>(mcrs_minecraft_gui_screen::GuiScreenPlugin);
        let plugins = if self.surface.is_scene() {
            plugins
        } else {
            plugins.add_before::<SkyPlugin>(mcrs_minecraft_gui_render::GuiRenderPlugin)
        };
        plugins.add(ScreenshotPlugin {
            dir: self.knobs.screenshot_dir(),
            capture: self.knobs.capture_path(),
        })
    }

    fn add_capture(&self, app: &mut App) {
        match &self.surface {
            Surface::Window => {}
            Surface::Offscreen(_) => {
                app.add_plugins(OffscreenPlugin {
                    frame_period: self.knobs.offscreen_frame(),
                });
            }
            #[cfg(feature = "scene")]
            Surface::Scene(dir) => {
                app.add_plugins(SceneCapturePlugin {
                    dir: dir.clone(),
                    size: self.knobs.resolution().map_or(SCENE_SIZE, UVec2::from),
                    record: self.knobs.scene_record(),
                });
            }
        }
    }

    fn core_plugins(&self) -> PluginGroupBuilder {
        ClientCorePlugins {
            join: server_address(&self.knobs).map(|server| JoinRequest {
                server,
                username: self.knobs.username(),
                profile_id: None,
                view_distance: self.knobs.view_distance(),
            }),
            account: self.knobs.account(),
        }
        .set(ClientRegistriesPlugin {
            defer_definitions: true,
            local_corpus: Some(DirectoryPacks::new(
                FileAssetReader::get_base_path().join(&self.packs.assets),
                self.packs.vanilla.clone(),
            )),
        })
        .set(ClientChatPlugin {
            command_history: self
                .knobs
                .command_history()
                .or_else(|| (self.game_directory.as_ref()).map(GameDirectory::command_history)),
        })
    }

    #[cfg(feature = "singleplayer")]
    fn add_local_server(&self, app: &mut App) {
        #[cfg(feature = "dev")]
        let extend_server = self.knobs.join_menu_server().unwrap_or(|_| {});
        #[cfg(not(feature = "dev"))]
        let extend_server: fn(&mut App) = |_| {};
        let server = mcrs_minecraft_client_local_server::LocalServerPlugin {
            asset_path: self.packs.assets.clone(),
            data_pack: self.packs.vanilla.clone(),
            ops_file: self.game_directory.as_ref().map(GameDirectory::ops_file),
            username: self.knobs.username(),
            open_to_lan: self.knobs.open_to_lan(),
            world: self.knobs.world_settings(),
            extend_server,
        };
        if let Some(game_directory) = &self.game_directory {
            app.add_plugins(mcrs_minecraft_client_local_server::WorldListPlugin {
                saves: game_directory.saves(),
                server: server.clone(),
            });
        } else {
            app.insert_resource(WorldList::Unavailable(WorldStoreError::Io(
                std::io::ErrorKind::NotFound,
            )));
        }
        app.add_plugins(server);
    }

    fn preselected_world(&self) -> Option<String> {
        if !cfg!(feature = "singleplayer") || self.knobs.server().is_some() {
            return None;
        }
        preselected_world(self.world.as_deref()?, self.game_directory.as_ref())
    }

    fn add_start_state(&self, app: &mut App) {
        if self.knobs.opens_inventory() {
            app.add_observer(open_start_inventory);
        }
        if self.knobs.opens_pause() {
            app.add_systems(Startup, open_start_pause);
        }
        if let Some(start) = self.knobs.start_option_screens() {
            app.insert_resource(start);
        }
        if let Some(rotation) = self.knobs.look_override() {
            app.insert_resource(LookOverride(rotation));
        }
        if let Some(position) = self.knobs.position_override() {
            app.insert_resource(PositionOverride(position));
        }
    }
}

fn wgpu_settings() -> WgpuSettings {
    let wgpu = WgpuSettings {
        features: WgpuFeatures::TIMESTAMP_QUERY,
        ..default()
    };
    #[cfg(not(debug_assertions))]
    let wgpu = {
        use bevy::render::settings::InstanceFlags;
        let mut wgpu = wgpu;
        #[cfg(not(target_os = "windows"))]
        wgpu.instance_flags
            .remove(InstanceFlags::VALIDATION_INDIRECT_CALL);
        wgpu.instance_flags = (wgpu.instance_flags | InstanceFlags::DISCARD_HAL_LABELS).with_env();
        wgpu
    };
    wgpu
}

struct ScreenPlugins {
    worlds: WorldsPlugin,
}

impl PluginGroup for ScreenPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(mcrs_minecraft_gui_hud::GameModeSwitcherPlugin)
            .add(mcrs_minecraft_gui_hud::HudVisibilityPlugin)
            .add(mcrs_minecraft_gui_hud::CrosshairPlugin)
            .add(mcrs_minecraft_gui_hud::ExperienceHudPlugin)
            .add(mcrs_minecraft_gui_hud::HealthHudPlugin)
            .add(mcrs_minecraft_gui_hud::AirHudPlugin)
            .add(mcrs_minecraft_gui_hud::HotbarPlugin)
            .add(mcrs_minecraft_gui_hud::BossBarHudPlugin)
            .add(mcrs_minecraft_gui_hud::TitleHudPlugin)
            .add(DeathScreenPlugin)
            .add(mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin)
            .add(mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin)
            .add(mcrs_minecraft_gui_figure::InventoryFigurePlugin)
            .add(mcrs_minecraft_gui_chat::ChatScreenPlugin)
            .add(mcrs_minecraft_gui_chat::ChatDrawPlugin)
            .add(MenuPlugin)
            .add(MenuDrawPlugin)
            .add(OptionsPlugin)
            .add(PausePlugin)
            .add(TitlePlugin)
            .add(SessionScreensPlugin)
            .add(self.worlds)
    }
}

pub fn run() -> AppExit {
    let utc_offset = time::UtcOffset::current_local_offset().unwrap_or_else(|error| {
        eprintln!("warning: the time zone of the system: {error}; the world list shows UTC");
        time::UtcOffset::UTC
    });
    #[cfg(target_os = "macos")]
    decline_app_nap();
    let arguments = Arguments::read();
    let game_directory = game_directory();
    let knobs = knobs(game_directory.as_ref());
    knobs.validate_screen();
    let data_pack = match mcrs_minecraft_client_jar::vanilla_pack(
        &mcrs_minecraft_client_jar::ClientJar::InstalledOrDownloaded,
        &mcrs_minecraft_client_jar::Progress::default(),
    ) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("error: the vanilla data pack: {error}");
            return AppExit::error();
        }
    };
    let packs = PackRoots {
        assets: AssetPlugin::default().file_path,
        vanilla: data_pack,
    };
    if arguments.headless {
        return run_headless(&knobs, arguments.control, packs);
    }

    let launch = Launch {
        surface: Surface::of(&knobs),
        knobs,
        game_directory,
        world: arguments.world,
        packs,
    };
    let mut app = App::new();
    app.register_asset_source(AssetSourceId::Default, asset_source(&launch.packs));
    vanilla::register(&mut app, Vec::new());
    app.add_plugins(launch.default_plugins())
        .add_plugins(launch.client_plugins())
        .init_resource::<StitchRequests>()
        .add_systems(
            First,
            show_world.run_if(
                any_match_filter::<Added<LocalPlayer>>
                    .or_else(any_component_removed::<LocalPlayer>),
            ),
        )
        .add_systems(Update, load_gui_atlas.run_if(resource_added::<Font>))
        .add_systems(
            Update,
            log_registry_counts.run_if(resource_exists_and_changed::<CurrentRegistries>),
        )
        .add_systems(PostStartup, log_monitors);

    launch.add_capture(&mut app);
    app.add_plugins(launch.core_plugins());
    #[cfg(feature = "singleplayer")]
    launch.add_local_server(&mut app);
    launch.add_start_state(&mut app);
    let preselected = launch.preselected_world();
    app.add_plugins(ScreenPlugins {
        worlds: WorldsPlugin {
            preselected_world: preselected.clone(),
            utc_offset,
            singleplayer: cfg!(feature = "singleplayer"),
        },
    });

    app.add_plugins(ClientTerrainPlugin {
        knobs: launch.knobs.clone(),
        limits: TerrainLimits::NATIVE,
        cull_keys: CullKeys::Bound,
    });
    app.add_plugins((
        OutlineRenderPlugin,
        VanillaOutlineRulePlugin,
        BlockOutlinePlugin,
    ));
    #[cfg(feature = "dev")]
    {
        app.add_plugins(mcrs_minecraft_client_dev::DevPlugin {
            preselected_world: preselected,
            knobs: launch.knobs.dev(),
        });
    }

    #[cfg(feature = "telemetry-tracy")]
    app.add_systems(Last, frame_mark);
    #[cfg(feature = "dev")]
    mcrs_minecraft_client_dev::script_flight(&mut app, launch.knobs.scripted_flight());
    let control = arguments.control.as_deref();
    if !add_control(&mut app, control) {
        return AppExit::error();
    }
    #[cfg(feature = "control")]
    if control.is_some() {
        app.add_plugins(mcrs_minecraft_client::control::ControlStatePlugin);
    }

    app.run()
}

fn run_headless(knobs: &Knobs, control: Option<String>, packs: PackRoots) -> AppExit {
    let Some(server) = server_address(knobs) else {
        eprintln!("--headless needs MCRS_SERVER=<host>:<port>");
        return AppExit::error();
    };
    let mut app = App::new();
    app.add_plugins(HeadlessClientPlugin {
        packs,
        join: JoinRequest {
            server,
            username: knobs.username(),
            profile_id: None,
            view_distance: knobs.view_distance(),
        },
        account: knobs.account(),
    });
    if !add_control(&mut app, control.as_deref()) {
        return AppExit::error();
    }
    app.run()
}

fn add_control(app: &mut App, address: Option<&str>) -> bool {
    let Some(address) = address else {
        return true;
    };
    #[cfg(feature = "control")]
    match mcrs_minecraft_client_control::Control::bind(address) {
        Ok(control) => {
            app.insert_resource(control)
                .add_plugins(mcrs_minecraft_client_control::ControlPlugin);
            true
        }
        Err(error) => {
            eprintln!("--control {address}: {error}");
            false
        }
    }
    #[cfg(not(feature = "control"))]
    {
        let _ = app;
        eprintln!("--control {address}: this client is built without the feature control");
        false
    }
}

#[derive(Default)]
struct Arguments {
    world: Option<PathBuf>,
    control: Option<String>,
    headless: bool,
}

impl Arguments {
    fn read() -> Self {
        let mut arguments = Self::default();
        let mut words = std::env::args_os().skip(1);
        while let Some(word) = words.next() {
            match word.to_str() {
                Some("--headless") => arguments.headless = true,
                Some("--control") => {
                    let Some(address) = words.next().and_then(|word| word.into_string().ok())
                    else {
                        eprintln!("--control needs a socket path");
                        std::process::exit(1);
                    };
                    arguments.control = Some(address);
                }
                _ => arguments.world = Some(world_folder(PathBuf::from(word))),
            }
        }
        arguments
    }
}

fn log_monitors(monitors: Query<(&Monitor, Has<PrimaryMonitor>)>) {
    for (monitor, primary) in &monitors {
        info!(
            name = monitor.name.as_deref().unwrap_or("?"),
            width = monitor.physical_width,
            height = monitor.physical_height,
            hz = monitor.refresh_rate_millihertz.map(|hz| hz as f32 / 1000.0),
            scale = monitor.scale_factor,
            primary,
            "monitor"
        );
    }
}

fn server_address(knobs: &Knobs) -> Option<SocketAddr> {
    let address = knobs.server()?;
    if let Ok(Some(address)) = address.to_socket_addrs().map(|mut a| a.next()) {
        Some(address)
    } else {
        eprintln!("MCRS_SERVER={address}: expected <host>:<port>");
        std::process::exit(1);
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the client binary reads its settings from the environment"
)]
fn knobs(game_directory: Option<&GameDirectory>) -> Knobs {
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        let name = name.into_string().ok()?;
        #[cfg(windows)]
        let name = name.to_ascii_uppercase();
        Some((
            name.strip_prefix("MCRS_")?.to_owned(),
            value.into_string().ok()?,
        ))
    });
    Knobs::new(
        variables,
        std::env::var("MTL_HUD_ENCODER_TIMING_ENABLED").is_ok_and(|on| on != "0"),
        game_directory.map(GameDirectory::options_file),
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "the client binary reads its settings from the environment"
)]
fn game_directory() -> Option<GameDirectory> {
    let directory = GameDirectory::pick(Platform::current(), |name| std::env::var_os(name));
    if directory.is_none() {
        eprintln!(
            "no game directory: set MCRS_GAME_DIR; the options and the command history are not kept"
        );
    }
    directory
}

fn preselected_world(world: &Path, game_directory: Option<&GameDirectory>) -> Option<String> {
    let world = std::fs::canonicalize(world).ok()?;
    let saves = game_directory.and_then(|directory| std::fs::canonicalize(directory.saves()).ok());
    if saves.is_none_or(|saves| world.parent() != Some(saves.as_path())) {
        warn!(world = %world.display(), "the world folder is not in the saves folder, no world is preselected");
        return None;
    }
    world
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn world_folder(path: PathBuf) -> PathBuf {
    if !path.is_dir() {
        eprintln!("not a world folder: {}", path.display());
        std::process::exit(1);
    }
    path
}

fn load_gui_atlas(
    pack: Res<ActiveResourceSet>,
    font: Res<Font>,
    requests: Res<StitchRequests>,
    device: Option<Res<RenderDevice>>,
    commands: Commands,
) {
    let limit = texture_side(device.as_deref());
    mcrs_minecraft_gui_atlas::load_gui_atlas(&pack, &font, &requests, limit, commands);
}

fn log_registry_counts(registries: Res<CurrentRegistries>) {
    fn count<V: mcrs_minecraft_resource::RegistryValue + Send + Sync + 'static>(
        registries: &CurrentRegistries,
    ) -> usize {
        registries
            .registry::<V>()
            .map_or(0, |registry| registry.values().len())
    }
    info!(
        dimension_types = count::<DimensionTypeFile>(&registries),
        biomes = count::<BiomeFile>(&registries),
        timelines = count::<mcrs_minecraft_environment::Timeline>(&registries),
        world_clocks = count::<WorldClock>(&registries),
        "registry assets loaded"
    );
}

fn open_start_pause(mut commands: Commands) {
    commands.spawn(PauseScreen);
}

fn open_start_inventory(
    add: On<Add<Menus>>,
    players: Query<(&Menus, Option<&Abilities>), With<LocalPlayer>>,
    mut commands: Commands,
) {
    let Ok((menus, abilities)) = players.get(add.entity) else {
        return;
    };
    let Some(menu) = menus.open() else {
        return;
    };
    MenuScreenKind::of(menus, abilities).open(commands.entity(menu));
    commands.entity(add.observer()).despawn();
}

#[cfg(target_os = "macos")]
fn decline_app_nap() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
            | NSActivityOptions::LatencyCritical,
        &NSString::from_str("rendering"),
    );
    std::mem::forget(activity);
}

fn show_world(players: Query<(), With<LocalPlayer>>, mut shown: ResMut<WorldShown>) {
    shown.set_if_neq(if players.is_empty() {
        WorldShown::Hidden
    } else {
        WorldShown::Shown
    });
}
