use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture};
use bevy::shader::Shader;
use glam::{Mat3, Mat4, Vec3};
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_render_deferred::{DeferredFrame, Lightmap, loaded};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{
    RenderPath, TerrainShade, WorldFrameView, descriptor, uniform_buffer,
};
use mcrs_minecraft_render_sprites::{Sprites, world_shader_defs};
use mcrs_minecraft_render_terrain::WorldFog;

use crate::animation::{
    bare_arm_swing_transform, bare_arm_transform, equip_offset, hand_sway_transform,
    item_swing_transform, map_single_hand_transform, map_two_hand_transform, use_item_transform,
    viewmodel_projection, walk_bob_transform,
};
use crate::arm::{ArmBuildInput, ArmModel, HandSide, build_arm_mesh};
use crate::bindings::{
    FrameEntries, ITEM_FRAME_SIZE, ItemFrameUniform, SkinEntries, SpriteEntries,
};
use crate::mesh::{
    ArmVertex, ItemVertex, SpecialVertex, WorldItemVertex, WorldSpecialVertex,
    append_special_vertices,
};
use crate::special_models::{SpecialQuad, append_held_map_quads};
use crate::state::{HeldItemRender, HeldMapMode, ItemUsePose, ViewmodelState, WorldHeldItems};

const SKIN_SIDE: u32 = 64;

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
        self.count = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        let bytes: &[u8] = bytemuck::cast_slice(vertices);
        if bytes.is_empty() {
            return;
        }
        let needed = bytes.len() as u64;
        if self.buffer.is_none() || self.capacity < needed {
            let capacity = needed.saturating_mul(2).next_power_of_two().max(64);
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundSkin {
    Custom,
    Asset(AssetId<Image>, TextureViewId),
}

#[derive(Resource)]
pub(crate) struct ViewmodelPass {
    frame_layout: BindGroupLayoutDescriptor,
    skin_layout: BindGroupLayoutDescriptor,
    sprite_layout: BindGroupLayoutDescriptor,
    arm_pipeline: CachedRenderPipelineId,
    viewmodel_item_pipeline: CachedRenderPipelineId,
    viewmodel_special_pipeline: CachedRenderPipelineId,
    world_item_pipeline: CachedRenderPipelineId,
    world_special_pipeline: CachedRenderPipelineId,
    viewmodel_frame_buffer: Buffer,
    world_frame_buffer: Buffer,
    skin_texture: Texture,
    skin_view: TextureView,
    skin_sampler: Sampler,
    viewmodel_frame_bind: Option<(TextureViewId, BindGroup)>,
    world_frame_bind: Option<(TextureViewId, BindGroup)>,
    skin_bind: Option<(BoundSkin, BindGroup)>,
    sprite_bind: Option<([TextureId; 4], BindGroup)>,
    depth_target: Option<(UVec2, TextureView)>,
    uploaded_skin_revision: Option<u64>,
    skin_is_srgb_view: bool,
    arm_vertices: VertexArena,
    viewmodel_items: VertexArena,
    viewmodel_specials: VertexArena,
    world_items: VertexArena,
    world_specials: VertexArena,
    arm_scratch: Vec<ArmVertex>,
    item_scratch: Vec<ItemVertex>,
    special_scratch: Vec<SpecialVertex>,
    map_quads_scratch: Vec<SpecialQuad>,
    world_revision: Option<u64>,
}

fn attr(format: VertexFormat, offset: u64, shader_location: u32) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn depth_state() -> Option<DepthStencilState> {
    Some(DepthStencilState {
        format: CORE_3D_DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(DEPTH_COMPARE),
        stencil: default(),
        bias: default(),
    })
}

fn fallback_skin_bytes() -> Vec<u8> {
    let mut rgba = vec![0u8; (SKIN_SIDE * SKIN_SIDE * 4) as usize];
    for y in 0..SKIN_SIDE {
        for x in 0..SKIN_SIDE {
            let at = ((y * SKIN_SIDE + x) * 4) as usize;
            let sleeve = (40..56).contains(&x) && (32..48).contains(&y)
                || (48..64).contains(&x) && (48..64).contains(&y);
            if sleeve {
                continue;
            }
            if let Some(pixel) = rgba.get_mut(at..at + 4) {
                let cuff = (16..24).contains(&y) || (48..56).contains(&y);
                let color = if cuff {
                    [56, 148, 152, 255]
                } else {
                    [198, 150, 120, 255]
                };
                pixel.copy_from_slice(&color);
            }
        }
    }
    rgba
}

fn create_skin_texture(device: &RenderDevice, queue: &RenderQueue) -> (Texture, TextureView) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("viewmodel player skin"),
        size: Extent3d {
            width: SKIN_SIDE,
            height: SKIN_SIDE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let fallback = fallback_skin_bytes();
    queue.write_texture(
        TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        &fallback,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SKIN_SIDE * 4),
            rows_per_image: Some(SKIN_SIDE),
        },
        Extent3d {
            width: SKIN_SIDE,
            height: SKIN_SIDE,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&TextureViewDescriptor::default());
    (texture, view)
}

fn queue_arm_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    skin_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "viewmodel arm".into(),
        vec![frame_layout.clone(), skin_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        None,
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: size_of::<ArmVertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    attr(VertexFormat::Float32x3, 0, 0),
                    attr(VertexFormat::Float32x3, 12, 1),
                    attr(VertexFormat::Float32x2, 24, 2),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: Some(Face::Back),
            ..default()
        },
        depth_stencil: depth_state(),
        ..base
    })
}

fn queue_item_pipeline(
    label: &str,
    entry: &str,
    world: bool,
    frame_layout: &BindGroupLayoutDescriptor,
    sprite_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    path: RenderPath,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let mut base = descriptor(
        label.into(),
        vec![frame_layout.clone(), sprite_layout.clone()],
        shader,
        entry.into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        None,
    );
    base.vertex.shader_defs = world_shader_defs(path);
    if let Some(fragment) = base.fragment.as_mut() {
        fragment.shader_defs = world_shader_defs(path);
    }
    let layout = if world {
        VertexBufferLayout {
            array_stride: size_of::<WorldItemVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: vec![
                attr(VertexFormat::Sint32x3, 0, 0),
                attr(VertexFormat::Float32x3, 12, 1),
                attr(VertexFormat::Float32x3, 24, 2),
                attr(VertexFormat::Float32x2, 36, 3),
                attr(VertexFormat::Float32x4, 44, 4),
                attr(VertexFormat::Uint32, 60, 5),
                attr(VertexFormat::Float32x2, 64, 6),
            ],
        }
    } else {
        VertexBufferLayout {
            array_stride: size_of::<ItemVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: vec![
                attr(VertexFormat::Float32x3, 0, 0),
                attr(VertexFormat::Float32x3, 12, 1),
                attr(VertexFormat::Float32x2, 24, 2),
                attr(VertexFormat::Float32x4, 32, 3),
                attr(VertexFormat::Uint32, 48, 4),
                attr(VertexFormat::Float32x2, 52, 5),
            ],
        }
    };
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![layout],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        depth_stencil: depth_state(),
        ..base
    })
}

fn queue_special_pipeline(
    label: &str,
    entry: &str,
    world: bool,
    frame_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        label.into(),
        vec![frame_layout.clone()],
        shader,
        entry.into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        None,
    );
    let layout = if world {
        VertexBufferLayout {
            array_stride: size_of::<WorldSpecialVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: vec![
                attr(VertexFormat::Sint32x3, 0, 0),
                attr(VertexFormat::Float32x3, 12, 1),
                attr(VertexFormat::Float32x3, 24, 2),
                attr(VertexFormat::Float32x4, 36, 3),
                attr(VertexFormat::Float32x2, 52, 4),
            ],
        }
    } else {
        VertexBufferLayout {
            array_stride: size_of::<SpecialVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: vec![
                attr(VertexFormat::Float32x3, 0, 0),
                attr(VertexFormat::Float32x3, 12, 1),
                attr(VertexFormat::Float32x4, 24, 2),
                attr(VertexFormat::Float32x2, 40, 3),
            ],
        }
    };
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![layout],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: Some(Face::Back),
            ..default()
        },
        depth_stencil: depth_state(),
        ..base
    })
}

pub(crate) fn init_viewmodel_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    path: Res<RenderPath>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
) {
    let frame_layout = FrameEntries::layout();
    let skin_layout = SkinEntries::layout();
    let sprite_layout = SpriteEntries::layout(*path);
    let arm_shader: Handle<Shader> =
        asset_server.load("embedded://mcrs_minecraft_render_viewmodel/shaders/viewmodel_arm.wesl");
    let item_shader: Handle<Shader> =
        asset_server.load("embedded://mcrs_minecraft_render_viewmodel/shaders/viewmodel_item.wesl");
    let special_shader: Handle<Shader> = asset_server
        .load("embedded://mcrs_minecraft_render_viewmodel/shaders/viewmodel_special.wesl");

    let arm_pipeline = queue_arm_pipeline(&frame_layout, &skin_layout, &arm_shader, &cache);
    let viewmodel_item_pipeline = queue_item_pipeline(
        "viewmodel item",
        "vertex_viewmodel",
        false,
        &frame_layout,
        &sprite_layout,
        &item_shader,
        *path,
        &cache,
    );
    let world_item_pipeline = queue_item_pipeline(
        "world held item",
        "vertex_world",
        true,
        &frame_layout,
        &sprite_layout,
        &item_shader,
        *path,
        &cache,
    );
    let viewmodel_special_pipeline = queue_special_pipeline(
        "viewmodel special",
        "vertex_viewmodel",
        false,
        &frame_layout,
        &special_shader,
        &cache,
    );
    let world_special_pipeline = queue_special_pipeline(
        "world held special",
        "vertex_world",
        true,
        &frame_layout,
        &special_shader,
        &cache,
    );
    let (skin_texture, skin_view) = create_skin_texture(&device, &queue);
    let skin_sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("viewmodel skin"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..SamplerDescriptor::default()
    });
    commands.insert_resource(ViewmodelPass {
        frame_layout,
        skin_layout,
        sprite_layout,
        arm_pipeline,
        viewmodel_item_pipeline,
        viewmodel_special_pipeline,
        world_item_pipeline,
        world_special_pipeline,
        viewmodel_frame_buffer: uniform_buffer("viewmodel frame", ITEM_FRAME_SIZE, &device),
        world_frame_buffer: uniform_buffer("world held item frame", ITEM_FRAME_SIZE, &device),
        skin_texture,
        skin_view,
        skin_sampler,
        viewmodel_frame_bind: None,
        world_frame_bind: None,
        skin_bind: None,
        sprite_bind: None,
        depth_target: None,
        uploaded_skin_revision: None,
        skin_is_srgb_view: false,
        arm_vertices: VertexArena::default(),
        viewmodel_items: VertexArena::default(),
        viewmodel_specials: VertexArena::default(),
        world_items: VertexArena::default(),
        world_specials: VertexArena::default(),
        arm_scratch: Vec::new(),
        item_scratch: Vec::new(),
        special_scratch: Vec::new(),
        map_quads_scratch: Vec::new(),
        world_revision: None,
    });
}

fn opposite_side(side: HandSide) -> HandSide {
    match side {
        HandSide::Right => HandSide::Left,
        HandSide::Left => HandSide::Right,
    }
}

fn map_arm_transform(side: HandSide) -> Mat4 {
    let sign = side.sign();
    Mat4::from_translation(Vec3::new(sign * 0.56, -0.68, -0.78))
        * Mat4::from_rotation_y((sign * 14.0_f32).to_radians())
        * Mat4::from_rotation_z((sign * -148.0_f32).to_radians())
        * Mat4::from_rotation_x(18.0_f32.to_radians())
}

fn transform_item_vertices(
    source: &[ItemVertex],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<ItemVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    out.reserve(source.len());
    for vertex in source {
        let pos = transform.transform_point3(Vec3::from_array(vertex.pos));
        let local_normal = Vec3::from_array(vertex.normal);
        let normal = (normals * local_normal).normalize_or(local_normal);
        out.push(ItemVertex {
            pos: pos.to_array(),
            normal: normal.to_array(),
            light,
            ..*vertex
        });
    }
}

fn transform_special_vertices(
    source: &[SpecialVertex],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<SpecialVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    out.reserve(source.len());
    for vertex in source {
        let pos = transform.transform_point3(Vec3::from_array(vertex.pos));
        let local_normal = Vec3::from_array(vertex.normal);
        let normal = (normals * local_normal).normalize_or(local_normal);
        out.push(SpecialVertex {
            pos: pos.to_array(),
            normal: normal.to_array(),
            light,
            ..*vertex
        });
    }
}

struct HandScratch<'a> {
    arm: &'a mut Vec<ArmVertex>,
    item: &'a mut Vec<ItemVertex>,
    special: &'a mut Vec<SpecialVertex>,
    map_quads: &'a mut Vec<SpecialQuad>,
}

fn append_hand_geometry(
    render: &HeldItemRender,
    side: HandSide,
    arm_model: ArmModel,
    bob: Mat4,
    swing: f32,
    equip: f32,
    use_pose: ItemUsePose,
    use_ticks: f32,
    light: [f32; 2],
    out: &mut HandScratch<'_>,
) {
    let equip_shift = Mat4::from_translation(equip_offset(equip));
    match render {
        HeldItemRender::Empty => {}
        HeldItemRender::BareArm => {
            let transform = bob * bare_arm_transform(side, swing, equip);
            let mesh = build_arm_mesh(ArmBuildInput {
                model: arm_model,
                side,
                transform,
                include_sleeve: true,
            });
            out.arm.extend_from_slice(&mesh.inner_vertices);
            out.arm.extend_from_slice(&mesh.sleeve_vertices);
        }
        HeldItemRender::Baked { items, specials } => {
            let base_pos = Vec3::new(side.sign() * 0.56, -0.52, -0.72);
            let hand_xform = bob
                * equip_shift
                * Mat4::from_translation(base_pos)
                * item_swing_transform(swing, side)
                * use_item_transform(use_pose, use_ticks, side);
            transform_item_vertices(items, hand_xform, light, out.item);
            transform_special_vertices(specials, hand_xform, light, out.special);
        }
        HeldItemRender::Map { mode } => match mode {
            HeldMapMode::TwoHanded => {
                let map_xform = bob * equip_shift * map_two_hand_transform();
                out.map_quads.clear();
                append_held_map_quads(HeldMapMode::TwoHanded, out.map_quads);
                append_special_vertices(out.map_quads, map_xform, light, out.special);
                for arm_side in [HandSide::Left, HandSide::Right] {
                    let mesh = build_arm_mesh(ArmBuildInput {
                        model: arm_model,
                        side: arm_side,
                        transform: bob * equip_shift * map_arm_transform(arm_side),
                        include_sleeve: true,
                    });
                    out.arm.extend_from_slice(&mesh.inner_vertices);
                    out.arm.extend_from_slice(&mesh.sleeve_vertices);
                }
            }
            HeldMapMode::SingleHanded(map_side) => {
                let map_xform = bob
                    * equip_shift
                    * item_swing_transform(swing, *map_side)
                    * map_single_hand_transform(*map_side);
                out.map_quads.clear();
                append_held_map_quads(HeldMapMode::SingleHanded(*map_side), out.map_quads);
                append_special_vertices(out.map_quads, map_xform, light, out.special);
                let mesh = build_arm_mesh(ArmBuildInput {
                    model: arm_model,
                    side: *map_side,
                    transform: bob
                        * equip_shift
                        * bare_arm_swing_transform(swing, *map_side)
                        * map_arm_transform(*map_side),
                    include_sleeve: true,
                });
                out.arm.extend_from_slice(&mesh.inner_vertices);
                out.arm.extend_from_slice(&mesh.sleeve_vertices);
            }
        },
    }
}

fn ensure_depth_target(pass: &mut ViewmodelPass, size: UVec2, device: &RenderDevice) {
    if pass
        .depth_target
        .as_ref()
        .is_some_and(|(current, _)| *current == size)
    {
        return;
    }
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("viewmodel depth"),
        size: Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: CORE_3D_DEPTH_FORMAT,
        usage: TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = texture.create_view(&TextureViewDescriptor::default());
    pass.depth_target = Some((size, depth_view));
}

fn upload_custom_skin(pass: &mut ViewmodelPass, state: &ViewmodelState, queue: &RenderQueue) {
    let Some(rgba) = state.skin_rgba.as_deref() else {
        return;
    };
    if rgba.len() != (SKIN_SIDE * SKIN_SIDE * 4) as usize
        || pass.uploaded_skin_revision == Some(state.skin_revision)
    {
        return;
    }
    queue.write_texture(
        TexelCopyTextureInfo {
            texture: &pass.skin_texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        rgba,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SKIN_SIDE * 4),
            rows_per_image: Some(SKIN_SIDE),
        },
        Extent3d {
            width: SKIN_SIDE,
            height: SKIN_SIDE,
            depth_or_array_layers: 1,
        },
    );
    pass.uploaded_skin_revision = Some(state.skin_revision);
}

fn update_viewmodel_buffers(
    pass: &mut ViewmodelPass,
    state: &ViewmodelState,
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    upload_custom_skin(pass, state, queue);
    pass.arm_scratch.clear();
    pass.item_scratch.clear();
    pass.special_scratch.clear();

    if state.visible {
        let anim = state.animation;
        let bob = walk_bob_transform(anim.walk_distance, anim.bob_strength, anim.view_bobbing)
            * hand_sway_transform(anim.sway_pitch, anim.sway_yaw);
        let light = [
            f32::from(state.block_light.min(15)) * 16.0,
            f32::from(state.sky_light.min(15)) * 16.0,
        ];
        let two_handed_map = matches!(
            state.main_hand.render,
            HeldItemRender::Map {
                mode: HeldMapMode::TwoHanded
            }
        );
        let mut scratch = HandScratch {
            arm: &mut pass.arm_scratch,
            item: &mut pass.item_scratch,
            special: &mut pass.special_scratch,
            map_quads: &mut pass.map_quads_scratch,
        };
        append_hand_geometry(
            &state.main_hand.render,
            state.main_side,
            state.arm_model,
            bob,
            anim.main_swing_progress,
            anim.main_equip_progress,
            anim.main_use_pose,
            anim.main_use_ticks,
            light,
            &mut scratch,
        );
        if !two_handed_map {
            append_hand_geometry(
                &state.off_hand.render,
                opposite_side(state.main_side),
                state.arm_model,
                bob,
                anim.off_swing_progress,
                anim.off_equip_progress,
                anim.off_use_pose,
                anim.off_use_ticks,
                light,
                &mut scratch,
            );
        }
    }

    pass.arm_vertices
        .write("viewmodel arm vertices", &pass.arm_scratch, device, queue);
    pass.viewmodel_items
        .write("viewmodel item vertices", &pass.item_scratch, device, queue);
    pass.viewmodel_specials.write(
        "viewmodel special vertices",
        &pass.special_scratch,
        device,
        queue,
    );
}

pub(crate) fn prepare_viewmodel(
    pass: Option<ResMut<ViewmodelPass>>,
    state: Option<Res<ViewmodelState>>,
    world_held: Option<Res<WorldHeldItems>>,
    frame_view: Option<Res<WorldFrameView>>,
    fog: Option<Res<WorldFog>>,
    shade: Option<Res<TerrainShade>>,
    views: Query<&ExtractedView, With<Camera3d>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(mut pass) = pass else {
        return;
    };
    let pass = pass.as_mut();
    let nether = shade.is_some_and(|shade| shade.0 == CardinalLight::Nether);
    let nether_flag = if nether { 1.0 } else { 0.0 };

    if let Some(view) = views.iter().next() {
        let size = view.viewport.zw().max(UVec2::ONE);
        ensure_depth_target(pass, size, &device);

        let aspect = size.x as f32 / size.y as f32;
        let projection = viewmodel_projection(aspect);
        let (block_light, sky_light) = state.as_deref().map_or((0.0, 240.0), |state| {
            (
                f32::from(state.block_light.min(15)) * 16.0,
                f32::from(state.sky_light.min(15)) * 16.0,
            )
        });
        let skin_srgb = if pass.skin_is_srgb_view { 1.0 } else { 0.0 };
        queue.write_buffer(
            &pass.viewmodel_frame_buffer,
            0,
            bytemuck::bytes_of(&ItemFrameUniform {
                clip_from_space: projection.to_cols_array(),
                section_flags: [0; 4],
                light_params: [block_light, sky_light, skin_srgb, nether_flag],
                camera_offset_fog: [0.0; 4],
                fog_color: [0.0; 4],
                fog_ramps: [0.0; 4],
            }),
        );
    }

    if let Some(WorldFrameView(view_data)) = frame_view.as_deref() {
        let fog = fog.as_deref().copied().unwrap_or_default();
        queue.write_buffer(
            &pass.world_frame_buffer,
            0,
            bytemuck::bytes_of(&ItemFrameUniform {
                clip_from_space: view_data.clip_from_relative.to_cols_array(),
                section_flags: [
                    view_data.camera_section.x,
                    view_data.camera_section.y,
                    view_data.camera_section.z,
                    0,
                ],
                light_params: [0.0, 0.0, 0.0, nether_flag],
                camera_offset_fog: [
                    view_data.camera_offset.x,
                    view_data.camera_offset.y,
                    view_data.camera_offset.z,
                    1.0,
                ],
                fog_color: [fog.color[0], fog.color[1], fog.color[2], 0.0],
                fog_ramps: [
                    fog.environmental.start,
                    fog.environmental.end,
                    fog.render_distance.start,
                    fog.render_distance.end,
                ],
            }),
        );
    }

    if let Some(state) = state.as_deref() {
        update_viewmodel_buffers(pass, state, &device, &queue);
    }

    if let Some(world_held) = world_held.as_deref()
        && pass.world_revision != Some(world_held.revision)
    {
        pass.world_revision = Some(world_held.revision);
        pass.world_items.write(
            "world held item vertices",
            &world_held.item_vertices,
            &device,
            &queue,
        );
        pass.world_specials.write(
            "world held special vertices",
            &world_held.special_vertices,
            &device,
            &queue,
        );
    }
}

pub(crate) fn prepare_viewmodel_bind_groups(
    pass: Option<ResMut<ViewmodelPass>>,
    state: Option<Res<ViewmodelState>>,
    lightmap: Option<Res<Lightmap>>,
    sprites: Option<Res<Sprites>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let Some(mut pass) = pass else {
        return;
    };
    let pass = pass.as_mut();

    if let Some(lightmap) = lightmap.as_deref() {
        let lightmap_id = lightmap.view.id();
        let frame_layout = cache.get_bind_group_layout(&pass.frame_layout);
        if !pass
            .viewmodel_frame_bind
            .as_ref()
            .is_some_and(|(id, _)| *id == lightmap_id)
        {
            let bind_group = device.create_bind_group(
                "viewmodel frame",
                &frame_layout,
                &FrameEntries {
                    frame: &pass.viewmodel_frame_buffer,
                    lightmap_levels: &lightmap.view,
                    lightmap_sampler: &lightmap.sampler,
                }
                .entries(),
            );
            pass.viewmodel_frame_bind = Some((lightmap_id, bind_group));
        }
        if !pass
            .world_frame_bind
            .as_ref()
            .is_some_and(|(id, _)| *id == lightmap_id)
        {
            let bind_group = device.create_bind_group(
                "world held item frame",
                &frame_layout,
                &FrameEntries {
                    frame: &pass.world_frame_buffer,
                    lightmap_levels: &lightmap.view,
                    lightmap_sampler: &lightmap.sampler,
                }
                .entries(),
            );
            pass.world_frame_bind = Some((lightmap_id, bind_group));
        }
    }

    let custom_skin = state
        .as_deref()
        .is_some_and(|state| state.skin_rgba.is_some());
    let default_handle = state.as_deref().and_then(|state| match state.arm_model {
        ArmModel::Wide => state.default_wide_skin.as_ref(),
        ArmModel::Slim => state.default_slim_skin.as_ref(),
    });
    let default_gpu = if custom_skin {
        None
    } else {
        default_handle.and_then(|handle| images.get(handle.id()).map(|gpu| (handle.id(), gpu)))
    };

    let (target_skin, skin_view, is_srgb) = match default_gpu {
        Some((id, gpu)) => (
            BoundSkin::Asset(id, gpu.texture_view.id()),
            &gpu.texture_view,
            gpu.texture_descriptor.format.is_srgb(),
        ),
        None => (BoundSkin::Custom, &pass.skin_view, false),
    };
    pass.skin_is_srgb_view = is_srgb;
    if !pass
        .skin_bind
        .as_ref()
        .is_some_and(|(bound, _)| *bound == target_skin)
    {
        let bind_group = device.create_bind_group(
            "viewmodel skin",
            &cache.get_bind_group_layout(&pass.skin_layout),
            &SkinEntries {
                skin_texture: skin_view,
                skin_sampler: &pass.skin_sampler,
            }
            .entries(),
        );
        pass.skin_bind = Some((target_skin, bind_group));
    }

    if let Some(sprites) = sprites.as_deref() {
        let key = sprites.atlases.each_ref().map(|slot| slot.texture.id());
        if !pass
            .sprite_bind
            .as_ref()
            .is_some_and(|(bound, _)| *bound == key)
        {
            let bind_group = device.create_bind_group(
                "viewmodel sprites",
                &cache.get_bind_group_layout(&pass.sprite_layout),
                &SpriteEntries::entries(sprites),
            );
            pass.sprite_bind = Some((key, bind_group));
        }
    }
}

pub(crate) fn draw_viewmodel(
    _view: ViewQuery<&ExtractedView>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<ViewmodelPass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    let (Some((_, frame_bind)), Some((_, depth_view))) = (
        pass.viewmodel_frame_bind.as_ref(),
        pass.depth_target.as_ref(),
    ) else {
        return;
    };
    let has_arm = pass.arm_vertices.count > 0
        && pass.arm_vertices.buffer.is_some()
        && pass.skin_bind.is_some()
        && cache.get_render_pipeline(pass.arm_pipeline).is_some();
    let has_items = pass.viewmodel_items.count > 0
        && pass.viewmodel_items.buffer.is_some()
        && pass.sprite_bind.is_some()
        && cache
            .get_render_pipeline(pass.viewmodel_item_pipeline)
            .is_some();
    let has_specials = pass.viewmodel_specials.count > 0
        && pass.viewmodel_specials.buffer.is_some()
        && cache
            .get_render_pipeline(pass.viewmodel_special_pipeline)
            .is_some();
    if !(has_arm || has_items || has_specials) {
        return;
    }

    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("first person viewmodel"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: depth_view,
            depth_ops: Some(Operations {
                load: LoadOp::Clear(0.0),
                store: StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    render.set_bind_group(0, frame_bind, &[]);

    if has_arm
        && let (Some(pipeline), Some(buffer), Some((_, skin_bind))) = (
            cache.get_render_pipeline(pass.arm_pipeline),
            pass.arm_vertices.buffer.as_ref(),
            pass.skin_bind.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(1, skin_bind, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.arm_vertices.count, 0..1);
    }

    if has_items
        && let (Some(pipeline), Some(buffer), Some((_, sprite_bind))) = (
            cache.get_render_pipeline(pass.viewmodel_item_pipeline),
            pass.viewmodel_items.buffer.as_ref(),
            pass.sprite_bind.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(1, sprite_bind, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.viewmodel_items.count, 0..1);
    }

    if has_specials
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.viewmodel_special_pipeline),
            pass.viewmodel_specials.buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.viewmodel_specials.count, 0..1);
    }
}

pub(crate) fn draw_world_held_items(
    view: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<ViewmodelPass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    let Some((_, frame_bind)) = pass.world_frame_bind.as_ref() else {
        return;
    };
    let has_items = pass.world_items.count > 0
        && pass.world_items.buffer.is_some()
        && pass.sprite_bind.is_some()
        && cache
            .get_render_pipeline(pass.world_item_pipeline)
            .is_some();
    let has_specials = pass.world_specials.count > 0
        && pass.world_specials.buffer.is_some()
        && cache
            .get_render_pipeline(pass.world_special_pipeline)
            .is_some();
    if !(has_items || has_specials) {
        return;
    }

    let depth = view.into_inner();
    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("third person held items"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    render.set_bind_group(0, frame_bind, &[]);

    if has_items
        && let (Some(pipeline), Some(buffer), Some((_, sprite_bind))) = (
            cache.get_render_pipeline(pass.world_item_pipeline),
            pass.world_items.buffer.as_ref(),
            pass.sprite_bind.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(1, sprite_bind, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.world_items.count, 0..1);
    }

    if has_specials
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.world_special_pipeline),
            pass.world_specials.buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.world_specials.count, 0..1);
    }
}
