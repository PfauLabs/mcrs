use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;

use mcrs_minecraft_mesh_format::DrawKind;
use mcrs_minecraft_mesh_format::pack::MAX_SPRITE_ARRAYS;
use mcrs_minecraft_render_frame::{RenderPath, uniform_buffer};

use crate::arenas::Arenas;
use crate::draws::PARAMS_STRIDE;
use crate::terrain_bindings::{TerrainDrawEntries, TerrainViewEntries};
use mcrs_minecraft_render_deferred::Lightmap;
use mcrs_minecraft_render_layout::CAMERA_SIZE;
use mcrs_minecraft_render_sprites::Sprites;

const _: () = assert!(MAX_SPRITE_ARRAYS == 4);

#[derive(Clone, Copy)]
pub(crate) struct DrawInputs<'a> {
    pub arenas: &'a Arenas,
    pub visible: Option<&'a Buffer>,
    pub sprites: &'a Sprites,
    pub lightmap: &'a Lightmap,
}

pub(crate) struct Bindings {
    pub view_layout: BindGroupLayoutDescriptor,
    pub draw_layout: BindGroupLayoutDescriptor,
    pub view: BindGroup,
    pub draw: BindGroup,
}

impl Bindings {
    pub fn new(
        path: RenderPath,
        frame: &Frame,
        inputs: DrawInputs,
        device: &RenderDevice,
        pipeline_cache: &PipelineCache,
    ) -> Self {
        let view_layout = TerrainViewEntries::layout();
        let draw_layout = TerrainDrawEntries::layout(path);
        let view = device.create_bind_group(
            "terrain view",
            &pipeline_cache.get_bind_group_layout(&view_layout),
            &TerrainViewEntries {
                params: &frame.params,
                camera: &frame.camera,
            }
            .entries(),
        );
        let draw = draw_bind_group(&draw_layout, inputs, device, pipeline_cache);
        Self {
            view_layout,
            draw_layout,
            view,
            draw,
        }
    }

    pub fn rebuild_draw(
        &mut self,
        inputs: DrawInputs,
        device: &RenderDevice,
        pipeline_cache: &PipelineCache,
    ) {
        self.draw = draw_bind_group(&self.draw_layout, inputs, device, pipeline_cache);
    }
}

fn draw_bind_group(
    layout: &BindGroupLayoutDescriptor,
    DrawInputs {
        arenas,
        visible,
        sprites,
        lightmap,
    }: DrawInputs,
    device: &RenderDevice,
    pipeline_cache: &PipelineCache,
) -> BindGroup {
    let [atlas0, atlas1, atlas2, atlas3] = &sprites.atlases;
    let entries = TerrainDrawEntries {
        quads: &arenas.quads,
        vertices: &arenas.vertices,
        visible,
        atlas0: &atlas0.view,
        atlas1: &atlas1.view,
        atlas2: &atlas2.view,
        atlas3: &atlas3.view,
        atlas_sampler: &sprites.atlas_sampler,
        tints: &sprites.tints_view,
        tint_sampler: &sprites.tint_sampler,
        animations: &sprites.frames,
        sprites: &sprites.table,
        faces: &arenas.faces,
        sections: &arenas.sections,
        lightmap_levels: &lightmap.view,
        lightmap_sampler: &lightmap.sampler,
    }
    .entries();
    device.create_bind_group(
        "terrain draw",
        &pipeline_cache.get_bind_group_layout(layout),
        &entries,
    )
}

pub(crate) struct Frame {
    pub params: Buffer,
    pub camera: Buffer,
}

impl Frame {
    pub fn new(device: &RenderDevice) -> Self {
        Self {
            params: uniform_buffer(
                "terrain draw params",
                DrawKind::COUNT as u64 * u64::from(PARAMS_STRIDE),
                device,
            ),
            camera: uniform_buffer("terrain camera", CAMERA_SIZE, device),
        }
    }
}
