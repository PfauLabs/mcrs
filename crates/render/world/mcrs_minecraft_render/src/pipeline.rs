use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::platform::collections::HashSet;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::view::ExtractedView;
use bevy::shader::ShaderCacheError;

use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_mesh_format::{DrawKind, Group, QuadFormat};

use super::views::Variant;
use mcrs_minecraft_render_deferred::{DeferredFrame, TransparencyTargets};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, GBUFFER_FORMATS, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{
    ImprovedFog, ImprovedTransparency, LightTint, RenderPath, descriptor, pipeline_descriptor,
};
use mcrs_minecraft_render_sprites::world_shader_defs;
use mcrs_minecraft_render_terrain::{MODEL_DEPTH_BIAS, Terrain};

pub const TERRAIN_PIPELINES: usize = DrawKind::COUNT * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wireframe {
    Off,
    On,
}

pub const fn terrain_slot(kind: DrawKind, wireframe: Wireframe) -> usize {
    kind.index() * 2 + wireframe as usize
}

#[derive(Resource)]
pub(crate) struct Shaders {
    greedy: Handle<Shader>,
    model: Handle<Shader>,
}

impl Shaders {
    fn format(&self, format: QuadFormat) -> &Handle<Shader> {
        match format {
            QuadFormat::Greedy => &self.greedy,
            QuadFormat::Model => &self.model,
        }
    }
}

pub(crate) fn init_shaders(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(Shaders {
        greedy: asset_server.load("embedded://mcrs_minecraft_render/shaders/core/greedy.wesl"),
        model: asset_server.load("embedded://mcrs_minecraft_render/shaders/core/model.wesl"),
    });
}

#[derive(Clone, Copy)]
struct TerrainInputs<'a> {
    terrain: &'a Terrain,
    shaders: &'a Shaders,
    path: RenderPath,
}

const GROUP_INSTANCE: [VertexAttribute; 1] = [VertexAttribute {
    format: VertexFormat::Uint32x3,
    offset: 0,
    shader_location: 0,
}];

const fn blend(pass: Pass) -> Option<BlendState> {
    match pass {
        Pass::Translucent => Some(BlendState::ALPHA_BLENDING),
        _ => None,
    }
}

fn model_depth_bias(kind: DrawKind) -> DepthBiasState {
    if kind.format == QuadFormat::Model && kind.writes_depth() {
        MODEL_DEPTH_BIAS
    } else {
        default()
    }
}

pub(crate) fn terrain_descriptor(
    terrain: &Terrain,
    shaders: &Shaders,
    path: RenderPath,
    kind: DrawKind,
    wireframe: Wireframe,
) -> RenderPipelineDescriptor {
    let mut descriptor = RenderPipelineDescriptor {
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            front_face: FrontFace::Ccw,
            cull_mode: kind.writes_depth().then_some(Face::Back),
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(kind.writes_depth()),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: default(),
            bias: model_depth_bias(kind),
        }),
        ..descriptor(
            format!(
                "terrain {}{}",
                kind.label(),
                if wireframe == Wireframe::On {
                    " wireframe"
                } else {
                    ""
                }
            ),
            vec![
                terrain.view_bind_group_layout().clone(),
                terrain.draw_bind_group_layout().clone(),
            ],
            shaders.format(kind.format),
            format!("vertex_{}", kind.format.label()),
            format!("fragment_{}_{}", kind.format.label(), kind.layer.label()),
            WORLD_IMAGE_FORMAT,
            blend(kind.layer),
        )
    };
    descriptor.vertex.shader_defs = world_shader_defs(path);
    if kind.writes_depth() {
        descriptor.vertex.shader_defs.push("SOLID".into());
    }
    if !path.is_full() {
        descriptor.vertex.buffers = vec![VertexBufferLayout {
            array_stride: size_of::<Group>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: GROUP_INSTANCE.to_vec(),
        }];
    }
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs = world_shader_defs(path);
        if kind.writes_depth() {
            fragment.shader_defs.push("SOLID".into());
        }
        if wireframe == Wireframe::On {
            fragment.shader_defs.push("WIREFRAME".into());
        }
        if kind.layer != Pass::Translucent {
            fragment.targets = GBUFFER_FORMATS
                .map(|format| {
                    Some(ColorTargetState {
                        format,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })
                })
                .into();
        }
    }
    descriptor
}

#[derive(Resource, Default)]
pub(crate) struct DeferredPipelines {
    pub lighting: Option<CachedRenderPipelineId>,
    pub present: Option<CachedRenderPipelineId>,
    pub terrain: [Option<CachedRenderPipelineId>; TERRAIN_PIPELINES],
    variants: [Option<CachedRenderPipelineId>; Variant::ALL.len()],
    pub tinted: bool,
    pub transparency: Option<TransparencyPipelines>,
}

pub(crate) struct TransparencyPipelines {
    fog: bool,
    pub lighting: CachedRenderPipelineId,
    translucent: [CachedRenderPipelineId; QuadFormat::COUNT],
}

impl TransparencyPipelines {
    fn ids(&self) -> impl Iterator<Item = CachedRenderPipelineId> + '_ {
        std::iter::once(self.lighting).chain(self.translucent.iter().copied())
    }

    pub fn ready(&self, cache: &PipelineCache) -> bool {
        self.ids().all(|id| cache.get_render_pipeline(id).is_some())
    }

    pub fn translucent<'cache>(
        &self,
        format: QuadFormat,
        cache: &'cache PipelineCache,
    ) -> Option<&'cache RenderPipeline> {
        cache.get_render_pipeline(*self.translucent.get(format as usize)?)
    }
}

impl DeferredPipelines {
    pub fn transparency_supported(&self, path: RenderPath, tint: Option<&LightTint>) -> bool {
        path != RenderPath::Minimal || !self.tinted || tint.is_none()
    }

    fn tint_ready(&self, tint: Option<&LightTint>) -> bool {
        !self.tinted || tint.is_some_and(|tint| tint.bind_group.is_some())
    }

    fn gated(&self) -> impl Iterator<Item = CachedRenderPipelineId> + '_ {
        self.lighting
            .into_iter()
            .chain(self.present)
            .chain(self.terrain.iter().copied().flatten())
    }

    pub fn ids(&self) -> impl Iterator<Item = CachedRenderPipelineId> + '_ {
        self.gated()
            .chain(self.variants.iter().copied().flatten())
            .chain(
                self.transparency
                    .iter()
                    .flat_map(TransparencyPipelines::ids),
            )
    }

    pub fn variant<'cache>(
        &self,
        variant: Variant,
        cache: &'cache PipelineCache,
    ) -> Option<&'cache RenderPipeline> {
        cache.get_render_pipeline((*self.variants.get(variant as usize)?)?)
    }

    pub fn terrain<'cache>(
        &self,
        slot: usize,
        cache: &'cache PipelineCache,
    ) -> Option<&'cache RenderPipeline> {
        cache.get_render_pipeline((*self.terrain.get(slot)?)?)
    }

    pub fn ready(&self, cache: &PipelineCache) -> bool {
        self.lighting.is_some()
            && self
                .gated()
                .all(|id| cache.get_render_pipeline(id).is_some())
    }
}

pub(crate) fn frame_ready(
    frame: Option<Res<DeferredFrame>>,
    tint: Option<Res<LightTint>>,
    pipelines: Res<DeferredPipelines>,
    cache: Res<PipelineCache>,
) -> bool {
    frame.is_some() && pipelines.tint_ready(tint.as_deref()) && pipelines.ready(&cache)
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "the system checks the pipeline cache every frame for failed deferred pipelines"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the pipelines are queued only when the terrain first appears or when improved transparency switches on"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(28))]
#[cfg_attr(
    all(mcrs_lint, not(target_family = "wasm")),
    expect(
        mcrs::blocking_in_system,
        reason = "the wall clock measures once how long the deferred path takes to become ready, for one log line"
    )
)]
pub(crate) fn prepare_deferred_pipelines(
    mut pipelines: ResMut<DeferredPipelines>,
    terrain: Option<Res<Terrain>>,
    shaders: Option<Res<Shaders>>,
    path: Res<RenderPath>,
    views: Query<&ExtractedView, With<Camera3d>>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
    cache: Res<PipelineCache>,
    frame: Option<Res<DeferredFrame>>,
    tint: Option<Res<LightTint>>,
    improved: Option<Res<ImprovedTransparency>>,
    improved_fog: Option<Res<ImprovedFog>>,
    mut failed: Local<HashSet<CachedRenderPipelineId>>,
    mut waited: Local<Option<(Instant, u32)>>,
    mut announced: Local<bool>,
) {
    if let (Some(terrain), Some(shaders), Some(view)) =
        (terrain.as_deref(), shaders.as_deref(), views.iter().next())
    {
        let inputs = TerrainInputs {
            terrain,
            shaders,
            path: *path,
        };
        if pipelines.lighting.is_none() {
            queue_pipelines(
                &mut pipelines,
                tint.as_deref().map(|tint| &tint.layout),
                inputs,
                view,
                &fullscreen,
                &asset_server,
                &cache,
            );
        }
        let tint_layout = tint
            .as_deref()
            .map(|tint| &tint.layout)
            .filter(|_| pipelines.tinted);
        let fog = improved_fog.is_some_and(|improved| improved.0);
        let images = fog || improved.is_some_and(|improved| improved.0);
        if images
            && pipelines.transparency_supported(*path, tint.as_deref())
            && pipelines
                .transparency
                .as_ref()
                .is_none_or(|queued| queued.fog != fog)
        {
            pipelines.transparency = Some(queue_transparency(
                fog,
                tint_layout,
                inputs,
                &fullscreen,
                &asset_server,
                &cache,
            ));
        }
    }
    for id in pipelines.ids() {
        if let CachedPipelineState::Err(error) = cache.get_render_pipeline_state(id)
            && !matches!(
                error,
                ShaderCacheError::ShaderNotLoaded(_)
                    | ShaderCacheError::ShaderImportNotYetAvailable
            )
            && failed.insert(id)
        {
            let label = cache.get_render_pipeline_descriptor(id).label.as_deref();
            error!(?label, "a deferred pipeline cannot be built: {error}");
        }
    }
    if *announced {
        return;
    }
    let (since, frames) = waited.get_or_insert((Instant::now(), 0));
    if frame.is_some() && pipelines.tint_ready(tint.as_deref()) && pipelines.ready(&cache) {
        let ms = since.elapsed().as_millis();
        info!(frames = *frames, ms, "the deferred path is ready");
        *announced = true;
    } else {
        *frames += 1;
    }
}

fn queue_lighting_and_views(
    pipelines: &mut DeferredPipelines,
    tint_layout: Option<&BindGroupLayoutDescriptor>,
    TerrainInputs { terrain, path, .. }: TerrainInputs,
    fullscreen: &FullscreenShader,
    asset_server: &AssetServer,
    cache: &PipelineCache,
) {
    pipelines.tinted = tint_layout.is_some();
    let lighting =
        asset_server.load("embedded://mcrs_minecraft_render/shaders/core/lighting_pass.wesl");
    let show =
        asset_server.load("embedded://mcrs_minecraft_render/shaders/core/gbuffer_views.wesl");
    let lighting_layout: Vec<_> = [
        terrain.view_bind_group_layout().clone(),
        terrain.draw_bind_group_layout().clone(),
        DeferredFrame::gbuffer_layout(),
    ]
    .into_iter()
    .chain(tint_layout.cloned())
    .collect();
    let views_layout = vec![
        terrain.view_bind_group_layout().clone(),
        DeferredFrame::gbuffer_layout(),
    ];
    let fullscreen_pipeline = |label: &str,
                               layout: Vec<BindGroupLayoutDescriptor>,
                               shader: &Handle<Shader>,
                               entry: &str,
                               def: &'static str,
                               tinted: bool| {
        let mut descriptor = RenderPipelineDescriptor {
            vertex: fullscreen.to_vertex_state(),
            ..descriptor(
                label.into(),
                layout,
                shader,
                String::new(),
                entry.into(),
                WORLD_IMAGE_FORMAT,
                None,
            )
        };
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs = world_shader_defs(path);
            if !def.is_empty() {
                fragment.shader_defs.push(def.into());
            }
            if tinted {
                fragment.shader_defs.push("LIGHT_TINT".into());
            }
        }
        cache.queue_render_pipeline(descriptor)
    };
    pipelines.lighting = Some(fullscreen_pipeline(
        "deferred lighting",
        lighting_layout.clone(),
        &lighting,
        "lighting",
        "",
        tint_layout.is_some(),
    ));
    for variant in Variant::ALL {
        let (shader, entry, def, label) = match variant {
            Variant::LightingTerm => (&lighting, "lighting", "LIGHTING_TERM", "lighting term"),
            Variant::Unlit => (&show, "show", "SHOW_UNLIT", "unlit"),
            Variant::Albedo => (&show, "show", "SHOW_ALBEDO", "albedo"),
            Variant::Ao => (&show, "show", "SHOW_AO", "AO"),
            Variant::Normals => (&show, "show", "SHOW_NORMAL", "normals"),
            Variant::BlockLight => (&show, "show", "SHOW_BLOCK_LIGHT", "block light"),
            Variant::SkyLight => (&show, "show", "SHOW_SKY_LIGHT", "sky light"),
            Variant::Grid => (&show, "show", "SHOW_GRID", "block grid"),
        };
        let (layout, tinted) = if variant.is_gbuffer_view() {
            (views_layout.clone(), false)
        } else {
            (lighting_layout.clone(), tint_layout.is_some())
        };
        if let Some(slot) = pipelines.variants.get_mut(variant as usize) {
            *slot = Some(fullscreen_pipeline(
                &format!("deferred {label}"),
                layout,
                shader,
                entry,
                def,
                tinted,
            ));
        }
    }
}

fn queue_pipelines(
    pipelines: &mut DeferredPipelines,
    tint_layout: Option<&BindGroupLayoutDescriptor>,
    inputs: TerrainInputs,
    view: &ExtractedView,
    fullscreen: &FullscreenShader,
    asset_server: &AssetServer,
    cache: &PipelineCache,
) {
    let present = asset_server.load("embedded://mcrs_minecraft_render/shaders/core/present.wesl");
    pipelines.present = Some(cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: fullscreen.to_vertex_state(),
        ..pipeline_descriptor(
            "present".into(),
            vec![DeferredFrame::present_layout()],
            &present,
            String::new(),
            "present".into(),
            view,
            None,
        )
    }));
    queue_lighting_and_views(
        pipelines,
        tint_layout,
        inputs,
        fullscreen,
        asset_server,
        cache,
    );
    for (kind, wireframe) in gbuffer_slots().chain(forward_slots()) {
        let descriptor =
            terrain_descriptor(inputs.terrain, inputs.shaders, inputs.path, kind, wireframe);
        if let Some(slot) = pipelines.terrain.get_mut(terrain_slot(kind, wireframe)) {
            *slot = Some(cache.queue_render_pipeline(descriptor));
        }
    }
    info!("queued the deferred pipelines");
}

fn queue_transparency(
    fog: bool,
    tint_layout: Option<&BindGroupLayoutDescriptor>,
    TerrainInputs {
        terrain,
        shaders,
        path,
    }: TerrainInputs,
    fullscreen: &FullscreenShader,
    asset_server: &AssetServer,
    cache: &PipelineCache,
) -> TransparencyPipelines {
    let lighting_shader =
        asset_server.load("embedded://mcrs_minecraft_render/shaders/core/lighting_pass.wesl");
    let groups = [
        terrain.view_bind_group_layout().clone(),
        terrain.draw_bind_group_layout().clone(),
    ];
    let mut lighting = RenderPipelineDescriptor {
        vertex: fullscreen.to_vertex_state(),
        ..descriptor(
            "deferred lighting with improved transparency".into(),
            groups
                .iter()
                .cloned()
                .chain([TransparencyTargets::gbuffer_layout()])
                .chain(tint_layout.cloned())
                .collect(),
            &lighting_shader,
            String::new(),
            "lighting".into(),
            WORLD_IMAGE_FORMAT,
            None,
        )
    };
    if let Some(fragment) = lighting.fragment.as_mut() {
        fragment.shader_defs = world_shader_defs(path);
        fragment.shader_defs.push("IMPROVED".into());
        if fog {
            fragment.shader_defs.push("IMPROVED_FOG".into());
        }
        if tint_layout.is_some() {
            fragment.shader_defs.push("LIGHT_TINT".into());
        }
    }
    let translucent = QuadFormat::ALL.map(|format| {
        let kind = DrawKind::new(Pass::Translucent, format);
        let mut descriptor = terrain_descriptor(terrain, shaders, path, kind, Wireframe::Off);
        descriptor.label = Some(format!("terrain translucent {} improved", format.label()).into());
        descriptor.layout.push(TransparencyTargets::layout());
        if fog && let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("IMPROVED_FOG".into());
        }
        cache.queue_render_pipeline(descriptor)
    });
    info!("queued the improved transparency pipelines");
    TransparencyPipelines {
        fog,
        lighting: cache.queue_render_pipeline(lighting),
        translucent,
    }
}

fn gbuffer_slots() -> impl Iterator<Item = (DrawKind, Wireframe)> {
    [Pass::Solid, Pass::Cutout].into_iter().flat_map(|layer| {
        QuadFormat::ALL.into_iter().flat_map(move |format| {
            let kind = DrawKind::new(layer, format);
            [Wireframe::Off, Wireframe::On].map(move |wireframe| (kind, wireframe))
        })
    })
}

fn forward_slots() -> impl Iterator<Item = (DrawKind, Wireframe)> {
    QuadFormat::ALL.into_iter().flat_map(|format| {
        let kind = DrawKind::new(Pass::Translucent, format);
        [Wireframe::Off, Wireframe::On].map(move |wireframe| (kind, wireframe))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deferred_table_fills_every_terrain_slot_exactly_once() {
        let mut slots: Vec<usize> = gbuffer_slots()
            .chain(forward_slots())
            .map(|(kind, wireframe)| terrain_slot(kind, wireframe))
            .collect();
        slots.sort_unstable();
        assert_eq!(slots, (0..TERRAIN_PIPELINES).collect::<Vec<_>>());
        assert!(gbuffer_slots().all(|(kind, _)| kind.layer != Pass::Translucent));
        assert!(forward_slots().all(|(kind, _)| kind.layer == Pass::Translucent));
    }

    #[test]
    fn the_table_holds_one_pipeline_per_draw_kind_and_wireframe() {
        let mut slots: Vec<usize> = DrawKind::ALL
            .iter()
            .flat_map(|&kind| {
                [Wireframe::Off, Wireframe::On].map(|wireframe| terrain_slot(kind, wireframe))
            })
            .collect();
        slots.sort_unstable();
        assert_eq!(slots, (0..TERRAIN_PIPELINES).collect::<Vec<_>>());
    }
}
