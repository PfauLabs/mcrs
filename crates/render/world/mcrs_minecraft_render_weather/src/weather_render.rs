use bevy::asset::AssetPath;
use bevy::image::{
    ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
};
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture};
use bevy::shader::Shader;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_render_deferred::{DeferredFrame, loaded, nearest_sampler};
use mcrs_minecraft_render_format::WORLD_IMAGE_FORMAT;
use mcrs_minecraft_render_frame::{
    CameraOrigin, CameraWorldPosition, UnderwaterOverlayActive, WorldFrameView, descriptor,
    uniform_buffer,
};
use mcrs_minecraft_render_terrain::WorldFog;
use mcrs_minecraft_resource_set::vanilla_source;

use crate::climate::BiomeClimateTable;
use crate::lightning::{LightningState, LightningVertex, build_lightning_vertices};
use crate::precipitation::{WeatherVertex, build_precipitation_mesh};
use crate::roofs::Roofs;
use crate::weather_bindings::{
    WEATHER_FRAME_SIZE, WeatherFrameEntries, WeatherFrameUniform, WeatherTextureEntries,
};

pub const RAIN_TEXTURE: &str = "minecraft/textures/environment/rain.png";
pub const SNOW_TEXTURE: &str = "minecraft/textures/environment/snow.png";
pub const UNDERWATER_TEXTURE: &str = "minecraft/textures/misc/underwater.png";

const UNDERWATER_ALPHA: f32 = 0.10;

const ADDITIVE_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

#[derive(Resource, Clone)]
pub struct WeatherTextures {
    pub rain: Handle<Image>,
    pub snow: Handle<Image>,
    pub underwater: Handle<Image>,
}

#[must_use]
pub fn load_weather_textures(asset_server: &AssetServer) -> WeatherTextures {
    let load = |path: &'static str| {
        asset_server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| {
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    mag_filter: ImageFilterMode::Nearest,
                    min_filter: ImageFilterMode::Nearest,
                    ..default()
                });
            })
            .load(AssetPath::from(path).with_source(vanilla_source::SOURCE))
    };
    WeatherTextures {
        rain: load(RAIN_TEXTURE),
        snow: load(SNOW_TEXTURE),
        underwater: load(UNDERWATER_TEXTURE),
    }
}

#[derive(Resource, Clone, Default)]
pub(crate) struct PreparedWeather {
    pub(crate) rain: Vec<WeatherVertex>,
    pub(crate) snow: Vec<WeatherVertex>,
    pub(crate) lightning: Vec<LightningVertex>,
    pub(crate) rain_level: f32,
    pub(crate) flash_intensity: f32,
    pub(crate) elapsed_secs: f32,
}

#[derive(Resource, Clone, Default)]
pub(crate) struct ExtractedWeather {
    pub(crate) rain: Vec<WeatherVertex>,
    pub(crate) snow: Vec<WeatherVertex>,
    pub(crate) lightning: Vec<LightningVertex>,
    pub(crate) rain_level: f32,
    pub(crate) flash_intensity: f32,
    pub(crate) elapsed_secs: f32,
    pub(crate) rain_texture: Option<AssetId<Image>>,
    pub(crate) snow_texture: Option<AssetId<Image>>,
    pub(crate) underwater_texture: Option<AssetId<Image>>,
}

pub(crate) fn build_weather_geometry(
    origin: Option<Res<CameraOrigin>>,
    world_position: Option<Res<CameraWorldPosition>>,
    weather: Option<Res<WeatherLevel>>,
    roofs: Res<Roofs>,
    climates: Res<BiomeClimateTable>,
    lightning: Res<LightningState>,
    time: Option<Res<Time>>,
    mut prepared: ResMut<PreparedWeather>,
) {
    let elapsed_secs = time.map_or(0.0, |time| time.elapsed_secs());
    let rain_level = weather.map_or(0.0, |weather| weather.rain);
    prepared.rain_level = rain_level;
    prepared.flash_intensity = lightning.flash_intensity;
    prepared.elapsed_secs = elapsed_secs;

    let Some(origin) = origin else {
        prepared.rain.clear();
        prepared.snow.clear();
        prepared.lightning.clear();
        return;
    };
    let camera = match world_position.as_deref() {
        Some(world) => world.0,
        None => origin.section.as_dvec3() * 16.0 + origin.offset.as_dvec3(),
    };
    let mesh = build_precipitation_mesh(camera, rain_level, elapsed_secs, &roofs, &climates);
    prepared.rain = mesh.rain;
    prepared.snow = mesh.snow;
    prepared.lightning = build_lightning_vertices(&lightning.bolts, origin.section);
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "weather vertices, scroll offset, and lightning flash update on every active frame"
    )
)]
pub(crate) fn extract_weather(
    mut commands: Commands,
    prepared: Extract<Option<Res<PreparedWeather>>>,
    textures: Extract<Option<Res<WeatherTextures>>>,
    existing: Option<ResMut<ExtractedWeather>>,
) {
    let next = match prepared.as_ref() {
        Some(prepared) => ExtractedWeather {
            rain: prepared.rain.clone(),
            snow: prepared.snow.clone(),
            lightning: prepared.lightning.clone(),
            rain_level: prepared.rain_level,
            flash_intensity: prepared.flash_intensity,
            elapsed_secs: prepared.elapsed_secs,
            rain_texture: textures.as_ref().map(|t| t.rain.id()),
            snow_texture: textures.as_ref().map(|t| t.snow.id()),
            underwater_texture: textures.as_ref().map(|t| t.underwater.id()),
        },
        None => ExtractedWeather::default(),
    };
    match existing {
        Some(mut extracted) => *extracted = next,
        None => commands.insert_resource(next),
    }
}

#[derive(Default)]
struct VertexArena {
    buffer: Option<Buffer>,
    capacity: u64,
    count: u32,
}

impl VertexArena {
    fn write<T: bytemuck::Pod>(
        &mut self,
        label: &'static str,
        vertices: &[T],
        device: &RenderDevice,
        queue: &RenderQueue,
    ) {
        self.count = vertices.len() as u32;
        let bytes: &[u8] = bytemuck::cast_slice(vertices);
        if bytes.is_empty() {
            return;
        }
        let needed = bytes.len() as u64;
        if self.buffer.is_none() || self.capacity < needed {
            let capacity = (needed * 2).next_power_of_two();
            self.buffer = Some(device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: capacity,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity = capacity;
        }
        if let Some(buffer) = &self.buffer {
            queue.write_buffer(buffer, 0, bytes);
        }
    }
}

#[derive(Resource)]
pub(crate) struct WeatherPass {
    frame_layout: BindGroupLayoutDescriptor,
    texture_layout: BindGroupLayoutDescriptor,
    precip_pipeline: CachedRenderPipelineId,
    underwater_pipeline: CachedRenderPipelineId,
    lightning_pipeline: CachedRenderPipelineId,
    flash_pipeline: CachedRenderPipelineId,
    frame_buffer: Buffer,
    depth_sampler: Sampler,
    repeat_sampler: Sampler,
    frame_bind: Option<(TextureId, BindGroup)>,
    rain_bind: Option<(AssetId<Image>, BindGroup)>,
    snow_bind: Option<(AssetId<Image>, BindGroup)>,
    underwater_bind: Option<(AssetId<Image>, BindGroup)>,
    rain: VertexArena,
    snow: VertexArena,
    lightning: VertexArena,
    flash_intensity: f32,
    underwater: bool,
}

pub(crate) fn init_weather_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let frame_layout = WeatherFrameEntries::layout();
    let texture_layout = WeatherTextureEntries::layout();
    let weather_shader: Handle<Shader> =
        asset_server.load("embedded://mcrs_minecraft_render_weather/shaders/weather.wesl");
    let lightning_shader: Handle<Shader> =
        asset_server.load("embedded://mcrs_minecraft_render_weather/shaders/lightning.wesl");

    let precip_pipeline =
        queue_precip_pipeline(&frame_layout, &texture_layout, &weather_shader, &cache);
    let underwater_pipeline =
        queue_underwater_pipeline(&frame_layout, &texture_layout, &weather_shader, &cache);
    let lightning_pipeline = queue_lightning_pipeline(&frame_layout, &lightning_shader, &cache);
    let flash_pipeline = queue_flash_pipeline(&frame_layout, &lightning_shader, &cache);

    let repeat_sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("weather repeat"),
        address_mode_u: AddressMode::Repeat,
        address_mode_v: AddressMode::Repeat,
        address_mode_w: AddressMode::Repeat,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..SamplerDescriptor::default()
    });

    commands.insert_resource(WeatherPass {
        frame_layout,
        texture_layout,
        precip_pipeline,
        underwater_pipeline,
        lightning_pipeline,
        flash_pipeline,
        frame_buffer: uniform_buffer("weather frame", WEATHER_FRAME_SIZE, &device),
        depth_sampler: nearest_sampler(&device),
        repeat_sampler,
        frame_bind: None,
        rain_bind: None,
        snow_bind: None,
        underwater_bind: None,
        rain: VertexArena::default(),
        snow: VertexArena::default(),
        lightning: VertexArena::default(),
        flash_intensity: 0.0,
        underwater: false,
    });
}

fn vertex_attr(format: VertexFormat, offset: u64, shader_location: u32) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn queue_precip_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "weather precipitation".into(),
        vec![frame_layout.clone(), texture_layout.clone()],
        shader,
        "vertex_precip".into(),
        "fragment_precip".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: size_of::<WeatherVertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    vertex_attr(VertexFormat::Sint32x3, 0, 0),
                    vertex_attr(VertexFormat::Float32x3, 12, 1),
                    vertex_attr(VertexFormat::Float32x2, 24, 2),
                    vertex_attr(VertexFormat::Float32x4, 32, 3),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        ..base
    })
}

fn queue_underwater_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "underwater overlay".into(),
        vec![frame_layout.clone(), texture_layout.clone()],
        shader,
        "vertex_underwater".into(),
        "fragment_underwater".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        ..base
    })
}

fn queue_lightning_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "weather lightning".into(),
        vec![frame_layout.clone()],
        shader,
        "vertex_lightning".into(),
        "fragment_lightning".into(),
        WORLD_IMAGE_FORMAT,
        Some(ADDITIVE_BLEND),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: size_of::<LightningVertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    vertex_attr(VertexFormat::Sint32x3, 0, 0),
                    vertex_attr(VertexFormat::Float32x3, 12, 1),
                    vertex_attr(VertexFormat::Float32x4, 24, 2),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        ..base
    })
}

fn queue_flash_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "weather lightning flash".into(),
        vec![frame_layout.clone()],
        shader,
        "vertex_flash".into(),
        "fragment_flash".into(),
        WORLD_IMAGE_FORMAT,
        Some(ADDITIVE_BLEND),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        ..base
    })
}

pub(crate) fn prepare_weather(
    pass: Option<ResMut<WeatherPass>>,
    extracted: Option<Res<ExtractedWeather>>,
    frame_view: Option<Res<WorldFrameView>>,
    fog: Option<Res<WorldFog>>,
    underwater_overlay: Option<Res<UnderwaterOverlayActive>>,
    views: Query<&ExtractedView, With<Camera3d>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(extracted)) = (pass, extracted) else {
        return;
    };
    pass.flash_intensity = extracted.flash_intensity;
    pass.underwater = underwater_overlay.is_some_and(|overlay| overlay.0);

    if let Some(WorldFrameView(view_data)) = frame_view.as_deref() {
        let fog = fog.as_deref().copied().unwrap_or_default();
        let (scroll_u, scroll_v) = views.iter().next().map_or((0.0, 0.0), |view| {
            let (yaw, pitch, _) = view.world_from_view.rotation().to_euler(EulerRot::YXZ);
            (
                -yaw / core::f32::consts::TAU * 2.0 + extracted.elapsed_secs * 0.04,
                pitch / core::f32::consts::TAU * 2.0 + extracted.elapsed_secs * 0.025,
            )
        });
        let uniform = WeatherFrameUniform {
            clip_from_relative: view_data.clip_from_relative.to_cols_array(),
            camera_section: [
                view_data.camera_section.x,
                view_data.camera_section.y,
                view_data.camera_section.z,
                0,
            ],
            camera_offset_time: [
                view_data.camera_offset.x,
                view_data.camera_offset.y,
                view_data.camera_offset.z,
                extracted.elapsed_secs,
            ],
            fog_color_flash: [
                fog.color[0],
                fog.color[1],
                fog.color[2],
                extracted.flash_intensity,
            ],
            fog_ramps: [
                fog.environmental.start,
                fog.environmental.end,
                fog.render_distance.start,
                fog.render_distance.end,
            ],
            overlay_params: [
                scroll_u,
                scroll_v,
                if pass.underwater {
                    UNDERWATER_ALPHA
                } else {
                    0.0
                },
                extracted.rain_level,
            ],
        };
        queue.write_buffer(&pass.frame_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    pass.rain
        .write("weather rain vertices", &extracted.rain, &device, &queue);
    pass.snow
        .write("weather snow vertices", &extracted.snow, &device, &queue);
    pass.lightning.write(
        "weather lightning vertices",
        &extracted.lightning,
        &device,
        &queue,
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "cached bind groups are only updated when the depth texture or image asset id changes"
    )
)]
pub(crate) fn prepare_weather_bind_groups(
    pass: Option<ResMut<WeatherPass>>,
    extracted: Option<Res<ExtractedWeather>>,
    views: Query<&ViewDepthStencilTexture, With<Camera3d>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(extracted)) = (pass, extracted) else {
        return;
    };
    if let Some(depth) = views.iter().next() {
        let depth_id = depth.texture().id();
        if !pass
            .frame_bind
            .as_ref()
            .is_some_and(|(id, _)| *id == depth_id)
        {
            let depth_view = depth.texture().create_view(&TextureViewDescriptor {
                label: Some("weather depth"),
                aspect: TextureAspect::DepthOnly,
                ..default()
            });
            let bind_group = device.create_bind_group(
                "weather frame",
                &cache.get_bind_group_layout(&pass.frame_layout),
                &WeatherFrameEntries {
                    frame: &pass.frame_buffer,
                    depth: &depth_view,
                    depth_sampler: &pass.depth_sampler,
                }
                .entries(),
            );
            pass.frame_bind = Some((depth_id, bind_group));
        }
    }

    let layout = cache.get_bind_group_layout(&pass.texture_layout);
    let sampler = pass.repeat_sampler.clone();
    refresh_texture_bind(
        "weather rain texture",
        extracted.rain_texture,
        &mut pass.rain_bind,
        &images,
        &layout,
        &sampler,
        &device,
    );
    refresh_texture_bind(
        "weather snow texture",
        extracted.snow_texture,
        &mut pass.snow_bind,
        &images,
        &layout,
        &sampler,
        &device,
    );
    refresh_texture_bind(
        "underwater overlay texture",
        extracted.underwater_texture,
        &mut pass.underwater_bind,
        &images,
        &layout,
        &sampler,
        &device,
    );
}

fn refresh_texture_bind(
    label: &'static str,
    target: Option<AssetId<Image>>,
    slot: &mut Option<(AssetId<Image>, BindGroup)>,
    images: &RenderAssets<GpuImage>,
    layout: &BindGroupLayout,
    sampler: &Sampler,
    device: &RenderDevice,
) {
    let Some(target) = target else {
        *slot = None;
        return;
    };
    if slot.as_ref().is_some_and(|(id, _)| *id == target) {
        return;
    }
    let Some(gpu) = images.get(target) else {
        *slot = None;
        return;
    };
    let bind_group = device.create_bind_group(
        label,
        layout,
        &WeatherTextureEntries {
            texture: &gpu.texture_view,
            sampler,
        }
        .entries(),
    );
    *slot = Some((target, bind_group));
}

pub(crate) fn draw_weather(
    _view: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<WeatherPass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    let Some((_, frame_group)) = pass.frame_bind.as_ref() else {
        return;
    };
    let draw_rain = pass.rain.count > 0 && pass.rain.buffer.is_some() && pass.rain_bind.is_some();
    let draw_snow = pass.snow.count > 0 && pass.snow.buffer.is_some() && pass.snow_bind.is_some();
    let draw_lightning = pass.lightning.count > 0 && pass.lightning.buffer.is_some();
    let draw_flash = pass.flash_intensity > 0.001;
    let draw_underwater = pass.underwater && pass.underwater_bind.is_some();

    if !(draw_rain || draw_snow || draw_lightning || draw_flash || draw_underwater) {
        return;
    }

    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("weather"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });

    if (draw_rain || draw_snow)
        && let Some(pipeline) = cache.get_render_pipeline(pass.precip_pipeline)
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(0, frame_group, &[]);
        if draw_rain
            && let (Some(buffer), Some((_, tex_group))) =
                (pass.rain.buffer.as_ref(), pass.rain_bind.as_ref())
        {
            render.set_bind_group(1, tex_group, &[]);
            render.set_vertex_buffer(0, buffer.slice(..));
            render.draw(0..pass.rain.count, 0..1);
        }
        if draw_snow
            && let (Some(buffer), Some((_, tex_group))) =
                (pass.snow.buffer.as_ref(), pass.snow_bind.as_ref())
        {
            render.set_bind_group(1, tex_group, &[]);
            render.set_vertex_buffer(0, buffer.slice(..));
            render.draw(0..pass.snow.count, 0..1);
        }
    }

    if draw_lightning
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.lightning_pipeline),
            pass.lightning.buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(0, frame_group, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.lightning.count, 0..1);
    }

    if draw_flash && let Some(pipeline) = cache.get_render_pipeline(pass.flash_pipeline) {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(0, frame_group, &[]);
        render.draw(0..3, 0..1);
    }

    if draw_underwater
        && let (Some(pipeline), Some((_, tex_group))) = (
            cache.get_render_pipeline(pass.underwater_pipeline),
            pass.underwater_bind.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(0, frame_group, &[]);
        render.set_bind_group(1, tex_group, &[]);
        render.draw(0..3, 0..1);
    }
}
