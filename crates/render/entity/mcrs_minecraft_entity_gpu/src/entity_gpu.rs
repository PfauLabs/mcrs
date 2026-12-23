use std::ops::Range;

use wgpu::{
    BindGroup, Buffer, CommandEncoder, ComputePassTimestampWrites, Device, Queue, RenderPass,
};

use crate::counts_readback::{CountsReadback, CountsTaken};
use crate::draw_tables::DrawTables;
use crate::draw_targets::DrawTargets;
use crate::figure_gpu::{FIGURE_RIGS, FigureGpu, figure_uniform};
use crate::figure_targets::FigureTargets;
use crate::frame_uniform::FrameUniform;
use crate::gpu_buffers::{FrameBuffers, SlotBuffers, StaticBuffers};
use crate::gpu_layouts::Layouts;
use crate::gpu_pipelines::{Pipelines, texture_arrays};
use crate::impostor_atlas::{ImpostorAtlas, SharedBakeResources};
use crate::rig_view::{ComputePass, RigBuffer, RigView};
use glam::{Mat4, Vec3};
use mcrs_minecraft_entity_library::{
    Capacities, CullRecord, EntityLibrary, SlotRecords, StateRecord, VariantRecord,
};

#[derive(Clone, Copy, Debug)]
pub struct PassQueries<'a> {
    pub set: &'a wgpu::QuerySet,
    pub first: u32,
}

pub struct EntityGpu {
    capacities: Capacities,
    layouts: Layouts,
    pipelines: Pipelines,
    arrays: Vec<BindGroup>,
    array_textures: Vec<wgpu::Texture>,
    skin_variants: Range<u16>,
    variants: Vec<VariantRecord>,
    statics: StaticBuffers,
    slots: SlotBuffers,
    world: RigView,
    pyramid_stand_in: BindGroup,
    atlas: ImpostorAtlas,
    readback: CountsReadback,
    scatter_count: u32,
    slot_count: u32,
    models: usize,
    figure_capacities: Capacities,
    figure: Option<FigureGpu>,
}

impl EntityGpu {
    #[must_use]
    pub fn new(
        device: &Device,
        library: &EntityLibrary,
        capacities: Capacities,
        slot_capacity: u32,
        targets: DrawTargets,
        queue: &Queue,
    ) -> Self {
        let layouts = Layouts::new(device);
        let pipelines = Pipelines::new(device, library, &layouts, targets);
        let (array_textures, arrays) = texture_arrays(device, queue, library, &layouts.texture)
            .into_iter()
            .unzip();
        let statics = StaticBuffers::new(device, library);
        let slots = SlotBuffers::new(device, slot_capacity, library.input_values());
        let frame = FrameBuffers::new(
            device,
            capacities,
            slot_capacity.max(1024),
            library.definitions.len(),
            library.arrays.len(),
        );
        let atlas = ImpostorAtlas::new(device, library, &layouts.impostor_textures);
        let world = RigView::new(device, &layouts, &slots, &statics, &atlas, frame);
        let pyramid_stand_in = layouts.pyramid_stand_in(device);
        Self {
            capacities,
            world,
            atlas,
            readback: CountsReadback::new(device),
            layouts,
            pipelines,
            arrays,
            array_textures,
            skin_variants: library.skin_variants.clone(),
            variants: library.variants.clone(),
            statics,
            slots,
            pyramid_stand_in,
            scatter_count: 0,
            slot_count: 0,
            models: library.models.len(),
            figure_capacities: Capacities::for_cap(
                library.largest_rig(),
                FIGURE_RIGS.min(capacities.full_rigs),
            ),
            figure: None,
        }
    }

    fn rebind(&mut self, device: &Device) {
        self.world.rebind(
            device,
            &self.layouts,
            &self.slots,
            &self.statics,
            &self.atlas,
        );
        if let Some(figure) = &mut self.figure {
            figure.rebind(
                device,
                &self.layouts,
                &self.slots,
                &self.statics,
                &self.atlas,
            );
        }
    }

    fn draw_tables(&self) -> DrawTables {
        DrawTables {
            models: self.models,
            variants: self.variants.len(),
        }
    }

    #[must_use]
    pub fn capacities(&self) -> Capacities {
        self.capacities
    }

    #[must_use]
    pub fn slot_capacity(&self) -> u32 {
        self.slots.capacity
    }

    #[must_use]
    pub fn can_hold_slots(&self, device: &Device, slot_capacity: u32) -> bool {
        slot_capacity <= self.slots.capacity
            || SlotBuffers::fit(slot_capacity, self.slots.input_values, &device.limits())
    }

    #[must_use]
    pub fn slot_states(&self) -> &Buffer {
        &self.slots.states
    }

    pub fn encode_copy_for_reading(
        &self,
        buffer: RigBuffer,
        device: &Device,
        encoder: &mut CommandEncoder,
    ) -> Buffer {
        self.world.encode_copy_for_reading(buffer, device, encoder)
    }

    pub fn upload(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        upload: SlotRecords<'_>,
    ) {
        if upload.slot_capacity > self.slots.capacity {
            let grown = SlotBuffers::new(
                device,
                upload.slot_capacity.next_power_of_two(),
                self.slots.input_values,
            );
            let mut grow = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("entity slot grow"),
            });
            self.slots.copy_into(&grown, &mut grow);
            queue.submit([grow.finish()]);
            self.world.grow_impostors(device, grown.capacity);
            self.slots = grown;
            self.rebind(device);
        }
        let ticks = upload.ticks.len() as u32;
        if self.world.fit_scatter(device, ticks) {
            self.rebind(device);
        }
        self.world.write_scatter(queue, upload.ticks);
        self.scatter_count = ticks;
        self.slot_count = upload.slot_count;
        for range in upload.culls {
            queue.write_buffer(
                &self.slots.culls,
                u64::from(range.first) * size_of::<CullRecord>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        for range in upload.states {
            queue.write_buffer(
                &self.slots.states,
                u64::from(range.first) * size_of::<StateRecord>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        let inputs = if upload.input_values == self.slots.input_values {
            upload.inputs
        } else {
            &[]
        };
        for range in inputs {
            queue.write_buffer(
                &self.slots.inputs,
                u64::from(range.first) * size_of::<f32>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        for record in upload.states.iter().flat_map(|range| &range.records) {
            self.atlas.note(record);
        }
        let shared = SharedBakeResources {
            pipeline: &self.pipelines.bake,
            draw_layout: &self.layouts.draw,
            images_layout: &self.layouts.impostor_textures,
            models: &self.statics.models,
            cuboids: &self.statics.cuboids,
            variants: &self.statics.variants,
            arrays: &self.arrays,
        };
        self.world
            .bake_impostors(&mut self.atlas, device, queue, encoder, shared);
    }

    pub fn write_skin(&self, queue: &Queue, variant: u16, rgba: &[u8]) {
        if !self.skin_variants.contains(&variant) {
            return;
        }
        let Some(record) = self.variants.get(usize::from(variant)) else {
            return;
        };
        let Some(texture) = self.array_textures.get((record.array_layer >> 16) as usize) else {
            return;
        };
        let side = texture.width();
        let width = (record.uv_scale[0] * side as f32).round() as u32;
        let height = (record.uv_scale[1] * side as f32).round() as u32;
        if rgba.len() != (width * height * 4) as usize {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: record.array_layer & 0xffff,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    #[must_use]
    pub fn impostor_sets(&self) -> u32 {
        self.atlas.image_sets()
    }

    pub fn take_counts(&mut self) -> CountsTaken {
        self.readback.take()
    }

    pub fn write_frame(&self, queue: &Queue, frame: &FrameUniform, slot_count: u32) {
        let frame = FrameUniform {
            slot_count: slot_count.min(self.slots.capacity),
            scatter_count: self.scatter_count,
            bone_capacity: self.capacities.bones,
            visible_capacity: self.capacities.full_rigs,
            face_capacity: self.capacities.faces,
            ..*frame
        };
        self.world.write_frame(queue, &frame);
    }

    pub fn encode_compute(
        &mut self,
        encoder: &mut CommandEncoder,
        queries: Option<PassQueries<'_>>,
        pyramid: Option<&BindGroup>,
    ) {
        let writes = |pass: ComputePass| {
            queries.map(|queries| {
                let begin = queries.first + 2 * pass as u32;
                ComputePassTimestampWrites {
                    query_set: queries.set,
                    beginning_of_pass_write_index: Some(begin),
                    end_of_pass_write_index: Some(begin + 1),
                }
            })
        };
        self.world.encode_scatter(
            encoder,
            &self.pipelines,
            self.scatter_count,
            writes(ComputePass::Scatter),
        );
        self.world.encode_rigs(
            encoder,
            &self.pipelines,
            &self.pyramid_stand_in,
            pyramid,
            writes,
        );
        self.world.encode_impostor_prepare(encoder, &self.pipelines);
        self.world.encode_readback(&mut self.readback, encoder);
    }

    pub fn encode_draw(&self, pass: &mut RenderPass<'_>) {
        self.encode_draw_full_rigs(pass);
        self.encode_draw_impostors(pass);
    }

    pub fn encode_draw_full_rigs(&self, pass: &mut RenderPass<'_>) {
        self.world.draw_rigs(
            pass,
            [&self.pipelines.draw_opaque, &self.pipelines.draw],
            &self.arrays,
        );
    }

    pub fn prepare_figure(
        &mut self,
        device: &Device,
        targets: FigureTargets,
        lightmap: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) {
        let tables = self.draw_tables();
        if let Some(figure) = &mut self.figure {
            if figure.targets != targets {
                figure.retarget(device, &self.layouts, tables, targets);
            }
            figure.bind_lightmap(device, lightmap, sampler);
        } else {
            let frame = FrameBuffers::new(
                device,
                self.figure_capacities,
                1,
                self.pipelines.definitions.len(),
                self.arrays.len(),
            );
            let rigs = RigView::new(
                device,
                &self.layouts,
                &self.slots,
                &self.statics,
                &self.atlas,
                frame,
            );
            self.figure = Some(FigureGpu::new(
                device,
                &self.layouts,
                rigs,
                tables,
                targets,
                lightmap,
                sampler,
            ));
        }
    }

    pub fn write_figure_frame(
        &self,
        queue: &Queue,
        clip_from_figure: Mat4,
        lights: [Vec3; 2],
        tick: u32,
        partial_tick: f32,
    ) {
        let Some(gpu) = &self.figure else {
            return;
        };
        let frame = FrameUniform {
            slot_count: self.slot_count.min(self.slots.capacity),
            bone_capacity: self.figure_capacities.bones,
            visible_capacity: self.figure_capacities.full_rigs,
            face_capacity: self.figure_capacities.faces,
            ..figure_uniform(
                clip_from_figure,
                gpu.targets.depth_compare,
                tick,
                partial_tick,
            )
        };
        gpu.write_frame(queue, &frame, lights);
    }

    pub fn encode_figure_compute(&self, encoder: &mut CommandEncoder) {
        if let Some(figure) = &self.figure {
            figure.encode_compute(encoder, &self.pipelines, &self.pyramid_stand_in);
        }
    }

    pub fn encode_figure_draw(&self, pass: &mut RenderPass<'_>) {
        if let Some(figure) = &self.figure {
            figure.draw(pass, &self.arrays);
        }
    }

    pub fn encode_draw_impostors(&self, pass: &mut RenderPass<'_>) {
        self.world
            .draw_impostors(pass, &self.pipelines, &self.atlas);
    }
}
