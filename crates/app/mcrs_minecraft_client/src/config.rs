use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "dev")]
use std::num::NonZeroU32;

use crate::options;
use bevy::app::App;
use bevy::ecs::resource::Resource;
use bevy::math::UVec2;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_client_capture::OFFSCREEN_FRAME;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_client_connection::ClientAccount;
#[cfg(all(feature = "dev", not(target_family = "wasm")))]
use mcrs_minecraft_client_dev::Guard;
#[cfg(feature = "dev")]
use mcrs_minecraft_client_dev::{DevKnobs, Flight};
use mcrs_minecraft_client_options::{ClientOptions, VIEW_DISTANCE_DEFAULT, VIEW_DISTANCE_RANGE};
use mcrs_minecraft_client_terrain::cave::CaveCull;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiScenePlugin;
use mcrs_minecraft_gui_session::StartOptions;
#[cfg(all(feature = "dev", feature = "singleplayer", not(target_family = "wasm")))]
use mcrs_minecraft_menu_key::menu_keys::MenuType;
#[cfg(feature = "dev")]
use mcrs_minecraft_mesh_format::DrawKind;
use mcrs_minecraft_motion_state::Rotation;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_network::join::AccessToken;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_protocol::uuid::Uuid;
#[cfg(feature = "dev")]
use mcrs_minecraft_render::sky::SkyEffects;
use mcrs_minecraft_render_sprites::SpriteBudget;
use mcrs_minecraft_render_terrain::{Budget, FACE_BYTES, MODEL_BYTES, QUAD_BYTES, Uploads};

#[cfg(not(target_family = "wasm"))]
const QUAD_MB_PER_FILE: usize = 192;
#[cfg(not(target_family = "wasm"))]
const MODEL_MB_PER_FILE: usize = 640;
#[cfg(not(target_family = "wasm"))]
const FACE_MB_PER_FILE: usize = 512;
#[cfg(target_family = "wasm")]
const QUAD_MB_PER_FILE: usize = 32;
#[cfg(target_family = "wasm")]
const MODEL_MB_PER_FILE: usize = 208;
#[cfg(target_family = "wasm")]
const FACE_MB_PER_FILE: usize = 80;

const SCREENSHOT_DIR: &str = "screenshots";

const CAPTURE_SIZE: UVec2 = UVec2::new(1280, 720);

const OFFSCREEN_EXPECTED: &str = "expected <width>x<height> in pixels, each above 0";

const UPLOAD_TIME: Duration = Duration::from_millis(2);

#[cfg(not(target_family = "wasm"))]
const UPLOAD_MB: usize = 16;
#[cfg(target_family = "wasm")]
const UPLOAD_MB: usize = 4;

#[cfg(not(target_family = "wasm"))]
fn async_compute_threads() -> usize {
    bevy::tasks::available_parallelism()
        .saturating_sub(1)
        .max(4)
}

#[cfg(not(target_family = "wasm"))]
pub const IO_THREADS: usize = 2;
#[cfg(target_family = "wasm")]
pub const IO_THREADS: usize = 1;

#[cfg(target_family = "wasm")]
fn async_compute_threads() -> usize {
    1
}

#[cfg(not(target_family = "wasm"))]
const MESH_IN_FLIGHT: usize = 2048;
#[cfg(not(target_family = "wasm"))]
const MESH_PER_FRAME: usize = 2048;
#[cfg(target_family = "wasm")]
const MESH_IN_FLIGHT: usize = 128;
#[cfg(target_family = "wasm")]
const MESH_PER_FRAME: usize = 32;

const MAX_VIEW_DISTANCE: u8 = *VIEW_DISTANCE_RANGE.end();

#[derive(Resource, Clone, Default)]
pub struct Knobs {
    values: Arc<HashMap<String, String>>,
    options: ClientOptions,
    stored_options: ClientOptions,
    options_file: Option<PathBuf>,
    overlay_times_encoders: bool,
}

struct RedactedValues<'a>(&'a HashMap<String, String>);

impl std::fmt::Debug for RedactedValues<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut entries = formatter.debug_map();
        for (name, value) in self.0 {
            if name == "ACCESS_TOKEN" {
                entries.entry(name, &"<redacted>");
            } else {
                entries.entry(name, value);
            }
        }
        entries.finish()
    }
}

impl std::fmt::Debug for Knobs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Knobs")
            .field("values", &RedactedValues(&self.values))
            .field("options", &self.options)
            .field("stored_options", &self.stored_options)
            .field("options_file", &self.options_file)
            .field("overlay_times_encoders", &self.overlay_times_encoders)
            .finish()
    }
}

impl Knobs {
    pub fn new(
        values: impl IntoIterator<Item = (String, String)>,
        overlay_times_encoders: bool,
        default_options_file: Option<PathBuf>,
    ) -> Self {
        let mut map = HashMap::new();
        for (name, value) in values {
            map.entry(name).or_insert(value);
        }
        let options_file = map
            .get("OPTIONS")
            .map(PathBuf::from)
            .or(default_options_file);
        let mut knobs = Self {
            values: Arc::new(map),
            options: ClientOptions::default(),
            stored_options: ClientOptions::default(),
            options_file,
            overlay_times_encoders,
        };
        knobs.stored_options = knobs.file_options();
        knobs.options = knobs.start_options(knobs.stored_options);
        knobs
    }

    fn start_options(&self, mut options: ClientOptions) -> ClientOptions {
        options.view_distance = self
            .parsed(
                "VIEW",
                |columns| VIEW_DISTANCE_RANGE.contains(columns),
                format_args!("expected a render distance from 2 to {MAX_VIEW_DISTANCE} columns"),
            )
            .or(options.view_distance);
        options.vsync = self.flag("VSYNC").unwrap_or(options.vsync);
        options.fullscreen =
            self.flag("FULLSCREEN").unwrap_or(options.fullscreen) && self.resolution().is_none();
        options
    }

    fn file_options(&self) -> ClientOptions {
        let Some(path) = &self.options_file else {
            return ClientOptions::default();
        };
        if self.knob("OPTIONS").is_none() && matches!(path.try_exists(), Ok(false)) {
            return ClientOptions::default();
        }
        match options::read(path) {
            Ok(options) => options,
            Err(error) => reject("OPTIONS", &path.display().to_string(), error).unwrap_or_default(),
        }
    }

    pub(crate) fn of(app: &App) -> Self {
        app.world()
            .get_resource::<Self>()
            .expect("the app holds its Knobs before the client plugins are added")
            .clone()
    }

    pub(crate) fn knob(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn view_distance(&self) -> u8 {
        self.options.view_distance.unwrap_or(VIEW_DISTANCE_DEFAULT)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn account(&self) -> Option<ClientAccount> {
        let token = self.knob("ACCESS_TOKEN")?.trim();
        if token.is_empty() {
            return None;
        }
        let spec = self.knob("PROFILE_ID").unwrap_or_default();
        let profile_id = accepts(spec, |_: &Uuid| true).or_else(|| {
            reject(
                "PROFILE_ID",
                spec,
                "the access token needs the profile id of its account, as a uuid",
            )
        })?;
        Some(ClientAccount {
            profile_id,
            access_token: AccessToken::new(token),
        })
    }

    pub fn username(&self) -> String {
        self.knob("USERNAME").unwrap_or("Player").to_owned()
    }

    pub fn command_history(&self) -> Option<std::path::PathBuf> {
        self.knob("HISTORY").map(std::path::PathBuf::from)
    }

    pub fn server(&self) -> Option<&str> {
        self.knob("SERVER")
    }

    #[cfg(target_family = "wasm")]
    pub fn server_certificate(&self) -> Option<&str> {
        self.knob("CERT")
    }

    pub fn upload_budget(&self) -> usize {
        self.knob("UPLOAD")
            .and_then(|megabytes| megabytes.parse::<usize>().ok())
            .unwrap_or(UPLOAD_MB)
            << 20
    }

    pub fn arena_budget(&self) -> (usize, usize, usize) {
        let default = (QUAD_MB_PER_FILE, MODEL_MB_PER_FILE, FACE_MB_PER_FILE);
        let Some(spec) = self.knob("ARENA") else {
            return default;
        };
        if let [quads, models, faces] = numbers(spec)[..] {
            (quads.max(1), models.max(1), faces.max(1))
        } else {
            eprintln!("MCRS_ARENA needs three sizes in megabytes: quads,models,faces");
            default
        }
    }

    pub(crate) fn flag(&self, name: &str) -> Option<bool> {
        match self.knob(name).map(str::trim)? {
            "0" | "false" | "off" | "no" => Some(false),
            "1" | "true" | "on" | "yes" => Some(true),
            other => {
                eprintln!("MCRS_{name}={other} takes 0 or 1");
                None
            }
        }
    }

    pub fn fullscreen(&self) -> bool {
        self.options.fullscreen
    }

    #[cfg(all(feature = "singleplayer", not(target_family = "wasm")))]
    pub fn open_to_lan(&self) -> bool {
        self.flag("OPEN_TO_LAN") == Some(true)
    }

    #[cfg(all(feature = "singleplayer", not(target_family = "wasm")))]
    pub fn world_settings(&self) -> mcrs_minecraft_server_settings::WorldSettings {
        mcrs_minecraft_server_settings::WorldSettings::read(
            |name| self.knob(name).map(str::to_owned),
            |error| eprintln!("{error}"),
        )
    }

    pub fn gpu_hot(&self) -> Option<u32> {
        self.parsed(
            "GPU_HOT",
            |&workgroups| workgroups > 0,
            "expected a workgroup count above zero",
        )
    }

    pub fn pass_timestamps(&self) -> bool {
        !self.overlay_times_encoders && self.knob("PROBE").is_none_or(|on| on != "0")
    }

    pub fn always_time_passes(&self) -> bool {
        self.knob("PROBE").is_some_and(|on| on == "1") || self.knob("CAPTURE").is_some()
    }

    pub fn resolution(&self) -> Option<(u32, u32)> {
        self.pair("RESOLUTION", 'x', "expected <width>x<height> in pixels")
    }

    pub fn vsync(&self) -> bool {
        self.options.vsync
    }

    pub fn chunk_map(&self) -> bool {
        self.flag("CHUNK_MAP") == Some(true)
    }

    pub fn light_levels(&self) -> bool {
        self.flag("LIGHT_LEVELS") == Some(true)
    }

    pub fn async_threads(&self) -> usize {
        self.parsed_or("ASYNC", async_compute_threads())
    }

    pub fn mesh_per_frame(&self) -> usize {
        self.parsed_or("MESH", MESH_PER_FRAME)
    }

    pub fn mesh_in_flight(&self) -> usize {
        self.parsed_or("MESH_FLIGHT", MESH_IN_FLIGHT)
    }

    pub fn stats_interval(&self) -> Option<f32> {
        self.seconds("STATS").map(|interval| interval.as_secs_f32())
    }

    fn seconds(&self, name: &str) -> Option<std::time::Duration> {
        let spec = self.knob(name)?;
        match spec
            .trim()
            .parse()
            .map(std::time::Duration::try_from_secs_f32)
        {
            Ok(Ok(interval)) => Some(interval),
            _ => reject(name, spec, "takes seconds, a number not below 0"),
        }
    }

    pub fn capture_path(&self) -> Option<std::path::PathBuf> {
        let spec = self.knob("CAPTURE")?;
        let path = std::path::PathBuf::from(&spec);
        if path.extension().is_some_and(|extension| extension == "png") {
            Some(path)
        } else {
            reject("CAPTURE", spec, "expected a path ending in .png")
        }
    }

    pub fn screenshot_dir(&self) -> PathBuf {
        self.knob("SCREENSHOT_DIR")
            .map_or_else(|| PathBuf::from(SCREENSHOT_DIR), PathBuf::from)
    }

    pub fn offscreen(&self) -> Option<UVec2> {
        if self.knob("OFFSCREEN").is_none() {
            let size = self
                .resolution()
                .map_or(CAPTURE_SIZE, |(width, height)| UVec2::new(width, height));
            return self.knob("CAPTURE").map(|_| size);
        }
        let (width, height) = self.pair("OFFSCREEN", 'x', OFFSCREEN_EXPECTED)?;
        if width == 0 || height == 0 {
            return reject("OFFSCREEN", self.knob("OFFSCREEN")?, OFFSCREEN_EXPECTED);
        }
        Some(UVec2::new(width, height))
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn offscreen_frame(&self) -> Duration {
        let Some(spec) = self.knob("OFFSCREEN_FPS") else {
            return OFFSCREEN_FRAME;
        };
        match spec.trim().parse::<f64>() {
            Ok(fps) if fps.is_finite() && fps > 0.0 => {
                if let Some(period) = Duration::try_from_secs_f64(1.0 / fps)
                    .ok()
                    .filter(|period| !period.is_zero())
                {
                    return period;
                }
            }
            _ => {}
        }
        eprintln!(
            "{}={spec}: expected frames per second above 0",
            spelled("OFFSCREEN_FPS")
        );
        OFFSCREEN_FRAME
    }

    #[cfg(all(feature = "scene", not(target_family = "wasm")))]
    pub fn scene_dir(&self) -> Option<PathBuf> {
        self.knob("SCENE_DIR").map(PathBuf::from)
    }

    #[cfg(all(feature = "scene", not(target_family = "wasm")))]
    pub fn scene_record(&self) -> Option<PathBuf> {
        self.knob("SCENE_RECORD").map(PathBuf::from)
    }

    pub fn options(&self) -> ClientOptions {
        self.options
    }

    pub(crate) fn stored_options(&self) -> ClientOptions {
        self.stored_options
    }

    pub fn options_file(&self) -> Option<PathBuf> {
        self.options_file.clone()
    }

    pub fn occlusion(&self) -> bool {
        self.flag("OCCLUSION") != Some(false)
    }

    pub fn cave(&self) -> bool {
        self.flag("CAVE") != Some(false)
    }

    pub(crate) fn parsed<T: std::str::FromStr>(
        &self,
        name: &str,
        check: impl FnOnce(&T) -> bool,
        expected: impl std::fmt::Display,
    ) -> Option<T> {
        let spec = self.knob(name)?;
        accepts(spec, check).or_else(|| reject(name, spec, expected))
    }

    fn parsed_or(&self, name: &str, default: usize) -> usize {
        self.knob(name)
            .and_then(|spec| spec.trim().parse().ok())
            .unwrap_or(default)
    }

    pub(crate) fn pair<T: std::str::FromStr>(
        &self,
        name: &str,
        separator: char,
        expected: &str,
    ) -> Option<(T, T)> {
        let spec = self.knob(name)?;
        spec.split_once(separator)
            .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
            .or_else(|| reject(name, spec, expected))
    }

    pub fn look_override(&self) -> Option<Rotation> {
        self.pair("LOOK", ',', "expected <yaw>,<pitch> in degrees")
            .map(|(yaw, pitch)| Rotation::new(yaw, pitch))
    }

    pub fn position_override(&self) -> Option<bevy::math::DVec3> {
        let spec = self.knob("POS")?;
        let coordinates: Option<Vec<f64>> = spec
            .split(',')
            .map(|part| {
                part.trim()
                    .parse()
                    .ok()
                    .filter(|value: &f64| value.is_finite())
            })
            .collect();
        match coordinates.as_deref() {
            Some(&[x, y, z]) => Some(bevy::math::DVec3::new(x, y, z)),
            _ => reject("POS", spec, "expected <x>,<y>,<z> in blocks"),
        }
    }

    pub fn gui_scale(&self) -> Option<u32> {
        self.parsed("GUI_SCALE", |_| true, "expected a whole GUI scale")
    }

    pub fn gui(&self) -> GuiScenePlugin {
        GuiScenePlugin {
            config: GuiConfig {
                cursor: self.gui_cursor(),
                ..GuiConfig::default()
            },
        }
    }

    #[must_use]
    pub fn opens_inventory(&self) -> bool {
        self.knob("SCREEN") == Some("inventory")
    }

    #[must_use]
    pub fn opens_pause(&self) -> bool {
        self.knob("SCREEN") == Some("pause")
    }

    #[must_use]
    pub fn start_option_screens(&self) -> Option<StartOptions> {
        match self.knob("SCREEN") {
            Some("options") => Some(StartOptions::Options),
            Some("video") => Some(StartOptions::VideoSettings),
            Some("accessibility") => Some(StartOptions::AccessibilitySettings),
            _ => None,
        }
    }

    pub fn validate_screen(&self) {
        match self.knob("SCREEN") {
            None
            | Some("title" | "inventory" | "pause" | "options" | "video" | "accessibility") => {}
            Some(other) => {
                reject::<()>(
                    "SCREEN",
                    other,
                    "expected title, inventory, pause, options, video or accessibility",
                );
            }
        }
    }

    pub fn gui_cursor(&self) -> Option<bevy::math::IVec2> {
        self.pair("CURSOR", ',', "expected <x>,<y> in GUI units")
            .map(|(x, y)| bevy::math::IVec2::new(x, y))
    }

    pub fn terrain(&self, limits: TerrainLimits) -> (Arc<Budget>, Uploads, CaveCull) {
        let (quad_mb, model_mb, face_mb) = self.arena_budget();
        let budget = Arc::new(Budget {
            quads: quad_mb * limits.arena_scale * 1_000_000 / QUAD_BYTES,
            models: model_mb * limits.arena_scale * 1_000_000 / MODEL_BYTES,
            faces: face_mb * limits.arena_scale * 1_000_000 / FACE_BYTES,
            groups: limits.groups,
            sections: limits.sections,
            upload_time: UPLOAD_TIME,
            sprites: SpriteBudget {
                upload: self.upload_budget(),
            },
        });

        bevy::log::info!(
            quad_mb = (budget.quads * QUAD_BYTES) / 1_000_000,
            model_mb = (budget.models * MODEL_BYTES) / 1_000_000,
            face_mb = (budget.faces * FACE_BYTES) / 1_000_000,
            "meshing the columns the server sends"
        );

        let cave = CaveCull::new(budget.sections, self.cave());
        (budget, Uploads::default(), cave)
    }
}

#[cfg(feature = "dev")]
impl Knobs {
    pub fn dev(&self) -> DevKnobs {
        DevKnobs {
            play_at_start: self.flag("PLAY") == Some(true),
            raster_fraction: self.raster_fraction(),
            draw_mask: self.draw_mask(),
            sky_draws_only: self.sky_draws_only(),
            #[cfg(target_os = "macos")]
            gputrace_path: self.knob("GPUTRACE").map(str::to_owned),
            #[cfg(not(target_family = "wasm"))]
            light_guard: guard(self.knob("LIGHT_GUARD")),
            #[cfg(not(target_family = "wasm"))]
            chunk_guard: guard(self.knob("CHUNK_GUARD")),
            #[cfg(not(target_family = "wasm"))]
            hot_clocks: self.flag("HOT") == Some(true),
            #[cfg(not(target_family = "wasm"))]
            monitor_primary: self.knob("MONITOR").map(str::trim) == Some("primary"),
            census_interval: self.seconds("CENSUS"),
            #[cfg(feature = "telemetry-tracy")]
            tracy_preview: self.flag("TRACY_PREVIEW") == Some(true),
            upload_budget: self.upload_budget(),
        }
    }

    #[cfg(all(feature = "singleplayer", not(target_family = "wasm")))]
    pub fn join_menu_server(&self) -> Option<fn(&mut App)> {
        let spec = self.knob("MENU")?;
        MenuType::read(spec.trim())
            .and_then(mcrs_minecraft_client_dev::join_menu_server)
            .or_else(|| {
                reject(
                    "MENU",
                    spec,
                    "expected a generic menu type such as generic_9x3 or hopper",
                )
            })
    }

    pub fn frame_latency(&self) -> Option<NonZeroU32> {
        self.parsed("LATENCY", |_| true, "expected a frame count above zero")
    }

    pub fn scripted_flight(&self) -> Option<Flight> {
        let speed = self.parsed(
            "FLY",
            |&speed| speed > 0.0,
            "expected a flying speed above zero",
        )?;
        Some(Flight {
            speed,
            turn_after: self.parsed(
                "TURN",
                |&seconds| seconds > 0.0,
                "expected seconds above zero",
            ),
        })
    }

    fn raster_fraction(&self) -> Option<f32> {
        let spec = self.knob("RASTER")?;
        match spec.trim().parse::<f32>() {
            Ok(fraction) if (0.0..=1.0).contains(&fraction) && fraction > 0.0 => Some(fraction),
            _ => {
                eprintln!("MCRS_RASTER takes a fraction between 0 and 1");
                None
            }
        }
    }

    fn draw_mask(&self) -> Option<u32> {
        let spec = self.knob("DRAWS")?;
        let mut mask = 0;
        for name in spec.split(',') {
            match name.trim().parse::<u32>() {
                Ok(draw) if (draw as usize) < DrawKind::COUNT => mask |= 1 << draw,
                _ => eprintln!("MCRS_DRAWS takes draw numbers 0..{}", DrawKind::COUNT - 1),
            }
        }
        Some(mask)
    }

    fn sky_draws_only(&self) -> Option<SkyEffects> {
        let list = self.knob("SKY")?;
        match SkyEffects::parse(list) {
            Ok(effects) => Some(effects),
            Err(error) => reject("SKY", list, error),
        }
    }
}

#[cfg(all(feature = "dev", not(target_family = "wasm")))]
fn guard(value: Option<&str>) -> Option<Guard> {
    match value.map(str::trim) {
        None | Some("0") => None,
        Some("warn") => Some(Guard::Warn),
        Some(_) => Some(Guard::Panic),
    }
}

pub(crate) fn numbers(spec: &str) -> Vec<usize> {
    spec.split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

#[cfg(not(target_family = "wasm"))]
fn spelled(name: &str) -> String {
    format!("MCRS_{name}")
}

#[cfg(target_family = "wasm")]
fn spelled(name: &str) -> String {
    format!("?{}", name.to_ascii_lowercase())
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn reject<T>(name: &str, value: &str, expected: impl std::fmt::Display) -> Option<T> {
    eprintln!("{}={value}: {expected}", spelled(name));
    std::process::exit(1);
}

#[cfg(target_family = "wasm")]
pub(crate) fn reject<T>(name: &str, value: &str, expected: impl std::fmt::Display) -> Option<T> {
    bevy::log::error!("{}={value}: {expected}", spelled(name));
    None
}

pub(crate) fn accepts<T: std::str::FromStr>(
    spec: &str,
    check: impl FnOnce(&T) -> bool,
) -> Option<T> {
    spec.trim().parse().ok().filter(check)
}

#[derive(Clone, Copy)]
pub struct TerrainLimits {
    pub arena_scale: usize,
    pub groups: usize,
    pub sections: usize,
}

impl TerrainLimits {
    pub const NATIVE: Self = Self {
        arena_scale: 4,
        groups: 1 << 23,
        sections: 1 << 19,
    };
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;

    #[test]
    fn an_access_token_and_a_profile_id_make_the_account_and_no_token_makes_none() {
        let pairs = |knobs: &[(&str, &str)]| {
            Knobs::new(
                knobs
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
                false,
                None,
            )
        };
        assert!(
            pairs(&[("PROFILE_ID", "00000000-0000-0000-0000-000000000001")])
                .account()
                .is_none()
        );
        let account = pairs(&[
            ("ACCESS_TOKEN", "token"),
            ("PROFILE_ID", "00000000-0000-0000-0000-000000000001"),
        ])
        .account()
        .expect("both knobs are set");
        assert_eq!(account.profile_id, Uuid::from_u128(1));
        assert_eq!(account.access_token, AccessToken::new("token"));
    }

    #[test]
    fn the_debug_text_of_the_knobs_hides_the_access_token_only() {
        let knobs = Knobs::new(
            [
                ("ACCESS_TOKEN".to_owned(), "secret-token".to_owned()),
                ("USERNAME".to_owned(), "Steve".to_owned()),
            ],
            false,
            None,
        );
        let text = format!("{knobs:?}");
        assert!(!text.contains("secret-token"), "{text}");
        assert!(text.contains("Steve"), "{text}");
    }

    #[test]
    fn the_capture_draws_at_the_resolution_unless_the_offscreen_size_is_set() {
        let cases: [(&[(&str, &str)], Option<UVec2>); 5] = [
            (&[], None),
            (&[("RESOLUTION", "640x480")], None),
            (&[("CAPTURE", "a.png")], Some(CAPTURE_SIZE)),
            (
                &[("CAPTURE", "a.png"), ("RESOLUTION", "640x480")],
                Some(UVec2::new(640, 480)),
            ),
            (
                &[
                    ("CAPTURE", "a.png"),
                    ("RESOLUTION", "640x480"),
                    ("OFFSCREEN", "320x200"),
                ],
                Some(UVec2::new(320, 200)),
            ),
        ];
        for (knobs, size) in cases {
            let pairs = knobs
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
            assert_eq!(
                Knobs::new(pairs, false, None).offscreen(),
                size,
                "{knobs:?}"
            );
        }
    }

    #[test]
    fn missing_options_file_gives_defaults_and_a_knob_wins() {
        let path =
            std::env::temp_dir().join(format!("mcrs-default-options-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let missing = Knobs::new([], false, Some(path.clone()));
        assert_eq!(missing.options(), ClientOptions::default());
        assert_eq!(missing.options_file(), Some(path.clone()));

        std::fs::write(&path, r#"{"fov": 80, "vsync": false, "view_distance": 8}"#).unwrap();
        let knobs = [("VSYNC", "1"), ("VIEW", "16")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        let written = Knobs::new(knobs, false, Some(path.clone()));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(written.options().fov, 80);
        assert!(written.vsync());
        assert_eq!(written.view_distance(), 16);
        let stored = written.stored_options();
        assert_eq!(
            (stored.vsync, stored.view_distance),
            (false, Some(8)),
            "the knobs stay out of the stored options"
        );
    }
}
