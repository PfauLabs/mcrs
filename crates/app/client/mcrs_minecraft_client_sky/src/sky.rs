use bevy::asset::{AssetPath, RenderAssetUsages};
use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::transform::TransformSystems;
use mcrs_minecraft_client_session::{CurrentDimension, SessionSet, session_boundary};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

use crate::sky_state::{SkyFrame, SkyKey, SkyLayout, SkyStatic, SkyTime, SkyValue};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::{
    DimensionAttributes, EnvironmentContext, WeatherLevel,
};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_attribute::MoonPhase;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;

use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_camera::PlayerCamera;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_options::{CLOUD_DISTANCE_DEFAULT, CLOUD_DISTANCE_RANGE};
use mcrs_minecraft_fog::{CameraMedium, FogInputs, step_rain_fog_factor};
use mcrs_minecraft_render::sky::{ExtractedSky, SkyDrawsOnly, SkyEffects, SkyRenderPlugin};
use mcrs_minecraft_render_frame::{
    ActiveCameraMedium, CameraOrigin, CameraWorldPosition, UnderwaterOverlayActive,
};
use mcrs_minecraft_render_layout::SkyUniform;
use mcrs_minecraft_render_terrain::{RenderDistance, WorldFog};
use mcrs_minecraft_render_weather::{LightningState, Roofs, load_weather_textures};
use mcrs_minecraft_resource_set::vanilla_source;
use mcrs_minecraft_volume::{BiomeVolume, LightVolume};
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::camera_medium::update_camera_medium;

const SUN: &str = "minecraft/textures/environment/celestial/sun.png";

fn celestial_paths() -> impl Iterator<Item = String> {
    std::iter::once(SUN.to_owned()).chain(MoonPhase::ALL.iter().map(|phase| {
        format!(
            "minecraft/textures/environment/celestial/moon/{}.png",
            phase.name()
        )
    }))
}

const CLOUD_LAYERS: [&str; 1] = ["minecraft/textures/environment/clouds.png"];

#[derive(Resource)]
struct SkySources {
    celestials: Vec<Handle<Image>>,
    clouds: Vec<Handle<Image>>,
}

impl SkySources {
    fn handles(&self) -> impl Iterator<Item = &Handle<Image>> {
        self.celestials.iter().chain(&self.clouds)
    }
}

#[derive(Resource)]
pub struct SkyTextures {
    pub celestials: Handle<Image>,
    pub clouds: Handle<Image>,
}

pub struct SkyPlugin<S> {
    pub ready: S,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct RainFogFactor(pub f32);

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

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudDistance(pub u8);

impl Default for CloudDistance {
    fn default() -> Self {
        Self(CLOUD_DISTANCE_DEFAULT)
    }
}

impl CloudDistance {
    #[must_use]
    pub fn clamped(self) -> u8 {
        self.0
            .clamp(*CLOUD_DISTANCE_RANGE.start(), *CLOUD_DISTANCE_RANGE.end())
    }
}

impl<S: States> Plugin for SkyPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkyFrame>()
            .init_resource::<PreviousClockTicks>()
            .init_resource::<Clouds>()
            .init_resource::<CloudDistance>()
            .init_resource::<WorldFog>()
            .init_resource::<RenderDistance>()
            .init_resource::<ActiveCameraMedium>()
            .init_resource::<UnderwaterOverlayActive>()
            .init_resource::<RainFogFactor>()
            .add_plugins(SkyRenderPlugin)
            .add_systems(OnEnter(self.ready.clone()), request_sources)
            .add_systems(
                Update,
                assemble_arrays.run_if(
                    resource_exists::<SkySources>.and_then(on_message::<AssetEvent<Image>>),
                ),
            )
            .add_systems(
                Update,
                (
                    clear_sky.in_set(SessionSet::Clear).run_if(session_boundary),
                    build_sky_environment
                        .after(SessionSet::Derive)
                        .run_if(resource_exists::<CurrentRegistries>),
                    sync_weather_roofs
                        .after(SessionSet::Derive)
                        .run_if(resource_exists::<Roofs>),
                ),
            )
            .add_systems(
                FixedPreUpdate,
                record_previous_ticks.run_if(resource_exists::<SkyEnvironment>),
            )
            .add_systems(
                PostUpdate,
                (
                    update_camera_medium,
                    clear_world_fog.run_if(resource_removed::<SkyEnvironment>),
                    evaluate_sky.run_if(resource_exists::<SkyEnvironment>),
                )
                    .chain()
                    .after(TransformSystems::Propagate),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(ExtractSchedule, extract_sky);
        }
    }
}

const OCCLUDER_ANGLES: [f32; 2] = [-1.0, -8.0];
const OCCLUDER_ANGLES_BELOW_MIN_Y: [f32; 2] = [15.0, 10.0];

const CLOUD_BLOCKS_PER_TICK: f64 = 0.030000001;

const BLOCK_LIGHT_FACTOR: f32 = 1.4;

const CLOUD_DRIFT_SPAN: f64 = 4096.0 * 12.0;

#[derive(Resource)]
pub struct SkyEnvironment {
    attributes: DimensionAttributes,
    layout: SkyLayout,
    statics: SkyStatic,
    clock: Option<Id<WorldClockKey>>,
    min_y: f32,
}

impl SkyEnvironment {
    pub fn key(&self) -> SkyKey {
        self.statics.key
    }

    pub fn drift(&self, clocks: &WorldClocks) -> f32 {
        cloud_drift(
            self.clock
                .and_then(|clock| clocks.get(clock))
                .map_or(0.0, |state| {
                    state.total_ticks as f64 + f64::from(state.partial_tick)
                }),
        )
    }

    fn value(&self, frame: &SkyFrame, attribute: EnvironmentAttribute) -> SkyValue {
        frame
            .get(attribute)
            .or_else(|| self.statics.get(attribute))
            .unwrap_or(SkyValue::Scalar(0.0))
    }

    fn scalar(&self, frame: &SkyFrame, attribute: EnvironmentAttribute) -> f32 {
        match self.value(frame, attribute) {
            SkyValue::Scalar(scalar) => scalar,
            SkyValue::Color(_) => 0.0,
        }
    }

    pub fn uniform(&self, frame: &SkyFrame, drift: f32) -> SkyUniform {
        let color = |attribute| self.value(frame, attribute).color();
        let sunrise = color(EnvironmentAttribute::VisualSunriseSunsetColor);
        let cloud = color(EnvironmentAttribute::VisualCloudColor);
        let [occluder_low, occluder_high] = if frame.camera_below(self.min_y) {
            OCCLUDER_ANGLES_BELOW_MIN_Y
        } else {
            OCCLUDER_ANGLES
        };
        SkyUniform {
            disc: raw(color(EnvironmentAttribute::VisualSkyColor), 0.0),
            sunrise: rgba(sunrise, alpha(sunrise)),
            angles: [
                self.scalar(frame, EnvironmentAttribute::VisualSunAngle)
                    .to_radians(),
                self.scalar(frame, EnvironmentAttribute::VisualMoonAngle)
                    .to_radians(),
                self.scalar(frame, EnvironmentAttribute::VisualStarAngle)
                    .to_radians(),
                Srgba::gamma_function(
                    self.scalar(frame, EnvironmentAttribute::VisualStarBrightness),
                ),
            ],
            moon: [
                1.0 + self.scalar(frame, EnvironmentAttribute::VisualMoonPhase),
                1.0 - frame.rain,
                0.0,
                0.0,
            ],
            fog: Vec3::from_array(frame.fog.color)
                .extend(frame.fog.sky_end)
                .to_array(),
            cloud_color: rgba(cloud, alpha(cloud)),
            cloud: [
                self.scalar(frame, EnvironmentAttribute::VisualCloudHeight),
                drift,
                frame.fog.cloud_end,
                0.0,
            ],
            sky_light: raw(
                color(EnvironmentAttribute::VisualSkyLightColor),
                self.scalar(frame, EnvironmentAttribute::VisualSkyLightFactor),
            ),
            block_light: raw(
                color(EnvironmentAttribute::VisualBlockLightTint),
                BLOCK_LIGHT_FACTOR,
            ),
            ambient: raw(color(EnvironmentAttribute::VisualAmbientLightColor), 0.0),
            occluder: [
                occluder_low,
                occluder_high,
                self.scalar(frame, EnvironmentAttribute::VisualHasSkyOccluder),
                0.0,
            ],
        }
    }

    fn fog_inputs(
        &self,
        frame: &SkyFrame,
        render_distance: u8,
        cloud_distance: u8,
        view_east: f32,
        rain_fog_factor: f32,
    ) -> FogInputs {
        let color = |attribute| self.value(frame, attribute).color();
        let sunrise = color(EnvironmentAttribute::VisualSunriseSunsetColor);
        FogInputs {
            fog_color: rgb(color(EnvironmentAttribute::VisualFogColor)).to_array(),
            sky_color: rgb(color(EnvironmentAttribute::VisualSkyColor)).to_array(),
            sunrise_color: rgb(sunrise).to_array(),
            sunrise_alpha: alpha(sunrise),
            sun_angle: self.scalar(frame, EnvironmentAttribute::VisualSunAngle),
            fog_start_distance: self.scalar(frame, EnvironmentAttribute::VisualFogStartDistance),
            fog_end_distance: self.scalar(frame, EnvironmentAttribute::VisualFogEndDistance),
            sky_fog_end_distance: self.scalar(frame, EnvironmentAttribute::VisualSkyFogEndDistance),
            cloud_fog_end_distance: self
                .scalar(frame, EnvironmentAttribute::VisualCloudFogEndDistance),
            render_distance,
            cloud_distance,
            view_east,
            rain_level: frame.rain,
            thunder_level: frame.thunder * frame.rain,
            water_fog_color: rgb(color(EnvironmentAttribute::VisualWaterFogColor)).to_array(),
            water_fog_start_distance: self
                .scalar(frame, EnvironmentAttribute::VisualWaterFogStartDistance),
            water_fog_end_distance: self
                .scalar(frame, EnvironmentAttribute::VisualWaterFogEndDistance),
            rain_fog_factor,
        }
    }
}

fn clear_sky(
    mut commands: Commands,
    mut medium: ResMut<ActiveCameraMedium>,
    mut underwater_overlay: ResMut<UnderwaterOverlayActive>,
    mut rain_fog: ResMut<RainFogFactor>,
    mut roofs: Option<ResMut<Roofs>>,
    mut lightning: Option<ResMut<LightningState>>,
) {
    commands.remove_resource::<SkyEnvironment>();
    medium.set_if_neq(ActiveCameraMedium(CameraMedium::Air));
    underwater_overlay.set_if_neq(UnderwaterOverlayActive(false));
    rain_fog.set_if_neq(RainFogFactor(0.0));
    if let Some(roofs) = roofs.as_deref_mut() {
        roofs.clear();
    }
    if let Some(lightning) = lightning.as_deref_mut() {
        lightning.clear();
    }
}

fn sync_weather_roofs(
    mut changes: MessageReader<ColumnChange>,
    columns: Option<Res<ColumnStore>>,
    blocks: Option<Res<Blocks>>,
    origin: Option<Res<CameraOrigin>>,
    dimension: Query<&CurrentDimension>,
    registries: Option<Res<CurrentRegistries>>,
    mut roofs: ResMut<Roofs>,
) {
    let sky_light = dimension.single().ok().is_none_or(|current| {
        registries
            .as_deref()
            .and_then(|reg| reg.registry::<DimensionTypeFile>())
            .and_then(|types| {
                let id = Id::checked(current.dimension_type.number(), types.len())?;
                types
                    .get(id)
                    .map(|file| file.has_skylight && !file.has_ceiling)
            })
            .unwrap_or_else(|| {
                let key = current.key.as_str();
                key != "minecraft:the_nether" && key != "minecraft:the_end"
            })
    });
    roofs.set_sky_light(sky_light);

    let (Some(columns), Some(blocks)) = (columns, blocks) else {
        changes.clear();
        roofs.clear();
        return;
    };
    if blocks.is_changed() {
        roofs.clear();
    }

    for change in changes.read() {
        match change {
            ColumnChange::Arrived(pos, column) => {
                roofs.scan_column(*pos, column, &blocks);
            }
            ColumnChange::Departed(pos, _) => {
                roofs.remove_column(*pos);
            }
            ColumnChange::Reblocked(at, _) => {
                let col_pos = ColumnPos::from(*at);
                if let Some(column) = columns.get(col_pos) {
                    roofs.update_block(*at, column, &blocks);
                }
            }
            ColumnChange::Filled(section) => {
                roofs.mark_filled_section(*section);
                let col_pos = ColumnPos::new(section.x, section.z);
                if let Some(column) = columns.get(col_pos) {
                    roofs.scan_column(col_pos, column, &blocks);
                }
            }
            ColumnChange::Relit(..) | ColumnChange::Signed(_) => {}
        }
    }

    if let Some(origin) = origin {
        for dz in -2..=2 {
            for dx in -2..=2 {
                let pos = ColumnPos::new(origin.section.x + dx, origin.section.z + dz);
                if !roofs.has_column(pos)
                    && let Some(column) = columns.get(pos)
                {
                    roofs.scan_column(pos, column, &blocks);
                }
            }
        }
    }
}

fn clear_world_fog(mut fog: ResMut<WorldFog>) {
    fog.set_if_neq(WorldFog::default());
}

fn build_sky_environment(
    current: Single<&CurrentDimension, Changed<CurrentDimension>>,
    registries: Res<CurrentRegistries>,
    clocks: Res<WorldClocks>,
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
    } = &**current;
    let attributes =
        match DimensionAttributes::of_dimension(&registries, dimension, *dimension_type) {
            Ok(attributes) => attributes,
            Err(error) => {
                error!(%dimension, %error, "no environment to draw a sky from");
                commands.remove_resource::<SkyEnvironment>();
                return;
            }
        };
    let type_id = Id::checked(dimension_type.number(), dimension_types.len());
    let layout = SkyLayout::derive(&attributes);

    let mut ticks = Vec::new();
    attributes.clock_ticks(&clocks, &mut ticks);
    let statics = layout.constants(&attributes, &EnvironmentContext { ticks: &ticks });

    let file = type_id.and_then(|id| dimension_types.get(id));
    let clock = file.and_then(|file| file.default_clock);
    let min_y = file.map_or(f32::MIN, |file| file.min_y as f32);

    info!(
        %dimension,
        dimension_type = ?type_id.and_then(|id| dimension_types.name(id)).map(ToString::to_string),
        skybox = ?statics.key.skybox,
        effects = ?statics.key.effects,
        draws = statics.key.draws(),
        clock = ?clock
            .and_then(|clock| Id::checked(clock.number(), world_clocks.len()))
            .and_then(|clock| world_clocks.name(clock))
            .map(ToString::to_string),
        "built the sky environment"
    );
    commands.insert_resource(SkyEnvironment {
        attributes,
        layout,
        statics,
        clock,
        min_y,
    });
}

#[derive(Resource, Default)]
struct PreviousClockTicks(Vec<i64>);

fn record_previous_ticks(
    environment: Res<SkyEnvironment>,
    clocks: Res<WorldClocks>,
    mut previous: ResMut<PreviousClockTicks>,
) {
    environment.attributes.clock_ticks(&clocks, &mut previous.0);
}

#[derive(bevy::ecs::system::SystemParam)]
struct FrameClocks<'w> {
    clocks: Res<'w, WorldClocks>,
    previous: Res<'w, PreviousClockTicks>,
    fixed: Option<Res<'w, Time<Fixed>>>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct SkyFogContext<'w> {
    columns: Option<Res<'w, ColumnStore>>,
    registries: Option<Res<'w, CurrentRegistries>>,
    world_position: Option<Res<'w, CameraWorldPosition>>,
    origin: Option<Res<'w, CameraOrigin>>,
    time: Option<Res<'w, Time>>,
    medium: Res<'w, ActiveCameraMedium>,
    cloud_distance: Option<Res<'w, CloudDistance>>,
    rain_fog: ResMut<'w, RainFogFactor>,
}

const TICKS_PER_SECOND: f32 = 20.0;

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the lint counts the clone of the AttributeValue base value of each sky attribute; the sky fields are colors and floats and never hold a heap variant"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
fn evaluate_sky(
    environment: Res<SkyEnvironment>,
    frame_clocks: FrameClocks,
    weather: Res<WeatherLevel>,
    render_distance: Res<RenderDistance>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    mut fog_ctx: SkyFogContext,
    mut frame: ResMut<SkyFrame>,
    clear: ResMut<ClearColor>,
    mut world_fog: ResMut<WorldFog>,
    mut ticks: Local<Vec<i64>>,
    mut water_vision_ticks: Local<f32>,
) {
    environment
        .attributes
        .clock_ticks(&frame_clocks.clocks, &mut ticks);
    let previous = &frame_clocks.previous.0;
    let previous_ticks: &[i64] = if previous.len() == ticks.len() {
        previous
    } else {
        &ticks
    };
    let time = SkyTime {
        previous: EnvironmentContext {
            ticks: previous_ticks,
        },
        current: EnvironmentContext { ticks: &ticks },
        partial: frame_clocks
            .fixed
            .map_or(1.0, |fixed| fixed.overstep_fraction()),
    };
    environment.layout.evaluate(
        &environment.attributes,
        &time,
        camera.translation(),
        *weather,
        &mut frame,
    );
    let camera_world = match (fog_ctx.world_position.as_deref(), fog_ctx.origin.as_deref()) {
        (Some(world), _) => world.0,
        (None, Some(origin)) => origin.section.as_dvec3() * 16.0 + origin.offset.as_dvec3(),
        (None, None) => camera.translation().as_dvec3(),
    };
    let cell = BlockPos::new(
        camera_world.x.floor() as i32,
        camera_world.y.floor() as i32,
        camera_world.z.floor() as i32,
    );
    let sky_light = fog_ctx
        .columns
        .as_deref()
        .and_then(|columns| columns.light(cell).ok())
        .map_or(15, |packed| packed & 0x0f);
    let has_precipitation = fog_ctx
        .columns
        .as_deref()
        .and_then(|columns| columns.biome_at(cell).ok())
        .and_then(|biome_id| {
            let biomes = fog_ctx.registries.as_deref()?.registry::<BiomeFile>()?;
            let id = Id::checked(biome_id, biomes.len())?;
            biomes.get(id).map(|biome| biome.has_precipitation)
        })
        .unwrap_or(true);
    let delta_ticks = fog_ctx
        .time
        .as_deref()
        .map_or(0.0, |time| time.delta_secs() * TICKS_PER_SECOND);
    let next_rain_fog = step_rain_fog_factor(
        fog_ctx.rain_fog.0,
        frame.rain,
        sky_light,
        has_precipitation,
        delta_ticks,
    );
    fog_ctx.rain_fog.set_if_neq(RainFogFactor(next_rain_fog));

    let cloud_distance = fog_ctx
        .cloud_distance
        .as_deref()
        .copied()
        .unwrap_or_default()
        .clamped();
    let mut inputs = environment.fog_inputs(
        &frame,
        render_distance.0,
        cloud_distance,
        camera.forward().x,
        next_rain_fog,
    );
    if fog_ctx.medium.0 == CameraMedium::Water {
        *water_vision_ticks = (*water_vision_ticks + delta_ticks).min(600.0);
        let vision = if *water_vision_ticks < 100.0 {
            (*water_vision_ticks / 100.0) * 0.6
        } else {
            0.6 + ((*water_vision_ticks - 100.0) / 500.0) * 0.4
        };
        inputs.water_fog_end_distance *= vision.max(0.25);
    } else {
        *water_vision_ticks = 0.0;
    }
    let fog = frame.derive_fog_for_medium(&inputs, fog_ctx.medium.0);
    let [red, green, blue] = fog.color;
    clear
        .map_unchanged(|clear| &mut clear.0)
        .set_if_neq(Color::srgb(red, green, blue));
    world_fog.set_if_neq(WorldFog {
        color: fog.color,
        environmental: fog.environmental,
        render_distance: fog.render_distance,
    });
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "the sky uniform follows the world clocks and the camera on each frame, and the render world must drop the sky on the frame that the main world loses its environment"
    )
)]
fn extract_sky(
    mut commands: Commands,
    sources: Extract<(Option<Res<SkyEnvironment>>, Option<Res<SkyTextures>>)>,
    frame: Extract<Res<SkyFrame>>,
    clocks: Extract<Res<WorldClocks>>,
    only: Extract<Option<Res<SkyDrawsOnly>>>,
    clouds: Extract<Res<Clouds>>,
    extracted: Option<ResMut<ExtractedSky>>,
) {
    let (Some(environment), Some(textures)) = (sources.0.as_ref(), sources.1.as_ref()) else {
        if extracted.is_some() {
            commands.remove_resource::<ExtractedSky>();
        }
        return;
    };
    let mut effects = environment.key().effects;
    if let Some(only) = only.as_ref() {
        effects &= only.0;
    }
    if **clouds == Clouds::Off {
        effects.remove(SkyEffects::CLOUDS);
    }
    let sky = ExtractedSky {
        uniform: environment.uniform(&frame, environment.drift(&clocks)),
        effects,
        celestials: textures.celestials.id(),
        clouds: textures.clouds.id(),
    };
    match extracted {
        Some(mut extracted) => *extracted = sky,
        None => commands.insert_resource(sky),
    }
}

fn cloud_drift(ticks: f64) -> f32 {
    (ticks * CLOUD_BLOCKS_PER_TICK).rem_euclid(CLOUD_DRIFT_SPAN) as f32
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

fn request_sources(mut commands: Commands, asset_server: Res<AssetServer>) {
    let load = |path: String| {
        asset_server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| {
                settings.asset_usage = RenderAssetUsages::MAIN_WORLD;
            })
            .load(AssetPath::from(path).with_source(vanilla_source::SOURCE))
    };
    commands.insert_resource(SkySources {
        celestials: celestial_paths().map(load).collect(),
        clouds: CLOUD_LAYERS
            .iter()
            .map(|path| load((*path).to_owned()))
            .collect(),
    });
    commands.insert_resource(load_weather_textures(&asset_server));
}

fn assemble_arrays(
    mut events: MessageReader<AssetEvent<Image>>,
    sources: Res<SkySources>,
    mut images: ResMut<Assets<Image>>,
    assembled: Option<Res<SkyTextures>>,
    mut created: Local<bool>,
    mut commands: Commands,
) {
    let mut touched = false;
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                touched |= sources.handles().any(|handle| handle.id() == *id);
            }
            _ => {}
        }
    }
    if !touched || sources.handles().any(|handle| images.get(handle).is_none()) {
        return;
    }
    if *created && assembled.is_none() {
        return;
    }

    let (celestials, clouds) = match assemble(&images, &sources) {
        Ok(arrays) => arrays,
        Err(err) => {
            error!("{err}");
            return;
        }
    };

    log_array("celestials", &celestials);
    log_array("clouds", &clouds);

    if let Some(existing) =
        assembled.map(|existing| (existing.celestials.clone(), existing.clouds.clone()))
    {
        for (handle, rebuilt) in [(&existing.0, celestials), (&existing.1, clouds)] {
            if let Some(mut slot) = images.get_mut(handle) {
                *slot = rebuilt;
            } else {
                error!("the assembled sky array vanished from Assets<Image>");
            }
        }
    } else {
        commands.insert_resource(SkyTextures {
            celestials: images.add(celestials),
            clouds: images.add(clouds),
        });
        *created = true;
    }
}

fn assemble(images: &Assets<Image>, sources: &SkySources) -> Result<(Image, Image), String> {
    let mut format = None;
    let celestials = array(images, &sources.celestials, &mut format)?;
    let clouds = array(images, &sources.clouds, &mut format)?;
    let side = clouds.texture_descriptor.size.width;
    if !side.is_power_of_two() {
        return Err(format!(
            "the cloud field is {side}x{side}, and the march can only wrap a power of two"
        ));
    }
    Ok((celestials, clouds))
}

fn array(
    images: &Assets<Image>,
    handles: &[Handle<Image>],
    format: &mut Option<TextureFormat>,
) -> Result<Image, String> {
    let mut side = 0;
    let mut pixels = Vec::new();
    for handle in handles {
        let path = handle.path().map(ToString::to_string).unwrap_or_default();
        let image = images
            .get(handle)
            .ok_or_else(|| format!("{path} is not loaded"))?;
        let (width, height) = (image.width(), image.height());
        if width != height {
            return Err(format!("{path} is {width}x{height}, not square"));
        }
        if side != 0 && width != side {
            return Err(format!(
                "{path} is {width}x{width} where the layers before it were {side}x{side}"
            ));
        }
        side = width;
        let layer_format = image.texture_descriptor.format;
        let earlier_format = *format.get_or_insert(layer_format);
        if earlier_format != layer_format {
            return Err(format!(
                "{path} is {layer_format:?} where the layers before it were {earlier_format:?}"
            ));
        }
        let data = image
            .data
            .as_deref()
            .ok_or_else(|| format!("{path} kept no pixel data in the main world"))?;
        pixels.extend_from_slice(data);
    }

    let format = format.ok_or_else(|| "a layer list is never empty".to_owned())?;
    let mut array = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: handles.len() as u32,
        },
        TextureDimension::D2,
        pixels,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    array.sampler = ImageSampler::nearest();
    if handles.len() > 1 {
        array.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
    }
    Ok(array)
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

    #[test]
    fn cloud_distance_defaults_and_clamps_to_valid_range() {
        assert_eq!(CloudDistance::default().0, CLOUD_DISTANCE_DEFAULT);
        assert_eq!(CloudDistance(0).clamped(), *CLOUD_DISTANCE_RANGE.start());
        assert_eq!(CloudDistance(32).clamped(), 32);
        assert_eq!(CloudDistance(200).clamped(), *CLOUD_DISTANCE_RANGE.end());
    }

    mod jar {
        use super::*;

        #[test]
        fn every_layer_path_names_a_file_in_the_corpus() {
            for path in celestial_paths().chain(CLOUD_LAYERS.iter().map(|p| (*p).to_owned())) {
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
}

#[cfg(test)]
mod sky_regression {
    use mcrs_minecraft_dimension::Skybox;
    use mcrs_minecraft_dimension_environment::environment::{
        DimensionAttributes, DimensionEnvironment,
    };
    use mcrs_minecraft_environment::ClockTime;
    use mcrs_minecraft_environment::Timeline;
    use mcrs_minecraft_environment_attribute::ModifierMap;

    use super::*;
    use crate::sky_state::{test_clock_count, test_resolved};
    use mcrs_minecraft_registries::Named;
    use mcrs_minecraft_resource::ResourceKeyBuf;

    #[derive(serde::Deserialize)]
    struct Dimension {
        has_skylight: bool,
        has_ceiling: bool,
        min_y: i32,
        #[serde(default)]
        skybox: Skybox,
        #[serde(default)]
        attributes: ModifierMap,
    }

    fn read<T: serde::de::DeserializeOwned>(relative: &str) -> T {
        let path = mcrs_minecraft_client_jar::vanilla_dir()
            .expect("the vanilla data pack is installed")
            .join(relative);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[derive(serde::Deserialize)]
    struct TimelineTag {
        values: Vec<String>,
    }

    fn tagged_timelines(tag: &str, out: &mut Vec<Timeline>) {
        let file: TimelineTag = read(&format!(
            "tags/timeline/{}.json",
            tag.trim_start_matches("minecraft:")
        ));
        for entry in &file.values {
            match entry.strip_prefix('#') {
                Some(nested) => tagged_timelines(nested, out),
                None => out.push(test_resolved(read::<Timeline<Named>>(&format!(
                    "timeline/{}.json",
                    entry.trim_start_matches("minecraft:")
                )))),
            }
        }
    }

    fn overworld() -> SkyEnvironment {
        let dimension: Dimension = read("dimension_type/overworld.json");
        let mut timelines = Vec::new();
        tagged_timelines("in_overworld", &mut timelines);
        let attributes = DimensionAttributes::build(
            &DimensionEnvironment {
                attributes: &dimension.attributes,
                skybox: dimension.skybox,
                can_have_weather: dimension.has_skylight && !dimension.has_ceiling,
            },
            &timelines.iter().collect::<Vec<_>>(),
            test_clock_count(),
        )
        .unwrap();
        let layout = SkyLayout::derive(&attributes);
        let statics = layout.constants(&attributes, &EnvironmentContext { ticks: &[] });
        SkyEnvironment {
            attributes,
            layout,
            statics,
            clock: None,
            min_y: dimension.min_y as f32,
        }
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

    fn packed(ticks: i64, camera: Vec3) -> SkyUniform {
        let environment = overworld();
        let resolved = ticks_at(&environment.attributes, ticks);
        let mut frame = SkyFrame::default();
        environment.layout.evaluate(
            &environment.attributes,
            &SkyTime {
                previous: EnvironmentContext { ticks: &resolved },
                current: EnvironmentContext { ticks: &resolved },
                partial: 0.0,
            },
            camera,
            WeatherLevel::default(),
            &mut frame,
        );
        environment.uniform(&frame, cloud_drift(ticks as f64))
    }

    #[test]
    fn the_occluder_rises_above_the_horizon_only_from_below_the_lowest_block() {
        for (eye_y, occluder) in [(-64.0, [-1.0, -8.0, 1.0]), (-64.5, [15.0, 10.0, 1.0])] {
            let packed = packed(6000, Vec3::new(0.0, eye_y, 0.0)).occluder;
            assert_eq!(packed[..3], occluder, "eye at {eye_y}");
        }
    }

    #[test]
    fn the_moon_walks_its_phases_and_returns_to_the_first() {
        let layer = |day: i64| packed(day * 24000 + 18000, Vec3::ZERO).moon[0];
        assert_eq!(
            layer(0),
            1.0,
            "the first night is the full moon, celestial layer 1"
        );
        assert_eq!(layer(3), 4.0);
        assert_eq!(layer(8), 1.0);
    }

    #[test]
    fn the_clouds_drift_with_the_clock_and_wrap_inside_the_widest_field() {
        assert_eq!(cloud_drift(0.0), 0.0);
        assert!(
            (cloud_drift(6000.0) - 180.0).abs() < 1e-3,
            "{}",
            cloud_drift(6000.0)
        );
        let span = 4096.0 * 12.0;
        let a_lot = 1_000_000_000.0;
        assert!(cloud_drift(a_lot) < span as f32);
        assert_eq!(
            cloud_drift(a_lot),
            cloud_drift(a_lot + span / CLOUD_BLOCKS_PER_TICK)
        );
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
        assert_eq!(environment.drift(&clocks), 0.0);

        environment.clock = Some(overworld_clock);
        assert_eq!(environment.drift(&clocks), cloud_drift(6000.0));
    }
}
