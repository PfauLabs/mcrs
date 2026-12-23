use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::{Extract, ExtractSchedule, MainWorld, RenderApp};
use bevy::transform::TransformSystems;
use core::mem;
use core::num::NonZero;
use core::time::Duration;
use mcrs_minecraft_client_session::{CurrentDimension, SessionSet, session_boundary};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;

use crate::sky_state::{SkyFrame, SkyKey, SkyStacks, SkyTime, SkyValues};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::{
    DimensionAttributes, EnvironmentContext, WeatherLevel,
};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_attribute::MoonPhase;
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;

use crate::rain_fog::{CameraCell, RainFogFactor, rain_fog_target, step_rain_fog};
use mcrs_minecraft_boss_bar::BossBarFlags;
use mcrs_minecraft_client_camera::{PlayerCamera, UnderwaterVisionTicks, underwater_vision};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::{EyeInWater, WorldDarkness};
use mcrs_minecraft_fog::{CameraMedium, DenseFog, FogInputs, FogParameters, SkyDraw};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_mob_effect::{
    ActiveEffects, DarknessBlend, blindness_strength, night_vision_strength,
};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_render::sky::{ExtractedSky, SkyDrawsOnly, SkyEffects, SkyRenderPlugin};
use mcrs_minecraft_render::texture_side;
use mcrs_minecraft_render_frame::CameraOrigin;
use mcrs_minecraft_render_layout::SkyUniform;
use mcrs_minecraft_render_terrain::{RenderDistance, WorldFog};
use mcrs_minecraft_resource_pack::{PackError, PackFiles, RgbaImage, common_side};
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;

const SUN: &str = "minecraft/textures/environment/celestial/sun.png";

fn celestial_paths() -> impl Iterator<Item = String> {
    std::iter::once(SUN.to_owned()).chain(MoonPhase::ALL.iter().map(|phase| {
        format!(
            "minecraft/textures/environment/celestial/moon/{}.png",
            phase.name()
        )
    }))
}

const CLOUDS: &str = "minecraft/textures/environment/clouds.png";

const MAX_CELESTIAL_SIDE: u32 = 1024;

#[derive(Resource)]
pub struct SkyTextures {
    pub celestials: Handle<Image>,
    pub clouds: Handle<Image>,
    pub cloud_width: Option<NonZero<u32>>,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkyTextureSystems;

pub struct SkyPlugin;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clouds {
    Off,
    #[default]
    On,
}

impl From<bool> for Clouds {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RainFogFactor>()
            .init_resource::<Clouds>()
            .init_resource::<WorldFog>()
            .init_resource::<RenderDistance>()
            .add_plugins(SkyRenderPlugin)
            .add_systems(
                Update,
                load_sky_textures
                    .in_set(SkyTextureSystems)
                    .run_if(resource_added::<ActiveResourceSet>),
            )
            .add_systems(
                Update,
                (
                    clear_sky.in_set(SessionSet::Clear).run_if(session_boundary),
                    build_sky_environment
                        .after(SessionSet::Derive)
                        .run_if(resource_exists::<CurrentRegistries>),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    clear_world_fog.run_if(resource_removed::<SkyEnvironment>),
                    smooth_rain_fog.run_if(
                        resource_exists::<SkyEnvironment>
                            .and_then(resource_exists::<CameraOrigin>)
                            .and_then(any_with_component::<PlayerCamera>)
                            .and_then(rain_fog_moves),
                    ),
                    evaluate_sky.run_if(resource_exists::<SkyEnvironment>),
                )
                    .chain()
                    .after(TransformSystems::Propagate),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(ExtractSchedule, extract_sky.run_if(sky_extract_due));
        }
    }
}

const CLOUD_DISTANCE: u8 = 128;

const OCCLUDER_ANGLES: [f32; 2] = [-1.0, -8.0];
const OCCLUDER_ANGLES_BELOW_MIN_Y: [f32; 2] = [15.0, 10.0];
const OCCLUDER_ANGLES_UNDERWATER: [f32; 2] = [40.0, 20.0];

const CLOUD_BLOCKS_PER_TICK: f64 = 0.030000001;

const BLOCK_LIGHT_FACTOR: f32 = 1.4;

const CLOUD_CELL_BLOCKS: f64 = 12.0;

#[derive(Resource)]
pub struct SkyEnvironment {
    attributes: DimensionAttributes,
    stacks: SkyStacks,
    key: SkyKey,
    clock: Option<Id<WorldClockKey>>,
    min_y: f32,
    flat: bool,
}

impl SkyEnvironment {
    fn compile(
        attributes: DimensionAttributes,
        clock: Option<Id<WorldClockKey>>,
        min_y: f32,
        flat: bool,
    ) -> Self {
        SkyEnvironment {
            stacks: SkyStacks::compile(&attributes),
            key: SkyKey::of(&attributes),
            attributes,
            clock,
            min_y,
            flat,
        }
    }

    pub fn key(&self) -> SkyKey {
        self.key
    }

    fn drift(&self, clocks: &WorldClocks, cloud_width: NonZero<u32>) -> f32 {
        cloud_drift(
            self.clock
                .and_then(|clock| clocks.get(clock))
                .map_or(0.0, |state| {
                    state.total_ticks as f64 + f64::from(state.partial_tick)
                }),
            cloud_width,
        )
    }

    pub(crate) fn weather(&self, weather: WeatherLevel) -> WeatherLevel {
        if self.attributes.can_have_weather() {
            weather
        } else {
            WeatherLevel::default()
        }
    }

    fn uniform(&self, values: &SkyValues, view: &SkyView) -> SkyUniform {
        let sunrise = values.sunrise_sunset_color;
        let cloud = values.cloud_color;
        let [occluder_low, occluder_high] = if view.camera_y < self.min_y {
            OCCLUDER_ANGLES_BELOW_MIN_Y
        } else if view.medium == CameraMedium::Water {
            OCCLUDER_ANGLES_UNDERWATER
        } else {
            OCCLUDER_ANGLES
        };
        SkyUniform {
            disc: raw(values.sky_color, 0.0),
            sunrise: rgba(sunrise, alpha(sunrise)),
            angles: [
                values.sun_angle.to_radians(),
                values.moon_angle.to_radians(),
                values.star_angle.to_radians(),
                Srgba::gamma_function(values.star_brightness),
            ],
            moon: [1.0 + values.moon_phase, 1.0 - view.weather.rain, 0.0, 0.0],
            fog: Vec3::from_array(view.fog.color)
                .extend(view.fog.sky_end)
                .to_array(),
            cloud_color: rgba(cloud, alpha(cloud)),
            cloud: [values.cloud_height, view.drift, view.fog.cloud_end, 0.0],
            sky_light: raw(values.sky_light_color, values.sky_light_factor),
            block_light: raw(values.block_light_tint, BLOCK_LIGHT_FACTOR),
            ambient: raw(values.ambient_light_color, 0.0),
            occluder: [occluder_low, occluder_high, values.has_sky_occluder, 0.0],
        }
    }

    fn fog_inputs(&self, values: &SkyValues, weather: WeatherLevel) -> FogInputs {
        let sunrise = values.sunrise_sunset_color;
        FogInputs {
            fog_color: rgb(values.fog_color).to_array(),
            sky_color: rgb(values.sky_color).to_array(),
            sunrise_color: rgb(sunrise).to_array(),
            sunrise_alpha: alpha(sunrise),
            sun_angle: values.sun_angle,
            fog_start_distance: values.fog_start_distance,
            fog_end_distance: values.fog_end_distance,
            sky_fog_end_distance: values.sky_fog_end_distance,
            cloud_fog_end_distance: values.cloud_fog_end_distance,
            water_fog_color: rgb(values.water_fog_color).to_array(),
            water_fog_start_distance: values.water_fog_start_distance,
            water_fog_end_distance: values.water_fog_end_distance,
            cloud_distance: CLOUD_DISTANCE,
            rain_level: weather.rain,
            thunder_level: weather.effective_thunder(),
            min_y: self.min_y,
            flat: self.flat,
            ..FogInputs::default()
        }
    }
}

struct SkyView {
    camera_y: f32,
    medium: CameraMedium,
    weather: WeatherLevel,
    fog: FogParameters,
    drift: f32,
}

fn clear_sky(mut rain_fog: ResMut<RainFogFactor>, mut commands: Commands) {
    rain_fog.set_if_neq(RainFogFactor::default());
    commands.remove_resource::<SkyEnvironment>();
    commands.remove_resource::<SkyFrame>();
}

fn clear_world_fog(mut fog: ResMut<WorldFog>) {
    fog.set_if_neq(WorldFog::default());
}

fn build_sky_environment(
    current: Single<&CurrentDimension, Changed<CurrentDimension>>,
    registries: Res<CurrentRegistries>,
    mut commands: Commands,
) {
    let (Some(dimension_types), Some(world_clocks)) = (
        registries.registry::<DimensionTypeFile>(),
        registries.registry::<WorldClock>(),
    ) else {
        error!("the registries hold no dimension types to draw a sky from");
        return;
    };
    let CurrentDimension {
        key: dimension,
        dimension_type,
        is_flat,
    } = &**current;
    let type_id = Id::checked(dimension_type.number(), dimension_types.len());
    let file = type_id.and_then(|id| dimension_types.get(id));
    let clock = file.and_then(|file| file.default_clock);
    let min_y = file.map_or(f32::MIN, |file| file.min_y as f32);
    let environment =
        match DimensionAttributes::of_dimension(&registries, dimension, *dimension_type) {
            Ok(attributes) => SkyEnvironment::compile(attributes, clock, min_y, *is_flat),
            Err(error) => {
                error!(%dimension, %error, "no environment to draw a sky from");
                commands.remove_resource::<SkyEnvironment>();
                commands.remove_resource::<SkyFrame>();
                return;
            }
        };
    let key = environment.key();

    info!(
        %dimension,
        dimension_type = ?type_id.and_then(|id| dimension_types.name(id)).map(ToString::to_string),
        skybox = ?key.skybox,
        effects = ?key.effects,
        draws = key.draws(),
        clock = ?clock
            .and_then(|clock| Id::checked(clock.number(), world_clocks.len()))
            .and_then(|clock| world_clocks.name(clock))
            .map(ToString::to_string),
        "built the sky environment"
    );
    commands.insert_resource(environment);
    commands.insert_resource(SkyFrame {
        uniform: SkyUniform::default(),
        world_darkness: 0.0,
        effects: key.effects,
    });
}

#[derive(Default)]
struct TickHistory {
    tick: Duration,
    previous: Vec<i64>,
    current: Vec<i64>,
}

impl TickHistory {
    fn follow(&mut self, tick: Duration, environment: &Res<SkyEnvironment>, clocks: &WorldClocks) {
        if tick != self.tick {
            self.tick = tick;
            mem::swap(&mut self.previous, &mut self.current);
        }
        environment
            .attributes
            .clock_ticks(clocks, &mut self.current);
        if environment.is_changed() || self.previous.len() != self.current.len() {
            self.previous.clone_from(&self.current);
        }
    }

    fn time(&self, partial: f32) -> SkyTime<'_> {
        SkyTime {
            previous: EnvironmentContext {
                ticks: &self.previous,
            },
            current: EnvironmentContext {
                ticks: &self.current,
            },
            partial,
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct FrameClocks<'w> {
    clocks: Res<'w, WorldClocks>,
    fixed: Option<Res<'w, Time<Fixed>>>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct Viewer<'w, 's> {
    camera: Single<'w, 's, (&'static GlobalTransform, &'static CameraMedium), With<PlayerCamera>>,
    player: Option<
        Single<
            'w,
            's,
            (
                &'static UnderwaterVisionTicks,
                &'static EyeInWater,
                Option<&'static PlayerGameMode>,
                Option<&'static ActiveEffects>,
                Option<&'static DarknessBlend>,
            ),
            With<LocalPlayer>,
        >,
    >,
    rain_fog: Res<'w, RainFogFactor>,
    render_distance: Res<'w, RenderDistance>,
    world_darkness: Option<Res<'w, WorldDarkness>>,
    boss_bar_flags: Query<'w, 's, &'static BossBarFlags>,
}

impl Viewer<'_, '_> {
    fn camera_y(&self) -> f32 {
        let (camera, _) = *self.camera;
        camera.translation().y
    }

    fn medium(&self) -> CameraMedium {
        let (_, medium) = *self.camera;
        *medium
    }

    fn world_darkness(&self, partial_tick: f32) -> f32 {
        self.world_darkness
            .as_deref()
            .map_or(0.0, |darkness| darkness.at(partial_tick))
    }

    fn dense_fog(&self) -> DenseFog {
        if self.boss_bar_flags.iter().any(BossBarFlags::dense_fog) {
            DenseFog::On
        } else {
            DenseFog::Off
        }
    }

    fn fog_inputs(&self, partial_tick: f32, environment: FogInputs) -> FogInputs {
        let (camera, medium) = *self.camera;
        let mut inputs = FogInputs {
            medium: *medium,
            render_distance: self.render_distance.0,
            view_east: camera.forward().x,
            rain_fog_factor: self.rain_fog.0,
            camera_y: camera.translation().y,
            world_darkness: self.world_darkness(partial_tick),
            dense_fog: self.dense_fog(),
            ..environment
        };
        if let Some((ticks, in_water, game_mode, effects, blend)) = self.player.as_deref() {
            inputs.underwater_vision = underwater_vision(ticks.0, **in_water);
            inputs.spectator = game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator);
            if let Some(effects) = effects {
                let duration = |kind| effects.get(kind).map(|effect| effect.level.duration);
                inputs.blindness = duration(MobEffect::Blindness).map(blindness_strength);
                inputs.darkness = duration(MobEffect::Darkness)
                    .and(*blend)
                    .map(|blend| blend.0.at(partial_tick));
                inputs.night_vision = duration(MobEffect::NightVision)
                    .map(|duration| night_vision_strength(duration, partial_tick));
                inputs.fire_resistance = effects.get(MobEffect::FireResistance).is_some();
            }
        }
        inputs
    }
}

type DimensionWeather<'w, 's> =
    Option<Single<'w, 's, &'static WeatherLevel, With<CurrentDimension>>>;

fn rain(environment: &SkyEnvironment, weather: Option<&WeatherLevel>) -> f32 {
    environment
        .weather(weather.copied().unwrap_or_default())
        .rain
}

fn rain_fog_moves(
    environment: Res<SkyEnvironment>,
    weather: DimensionWeather,
    factor: Res<RainFogFactor>,
) -> bool {
    rain(&environment, weather.as_deref().copied()) != 0.0 || factor.0 != 0.0
}

fn smooth_rain_fog(
    time: Option<Res<Time>>,
    fixed: Option<Res<Time<Fixed>>>,
    environment: Res<SkyEnvironment>,
    weather: DimensionWeather,
    origin: Res<CameraOrigin>,
    cell: CameraCell,
    mut factor: ResMut<RainFogFactor>,
) {
    let delta_ticks = match (time.as_deref(), fixed.as_deref()) {
        (Some(time), Some(fixed)) if fixed.timestep().as_secs_f32() > 0.0 => {
            time.delta_secs() / fixed.timestep().as_secs_f32()
        }
        _ => 0.0,
    };
    let at = BlockPos::from(origin.eye());
    let rain = rain(&environment, weather.as_deref().copied());
    let target = rain_fog_target(rain, cell.sky_light(at), cell.precipitation(at));
    factor.set_if_neq(RainFogFactor(step_rain_fog(factor.0, target, delta_ticks)));
}

fn evaluate_sky(
    environment: Res<SkyEnvironment>,
    frame_clocks: FrameClocks,
    viewer: Viewer,
    weather: Option<Single<&WeatherLevel, With<CurrentDimension>>>,
    mut frame: ResMut<SkyFrame>,
    clear: ResMut<ClearColor>,
    mut world_fog: ResMut<WorldFog>,
    textures: Option<Res<SkyTextures>>,
    mut history: Local<TickHistory>,
) {
    let (tick, partial) = frame_clocks
        .fixed
        .as_ref()
        .map_or((Duration::ZERO, 1.0), |fixed| {
            (fixed.elapsed(), fixed.overstep_fraction())
        });
    history.follow(tick, &environment, &frame_clocks.clocks);
    let values = environment.stacks.evaluate(&history.time(partial));
    let weather =
        environment.weather(weather.map_or_else(WeatherLevel::default, |weather| **weather));
    let fog = FogParameters::from_inputs(
        &viewer.fog_inputs(partial, environment.fog_inputs(&values, weather)),
    );
    let [red, green, blue] = fog.color;
    clear
        .map_unchanged(|clear| &mut clear.0)
        .set_if_neq(Color::srgb(red, green, blue));
    world_fog.set_if_neq(WorldFog {
        color: fog.color,
        environmental: fog.environmental,
        render_distance: fog.render_distance,
    });
    let view = SkyView {
        camera_y: viewer.camera_y(),
        medium: viewer.medium(),
        weather,
        fog,
        drift: textures
            .and_then(|textures| textures.cloud_width)
            .map_or(0.0, |width| environment.drift(&frame_clocks.clocks, width)),
    };
    let mut effects = environment.key.effects;
    if fog.sky == SkyDraw::Hidden {
        effects.remove(
            SkyEffects::DISC
                | SkyEffects::TWILIGHT
                | SkyEffects::CELESTIAL
                | SkyEffects::STARS
                | SkyEffects::OCCLUDER,
        );
    }
    frame.set_if_neq(SkyFrame {
        uniform: environment.uniform(&values, &view),
        world_darkness: viewer.world_darkness(partial),
        effects,
    });
}

fn sky_extract_due(main: Res<MainWorld>, extracted: Option<Res<ExtractedSky>>) -> bool {
    let Some(frame) = main.get_resource_ref::<SkyFrame>() else {
        return extracted.is_some();
    };
    frame.is_changed()
        || main
            .get_resource_ref::<SkyTextures>()
            .is_some_and(|textures| textures.is_changed())
        || main
            .get_resource_ref::<Clouds>()
            .is_some_and(|clouds| clouds.is_changed())
        || main
            .get_resource_ref::<SkyDrawsOnly>()
            .is_some_and(|only| only.is_changed())
}

fn extract_sky(
    mut commands: Commands,
    sources: Extract<(Option<Res<SkyFrame>>, Option<Res<SkyTextures>>)>,
    only: Extract<Option<Res<SkyDrawsOnly>>>,
    clouds: Extract<Res<Clouds>>,
    extracted: Option<ResMut<ExtractedSky>>,
) {
    let (Some(frame), Some(textures)) = (sources.0.as_ref(), sources.1.as_ref()) else {
        if extracted.is_some() {
            commands.remove_resource::<ExtractedSky>();
        }
        return;
    };
    let mut effects = frame.effects;
    if let Some(only) = only.as_ref() {
        effects &= only.0;
    }
    if **clouds == Clouds::Off || textures.cloud_width.is_none() {
        effects.remove(SkyEffects::CLOUDS);
    }
    let sky = ExtractedSky {
        uniform: frame.uniform,
        world_darkness: frame.world_darkness,
        effects,
        celestials: textures.celestials.id(),
        clouds: textures.clouds.id(),
    };
    match extracted {
        Some(mut extracted) => *extracted = sky,
        None => commands.insert_resource(sky),
    }
}

fn cloud_drift(ticks: f64, cloud_width: NonZero<u32>) -> f32 {
    let span = f64::from(cloud_width.get()) * CLOUD_CELL_BLOCKS;
    (ticks * CLOUD_BLOCKS_PER_TICK).rem_euclid(span) as f32
}

fn rgb([red, green, blue, _]: [f32; 4]) -> Vec3 {
    Vec3::new(red, green, blue)
}

fn rgba(color: [f32; 4], w: f32) -> [f32; 4] {
    rgb(color).map(Srgba::gamma_function).extend(w).to_array()
}

fn raw(color: [f32; 4], w: f32) -> [f32; 4] {
    rgb(color).extend(w).to_array()
}

fn alpha([_, _, _, alpha]: [f32; 4]) -> f32 {
    alpha
}

fn load_sky_textures(
    pack: Res<ActiveResourceSet>,
    device: Option<Res<RenderDevice>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let limit = texture_side(device.as_deref());
    let LoadedCelestials {
        image: celestials,
        errors,
    } = load_celestials(pack.files(), limit);
    for error in errors {
        warn!("a celestial body shows the missing texture: {error}");
    }
    let clouds = load_clouds(pack.files(), limit).unwrap_or_else(|error| {
        error!("the sky has no clouds: {error}");
        CloudField {
            image: sky_image((1, 1), 1, vec![0; 4]),
            width: None,
        }
    });
    log_array("celestials", &celestials);
    log_array("clouds", &clouds.image);
    commands.insert_resource(SkyTextures {
        celestials: images.add(celestials),
        clouds: images.add(clouds.image),
        cloud_width: clouds.width,
    });
}

struct LoadedCelestials {
    image: Image,
    errors: Vec<PackError>,
}

fn load_celestials(files: &PackFiles, limit: u32) -> LoadedCelestials {
    let mut errors = Vec::new();
    let layers: Vec<RgbaImage> = celestial_paths()
        .map(|path| {
            files.image_within(&path, limit).unwrap_or_else(|error| {
                errors.push(error);
                RgbaImage::missing()
            })
        })
        .collect();
    let limit = limit.min(MAX_CELESTIAL_SIDE);
    let sides = layers.iter().flat_map(|layer| [layer.width, layer.height]);
    let side = common_side(sides, limit).min(limit);
    let pixels = layers
        .iter()
        .flat_map(|layer| layer.resized(side, side).rgba)
        .collect();
    let mut image = sky_image((side, side), layers.len() as u32, pixels);
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    LoadedCelestials { image, errors }
}

struct CloudField {
    image: Image,
    width: Option<NonZero<u32>>,
}

fn load_clouds(files: &PackFiles, limit: u32) -> Result<CloudField, PackError> {
    let RgbaImage {
        rgba,
        width,
        height,
    } = files.image_within(CLOUDS, limit)?;
    Ok(CloudField {
        image: sky_image((width, height), 1, rgba),
        width: NonZero::new(width),
    })
}

fn sky_image((width, height): (u32, u32), layers: u32, pixels: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn log_array(name: &str, image: &Image) {
    let descriptor = &image.texture_descriptor;
    info!(
        name,
        layers = descriptor.size.depth_or_array_layers,
        width = descriptor.size.width,
        height = descriptor.size.height,
        format = ?descriptor.format,
        "assembled sky array"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    mod jar {
        use super::*;

        #[test]
        fn every_layer_path_names_a_file_in_the_corpus() {
            for path in celestial_paths().chain([CLOUDS.to_owned()]) {
                assert!(
                    mcrs_minecraft_resource_set::resource_set::ResourceSet::corpus()
                        .unwrap()
                        .get(&path)
                        .is_some(),
                    "{path} is missing"
                );
            }
        }
    }

    fn encoded(width: u32, height: u32) -> Vec<u8> {
        let mut encoded = Vec::new();
        let mut encoder = png::Encoder::new(&mut encoded, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels(width, height))
            .unwrap();
        encoded
    }

    fn pixels(width: u32, height: u32) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, 7, 255]))
            .collect()
    }

    #[test]
    fn a_defective_sky_image_changes_only_its_own_element() {
        const LIMIT: u32 = 64;
        let image = |width, height| RgbaImage {
            rgba: pixels(width, height),
            width,
            height,
        };
        let good = Some(encoded(32, 32));
        let cases = [
            ("whole", good.clone(), image(32, 32), 32, 0),
            (
                "broken",
                Some(b"broken".to_vec()),
                RgbaImage::missing(),
                32,
                1,
            ),
            ("absent", None, RgbaImage::missing(), 32, 1),
            ("not square", Some(encoded(16, 8)), image(16, 8), 32, 0),
            ("another size", Some(encoded(64, 64)), image(64, 64), 64, 0),
            (
                "no whole multiple",
                Some(encoded(48, 48)),
                image(48, 48),
                48,
                0,
            ),
            (
                "too large",
                Some(encoded(65, 8)),
                RgbaImage::missing(),
                32,
                1,
            ),
        ];
        let paths: Vec<String> = celestial_paths().collect();
        for (at, path) in paths.iter().enumerate().take(2) {
            for (name, file, shown, side, reports) in cases.clone() {
                let mut files = PackFiles::default();
                for other in paths.iter().filter(|other| *other != path) {
                    files.add_file(other, encoded(32, 32)).unwrap();
                }
                if let Some(file) = file {
                    files.add_file(path, file).unwrap();
                }
                let LoadedCelestials { image: sky, errors } = load_celestials(&files, LIMIT);
                let expected: Vec<u8> = (0..paths.len())
                    .flat_map(|layer| {
                        let source = if layer == at { &shown } else { &image(32, 32) };
                        source.resized(side, side).rgba
                    })
                    .collect();
                assert_eq!((sky.width(), sky.height()), (side, side), "{name}");
                assert_eq!(sky.data, Some(expected), "{name} {path}");
                assert_eq!(errors.len(), reports, "{name}");
            }
        }

        let clouds = |file: Option<Vec<u8>>| {
            let mut files = PackFiles::default();
            if let Some(file) = file {
                files.add_file(CLOUDS, file).unwrap();
            }
            let field = load_clouds(&files, LIMIT).ok()?;
            Some((field.width?.get(), field.image.height(), field.image.data?))
        };
        assert_eq!(
            clouds(Some(encoded(50, 30))),
            Some((50, 30, pixels(50, 30)))
        );
        for defective in [None, Some(b"broken".to_vec()), Some(encoded(65, 8))] {
            assert_eq!(clouds(defective), None);
        }
    }
}

#[cfg(test)]
mod sky_regression {
    use mcrs_minecraft_environment::ClockTime;
    use mcrs_minecraft_resource::ResourceKeyBuf;

    use super::*;
    use crate::sky_state::test_dimension;

    const FIELD: NonZero<u32> = NonZero::new(256).unwrap();

    fn overworld() -> SkyEnvironment {
        let (attributes, file) = test_dimension("minecraft:overworld");
        SkyEnvironment::compile(attributes, None, file.min_y as f32, false)
    }

    fn ticks_at(attributes: &DimensionAttributes, ticks: i64) -> Vec<i64> {
        let mut clocks = WorldClocks::default();
        for clock in attributes.clocks() {
            clocks.insert(
                *clock,
                ClockTime {
                    total_ticks: ticks,
                    ..default()
                },
            );
        }
        let mut resolved = Vec::new();
        attributes.clock_ticks(&clocks, &mut resolved);
        resolved
    }

    fn values_at(environment: &SkyEnvironment, ticks: i64) -> SkyValues {
        let resolved = ticks_at(&environment.attributes, ticks);
        environment.stacks.evaluate(&SkyTime {
            previous: EnvironmentContext { ticks: &resolved },
            current: EnvironmentContext { ticks: &resolved },
            partial: 0.0,
        })
    }

    fn packed(ticks: i64, camera: Vec3, medium: CameraMedium) -> SkyUniform {
        let environment = overworld();
        let values = values_at(&environment, ticks);
        let weather = WeatherLevel::default();
        let view = SkyView {
            camera_y: camera.y,
            medium,
            weather,
            fog: FogParameters::from_inputs(&FogInputs {
                render_distance: 12,
                ..environment.fog_inputs(&values, weather)
            }),
            drift: cloud_drift(ticks as f64, FIELD),
        };
        environment.uniform(&values, &view)
    }

    #[test]
    fn the_flat_flag_switches_void_darkness_onset_in_fog_inputs() {
        let mut environment = overworld();
        let values = values_at(&environment, 6000);
        let fog = |environment: &SkyEnvironment| {
            FogParameters::from_inputs(&FogInputs {
                render_distance: 12,
                camera_y: -50.0,
                ..environment.fog_inputs(&values, WeatherLevel::default())
            })
        };
        let normal = fog(&environment);
        environment.flat = true;
        let flat = fog(&environment);
        let ratio = normal.color[0] / flat.color[0];
        assert!(
            (ratio - 0.19140625).abs() < 1e-4,
            "normal/flat void darkening ratio at y=-50: {ratio}"
        );
    }

    #[test]
    fn the_sky_gates_weather_by_dimension() {
        let weather = WeatherLevel {
            rain: 1.0,
            thunder: 0.8,
        };
        for (dimension, expected) in [
            ("minecraft:overworld", weather),
            ("minecraft:the_nether", WeatherLevel::default()),
        ] {
            let (attributes, file) = test_dimension(dimension);
            let environment = SkyEnvironment::compile(attributes, None, file.min_y as f32, false);
            assert_eq!(environment.weather(weather), expected, "{dimension}");
        }
    }

    #[test]
    fn the_occluder_rises_above_the_horizon_only_from_below_the_lowest_block() {
        for (eye_y, medium, occluder) in [
            (-64.0, CameraMedium::Air, [-1.0, -8.0, 1.0]),
            (-64.5, CameraMedium::Air, [15.0, 10.0, 1.0]),
            (-64.0, CameraMedium::Water, [40.0, 20.0, 1.0]),
            (-64.5, CameraMedium::Water, [15.0, 10.0, 1.0]),
        ] {
            let packed = packed(6000, Vec3::new(0.0, eye_y, 0.0), medium).occluder;
            assert_eq!(packed[..3], occluder, "eye at {eye_y}, {medium:?}");
        }
    }

    #[test]
    fn the_moon_walks_its_phases_and_returns_to_the_first() {
        let layer = |day: i64| packed(day * 24000 + 18000, Vec3::ZERO, CameraMedium::Air).moon[0];
        assert_eq!(
            layer(0),
            1.0,
            "the first night is the full moon, celestial layer 1"
        );
        assert_eq!(layer(3), 4.0);
        assert_eq!(layer(8), 1.0);
    }

    #[test]
    fn the_clouds_drift_with_the_clock_and_wrap_at_the_width_of_the_field() {
        for width in [256, 100, 4096] {
            let drift = |ticks: f64| cloud_drift(ticks, NonZero::new(width).unwrap());
            assert_eq!(drift(0.0), 0.0);
            assert!((drift(6000.0) - 180.0).abs() < 1e-3, "{}", drift(6000.0));
            let span = f64::from(width) * 12.0;
            let a_lot = 1_000_000_000.0;
            assert!(drift(a_lot) < span as f32);
            let next = drift(a_lot + span / CLOUD_BLOCKS_PER_TICK);
            assert!((drift(a_lot) - next).abs() < 1e-3, "{width}");
        }
    }

    #[test]
    fn the_drift_follows_the_default_clock_by_id_and_reads_none_without_one() {
        let overworld_clock = mcrs_minecraft_registries::Resolver::id(
            mcrs_minecraft_registry_fixtures::test_registries(),
            &ResourceKeyBuf::from_location(
                mcrs_minecraft_environment_key::world_clock_keys::OVERWORLD
                    .location()
                    .into(),
            ),
        )
        .unwrap();
        let mut clocks = WorldClocks::default();
        clocks.insert(
            overworld_clock,
            ClockTime {
                total_ticks: 6000,
                ..default()
            },
        );

        let mut environment = overworld();
        assert_eq!(environment.drift(&clocks, FIELD), 0.0);

        environment.clock = Some(overworld_clock);
        assert_eq!(
            environment.drift(&clocks, FIELD),
            cloud_drift(6000.0, FIELD)
        );
    }
}
