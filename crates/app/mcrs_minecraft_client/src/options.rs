use std::path::{Path, PathBuf};

use bevy::prelude::*;
use mcrs_minecraft_client_camera::{CameraFeelOptions, FovOptions, PerspectiveKeyBind};
use mcrs_minecraft_client_options::{
    CLOUD_DISTANCE_RANGE, ClientOptions, LanguageCode, VIEW_DISTANCE_DEFAULT,
};
use mcrs_minecraft_client_session::RequestedViewDistance;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_container::click_state::ContainerKeyBinds;
use mcrs_minecraft_gui_hud::{ChatKeyBind, ToggleHudKeyBind};
use mcrs_minecraft_gui_options::{
    LanguageCatalog, MenuOptionsSystems, apply_language, code_from_bind_key,
};
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_mesh_block::smooth_light::SmoothLight;
use mcrs_minecraft_render_frame::{Brightness, ImprovedFog, ImprovedTransparency};
use mcrs_minecraft_render_particles::ParticleSettings;
use mcrs_minecraft_render_shadow::ShadowSettings;

use mcrs_minecraft_client_sky::{CloudDistance, Clouds};
use mcrs_minecraft_client_terrain::stream::LightOptions;

pub struct ClientOptionsPlugin {
    pub options: ClientOptions,
    pub stored: ClientOptions,
    pub file: Option<PathBuf>,
    pub gui_scale: Option<u32>,
}

#[derive(Resource)]
struct GuiScaleOverride(Option<u32>);

impl Plugin for ClientOptionsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.options)
            .insert_resource(requested_view_distance(&self.options))
            .insert_resource(GuiScaleOverride(self.gui_scale))
            .add_systems(
                PreUpdate,
                (
                    project_options
                        .after(MenuOptionsSystems)
                        .run_if(resource_changed::<ClientOptions>),
                    project_key_binds
                        .after(MenuOptionsSystems)
                        .run_if(resource_changed::<ClientOptions>),
                    apply_saved_language
                        .after(MenuOptionsSystems)
                        .run_if(resource_added::<ClientLanguage>),
                ),
            );
        #[cfg(not(target_family = "wasm"))]
        {
            use bevy::window::{PrimaryWindow, WindowResized};

            use crate::window_options::{
                FullscreenWatch, WindowFullscreen, project_window_options, read_window_fullscreen,
                reconcile_fullscreen,
            };

            let watched = || not(resource_equals(FullscreenWatch::Idle));
            app.insert_resource(WindowFullscreen(self.options.fullscreen))
                .init_resource::<FullscreenWatch>()
                .add_systems(
                    PreUpdate,
                    (
                        read_window_fullscreen.run_if(watched()),
                        reconcile_fullscreen.run_if(
                            any_with_component::<PrimaryWindow>.and_then(
                                on_message::<WindowResized>
                                    .or_else(resource_changed::<ClientOptions>)
                                    .or_else(resource_changed::<WindowFullscreen>)
                                    .or_else(watched()),
                            ),
                        ),
                        project_window_options.run_if(resource_changed::<ClientOptions>),
                    )
                        .chain()
                        .after(MenuOptionsSystems),
                );
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(path) = &self.file {
            app.add_plugins(mcrs_minecraft_client_options_file::OptionsFilePlugin {
                path: path.clone(),
                stored: self.stored,
            });
        }
    }
}

pub(crate) fn read(path: &Path) -> Result<ClientOptions, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let options: ClientOptions = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    options.validate().map_err(|error| error.to_string())?;
    Ok(options)
}

#[must_use]
fn requested_view_distance(options: &ClientOptions) -> RequestedViewDistance {
    RequestedViewDistance(options.view_distance.unwrap_or(VIEW_DISTANCE_DEFAULT))
}

fn project_options(
    options: Res<ClientOptions>,
    gui_scale: Res<GuiScaleOverride>,
    mut view_distance: ResMut<RequestedViewDistance>,
    fov: Option<ResMut<FovOptions>>,
    feel: Option<ResMut<CameraFeelOptions>>,
    particles: Option<ResMut<ParticleSettings>>,
    shadows: Option<ResMut<ShadowSettings>>,
    light: Option<ResMut<LightOptions>>,
    clouds: Option<ResMut<Clouds>>,
    cloud_distance: Option<ResMut<CloudDistance>>,
    brightness: Option<ResMut<Brightness>>,
    improved_transparency: Option<ResMut<ImprovedTransparency>>,
    improved_fog: Option<ResMut<ImprovedFog>>,
    gui: Option<ResMut<GuiConfig>>,
) {
    view_distance.set_if_neq(requested_view_distance(&options));
    if let Some(mut fov) = fov {
        fov.set_if_neq(FovOptions {
            fov: options.fov,
            effect_scale: options.fov_effect_scale,
        });
    }
    if let Some(mut feel) = feel {
        feel.set_if_neq(CameraFeelOptions {
            view_bobbing: options.view_bobbing,
            damage_tilt: options.damage_tilt,
        });
    }
    if let Some(mut particles) = particles {
        particles.set_if_neq(ParticleSettings {
            level: options.particles,
        });
    }
    if let Some(mut shadows) = shadows {
        shadows.set_if_neq(ShadowSettings {
            enabled: options.entity_shadows,
        });
    }
    if let Some(mut light) = light {
        light.set_if_neq(LightOptions {
            smooth_light: if options.smooth_light {
                SmoothLight::On
            } else {
                SmoothLight::Off
            },
        });
    }
    if let Some(mut clouds) = clouds {
        clouds.set_if_neq(options.clouds.into());
    }
    if let Some(mut cloud_distance) = cloud_distance {
        cloud_distance.set_if_neq(CloudDistance(
            options
                .cloud_distance
                .clamp(*CLOUD_DISTANCE_RANGE.start(), *CLOUD_DISTANCE_RANGE.end()),
        ));
    }
    if let Some(brightness) = brightness {
        brightness
            .map_unchanged(|brightness| &mut brightness.0)
            .set_if_neq(options.brightness);
    }
    if let Some(mut improved_transparency) = improved_transparency {
        improved_transparency.set_if_neq(ImprovedTransparency(options.improved_transparency));
    }
    if let Some(mut improved_fog) = improved_fog {
        improved_fog.set_if_neq(ImprovedFog(options.improved_fog));
    }
    if let Some(gui) = gui {
        gui.map_unchanged(|config| &mut config.scale)
            .set_if_neq(gui_scale.0.unwrap_or(options.gui_scale));
    }
}

fn project_key_binds(
    options: Res<ClientOptions>,
    perspective: Option<ResMut<PerspectiveKeyBind>>,
    toggle_hud: Option<ResMut<ToggleHudKeyBind>>,
    chat: Option<ResMut<ChatKeyBind>>,
    container: Option<ResMut<ContainerKeyBinds>>,
) {
    let binds = options.key_binds;
    if let Some(mut perspective) = perspective {
        perspective.set_if_neq(PerspectiveKeyBind(code_from_bind_key(
            binds.toggle_perspective,
        )));
    }
    if let Some(mut toggle_hud) = toggle_hud {
        toggle_hud.set_if_neq(ToggleHudKeyBind(code_from_bind_key(binds.toggle_hud)));
    }
    if let Some(mut chat) = chat {
        chat.set_if_neq(ChatKeyBind(code_from_bind_key(binds.chat)));
    }
    if let Some(mut container) = container {
        container.set_if_neq(ContainerKeyBinds {
            inventory: code_from_bind_key(binds.inventory),
            drop: code_from_bind_key(binds.drop),
            swap_hands: code_from_bind_key(binds.swap_hands),
            chat: code_from_bind_key(binds.chat),
        });
    }
}

fn apply_saved_language(
    options: Res<ClientOptions>,
    mut catalog: Option<ResMut<LanguageCatalog>>,
    mut language: ResMut<ClientLanguage>,
) {
    if options.language == LanguageCode::EN_US {
        return;
    }
    if let Some(ref mut catalog) = catalog {
        if catalog.index().is_none() {
            **catalog = LanguageCatalog::discover();
        }
        apply_language(options.language, catalog.index(), &mut language);
    } else {
        let index = mcrs_minecraft_client_jar::LocalAssetIndex::discover();
        apply_language(options.language, index.as_ref(), &mut language);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResized};
    use bevy::winit::{UpdateMode, WinitSettings};

    use mcrs_minecraft_client_camera::{CameraPlugin, PlayerCamera};
    use mcrs_minecraft_client_capture::ScreenshotKeyBind;
    use mcrs_minecraft_client_options::BindKey;
    use mcrs_minecraft_client_session::ChunkCacheRadius;
    use mcrs_minecraft_render_terrain::RenderDistance;

    use super::*;
    use crate::window_options::{FULLSCREEN_GRACE, FullscreenWatch, WindowFullscreen, window_mode};

    const FRAME: Duration = Duration::from_millis(100);

    fn primary_window(world: &World) -> &Window {
        world
            .try_query_filtered::<&Window, With<PrimaryWindow>>()
            .and_then(|mut windows| windows.single(world).ok())
            .unwrap()
    }

    fn frame_limit(world: &World) -> UpdateMode {
        let settings = world.resource::<WinitSettings>();
        assert_eq!(settings.focused_mode, settings.unfocused_mode);
        settings.focused_mode
    }

    fn app_with(options: ClientOptions, gui_scale: Option<u32>) -> App {
        let mut app = App::new();
        app.init_resource::<FovOptions>()
            .init_resource::<LightOptions>()
            .init_resource::<Clouds>()
            .init_resource::<CloudDistance>()
            .init_resource::<PerspectiveKeyBind>()
            .init_resource::<ToggleHudKeyBind>()
            .init_resource::<ChatKeyBind>()
            .init_resource::<ContainerKeyBinds>()
            .init_resource::<ScreenshotKeyBind>()
            .init_resource::<Brightness>()
            .init_resource::<ImprovedTransparency>()
            .init_resource::<ImprovedFog>()
            .insert_resource(GuiConfig {
                scale: 0,
                cursor: None,
                frozen_ticks: None,
                advanced_tooltips: false,
            })
            .init_resource::<WinitSettings>()
            .init_resource::<Time<Real>>()
            .add_message::<WindowResized>()
            .add_plugins(ClientOptionsPlugin {
                options,
                stored: options,
                file: None,
                gui_scale,
            });
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        app
    }

    fn grace_frames() -> u32 {
        u32::try_from(FULLSCREEN_GRACE.as_millis() / FRAME.as_millis()).unwrap()
    }

    fn run_frames(app: &mut App, frames: u32) {
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(FRAME);
            app.update();
        }
    }

    fn option_fullscreen(app: &App) -> bool {
        app.world().resource::<ClientOptions>().fullscreen
    }

    fn set_window_fullscreen(app: &mut App, fullscreen: bool) {
        app.world_mut()
            .resource_mut::<WindowFullscreen>()
            .map_unchanged(|window| &mut window.0)
            .set_if_neq(fullscreen);
    }

    fn assert_rests_at(app: &mut App, fullscreen: bool) {
        let changed = app.world().resource_ref::<ClientOptions>().last_changed();
        run_frames(app, 2 * grace_frames());
        assert_eq!(option_fullscreen(app), fullscreen);
        assert_eq!(primary_window(app.world()).mode, window_mode(fullscreen));
        assert_eq!(
            app.world().resource_ref::<ClientOptions>().last_changed(),
            changed,
            "the options change no more"
        );
        assert_eq!(
            *app.world().resource::<FullscreenWatch>(),
            FullscreenWatch::Idle
        );
    }

    fn idle_app(fullscreen: bool) -> App {
        let mut options = ClientOptions::default();
        options.fullscreen = fullscreen;
        let mut app = app_with(options, None);
        run_frames(&mut app, grace_frames());
        app
    }

    #[test]
    fn a_change_of_the_window_by_the_system_reaches_the_option_in_that_frame() {
        for system_fullscreen in [true, false] {
            let mut app = idle_app(!system_fullscreen);
            set_window_fullscreen(&mut app, system_fullscreen);
            run_frames(&mut app, 1);
            assert_eq!(option_fullscreen(&app), system_fullscreen);
            assert_rests_at(&mut app, system_fullscreen);
        }
    }

    #[test]
    fn a_switch_that_the_window_follows_within_the_grace_period_changes_nothing_more() {
        for delay in [1, grace_frames() - 1] {
            let mut app = idle_app(false);
            app.world_mut()
                .resource_mut::<ClientOptions>()
                .map_unchanged(|options| &mut options.fullscreen)
                .set_if_neq(true);
            run_frames(&mut app, delay);
            assert!(option_fullscreen(&app), "delay {delay}");
            set_window_fullscreen(&mut app, true);
            assert_rests_at(&mut app, true);
        }
    }

    #[test]
    fn a_switch_that_the_window_never_follows_gives_the_option_the_window_state_once() {
        let mut app = idle_app(false);
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|options| &mut options.fullscreen)
            .set_if_neq(true);
        run_frames(&mut app, grace_frames());
        assert!(option_fullscreen(&app), "the switch is still in flight");
        run_frames(&mut app, 1);
        assert!(!option_fullscreen(&app));
        assert_rests_at(&mut app, false);
    }

    #[test]
    fn the_start_up_options_and_a_later_change_reach_each_projection() {
        let mut options = ClientOptions::default();
        options.fov = 80;
        let mut app = app_with(options, None);
        assert_eq!(app.world().resource::<FovOptions>().fov, 80);
        assert_eq!(
            primary_window(app.world()).present_mode,
            PresentMode::AutoNoVsync
        );

        let cases: [(fn(&mut ClientOptions), fn(&World) -> bool); 17] = [
            (
                |options| options.fov = 90,
                |world| world.resource::<FovOptions>().fov == 90,
            ),
            (
                |options| options.brightness = 1.0,
                |world| world.resource::<Brightness>().0 == 1.0,
            ),
            (
                |options| options.gui_scale = 3,
                |world| world.resource::<GuiConfig>().scale == 3,
            ),
            (
                |options| options.smooth_light = false,
                |world| world.resource::<LightOptions>().smooth_light == SmoothLight::Off,
            ),
            (
                |options| options.clouds = false,
                |world| *world.resource::<Clouds>() == Clouds::Off,
            ),
            (
                |options| options.cloud_distance = 32,
                |world| *world.resource::<CloudDistance>() == CloudDistance(32),
            ),
            (
                |options| options.key_binds.toggle_perspective = BindKey::KeyV,
                |world| {
                    *world.resource::<PerspectiveKeyBind>()
                        == PerspectiveKeyBind(Some(KeyCode::KeyV))
                },
            ),
            (
                |options| options.key_binds.toggle_hud = BindKey::F6,
                |world| {
                    *world.resource::<ToggleHudKeyBind>() == ToggleHudKeyBind(Some(KeyCode::F6))
                },
            ),
            (
                |options| options.key_binds.chat = BindKey::KeyY,
                |world| {
                    *world.resource::<ChatKeyBind>() == ChatKeyBind(Some(KeyCode::KeyY))
                        && world.resource::<ContainerKeyBinds>().chat == Some(KeyCode::KeyY)
                },
            ),
            (
                |options| {
                    options.key_binds.inventory = BindKey::KeyI;
                    options.key_binds.drop = BindKey::KeyG;
                    options.key_binds.swap_hands = BindKey::KeyH;
                },
                |world| {
                    let binds = *world.resource::<ContainerKeyBinds>();
                    binds.inventory == Some(KeyCode::KeyI)
                        && binds.drop == Some(KeyCode::KeyG)
                        && binds.swap_hands == Some(KeyCode::KeyH)
                },
            ),
            (
                |options| options.key_binds.screenshot = BindKey::F9,
                |world| {
                    *world.resource::<ScreenshotKeyBind>() == ScreenshotKeyBind(Some(KeyCode::F9))
                },
            ),
            (
                |options| options.improved_transparency = true,
                |world| world.resource::<ImprovedTransparency>().0,
            ),
            (
                |options| options.improved_fog = false,
                |world| !world.resource::<ImprovedFog>().0,
            ),
            (
                |options| options.vsync = true,
                |world| primary_window(world).present_mode == PresentMode::Fifo,
            ),
            (
                |options| options.fullscreen = true,
                |world| {
                    primary_window(world).mode
                        == WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
                },
            ),
            (
                |options| options.max_framerate = 60,
                |world| {
                    frame_limit(world)
                        == UpdateMode::Reactive {
                            wait: Duration::from_secs(1) / 60,
                            react_to_device_events: false,
                            react_to_user_events: false,
                            react_to_window_events: false,
                        }
                },
            ),
            (
                |options| options.max_framerate = 260,
                |world| frame_limit(world) == UpdateMode::Continuous,
            ),
        ];
        for (index, (change, projected)) in cases.into_iter().enumerate() {
            change(&mut app.world_mut().resource_mut::<ClientOptions>());
            app.update();
            assert!(projected(app.world()), "case {index}");
        }
    }

    #[test]
    fn a_gui_scale_of_the_plugin_wins_over_the_options_and_stays_out_of_them() {
        let mut app = app_with(ClientOptions::default(), Some(2));
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|options| &mut options.gui_scale)
            .set_if_neq(3);
        app.update();
        assert_eq!(app.world().resource::<GuiConfig>().scale, 2);
        assert_eq!(app.world().resource::<ClientOptions>().gui_scale, 3);
    }

    fn camera_far(app: &mut App) -> f32 {
        let mut cameras = app
            .world_mut()
            .query_filtered::<&Projection, With<PlayerCamera>>();
        match cameras.single(app.world()).unwrap() {
            Projection::Perspective(perspective) => perspective.far,
            other => panic!("the player camera has a perspective projection, not {other:?}"),
        }
    }

    fn render_distance_of(app: &App) -> u8 {
        app.world().resource::<RenderDistance>().0
    }

    #[test]
    fn render_distance_and_far_plane_follow_option_capped_by_server() {
        enum Change {
            Requested(u8),
            ServerRadius(i32),
        }
        let mut options = ClientOptions::default();
        options.view_distance = Some(12);
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins((
                ClientOptionsPlugin {
                    options,
                    stored: options,
                    file: None,
                    gui_scale: None,
                },
                CameraPlugin,
            ));
        let connection = app.world_mut().spawn(ChunkCacheRadius(10)).id();
        app.update();
        assert_eq!(render_distance_of(&app), 10, "o = 12 with v = 10");
        assert_eq!(
            camera_far(&mut app),
            2048.0,
            "r = 10 is inside the cloud range"
        );

        for (change, distance, far) in [
            (Change::Requested(96), 10, 2048.0),
            (Change::ServerRadius(0), 96, 6144.0),
            (Change::Requested(40), 40, 2560.0),
            (Change::ServerRadius(36), 36, 2304.0),
            (Change::Requested(2), 2, 2048.0),
        ] {
            match change {
                Change::Requested(columns) => {
                    app.world_mut()
                        .resource_mut::<ClientOptions>()
                        .map_unchanged(|options| &mut options.view_distance)
                        .set_if_neq(Some(columns));
                }
                Change::ServerRadius(radius) => {
                    app.world_mut()
                        .entity_mut(connection)
                        .insert(ChunkCacheRadius(radius));
                }
            }
            app.update();
            assert_eq!(render_distance_of(&app), distance);
            assert_eq!(camera_far(&mut app), far);
        }
    }

    #[test]
    fn without_client_options_the_render_distance_and_the_far_plane_keep_the_default() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins(CameraPlugin);
        app.world_mut().spawn(ChunkCacheRadius(4));
        app.update();
        assert_eq!(render_distance_of(&app), VIEW_DISTANCE_DEFAULT);
        assert_eq!(
            camera_far(&mut app),
            2048.0,
            "the default render distance is 32"
        );
    }
}
