use wgpu::{
    BindGroup, Buffer, BufferDescriptor, BufferUsages, CommandEncoder, ComputePassDescriptor,
    ComputePassTimestampWrites, Device, Queue, RenderPass,
};

use crate::binds::Binds;
use crate::capacities::Capacities;
use crate::counts_readback::{CountsReadback, EntityFrameCounts};
use crate::draw_tables::DrawTables;
use crate::draw_targets::DrawTargets;
use crate::entity_library::{EntityLibrary, MAX_ARRAYS, MAX_DEFINITIONS, VariantRecord};
use crate::figure_gpu::{FIGURE_RIGS, FigureGpu, figure_uniform};
use crate::figure_targets::FigureTargets;
use crate::figure_view::FigureFrame;
use crate::frame_uniform::FrameUniform;
use crate::gpu_buffers::{FrameBuffers, SlotBuffers, StaticBuffers, impostor_draws, impostor_list};
use crate::gpu_layouts::Layouts;
use crate::gpu_pipelines::{Pipelines, texture_arrays};
use crate::impostor_atlas::{BakeResources, ImpostorAtlas};
use crate::records::{CullRecord, InputRecord, ScatterEntry, StateRecord};
use crate::slot_upload::SlotUpload;
use mcrs_minecraft_render::Terrain;

const PYRAMID_GROUP: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct PassQueries<'a> {
    pub set: &'a wgpu::QuerySet,
    pub first: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputePass {
    Scatter,
    Cull,
    Pose,
    Expand,
}

impl ComputePass {
    pub const ALL: [Self; 4] = [Self::Scatter, Self::Cull, Self::Pose, Self::Expand];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Scatter => "entity scatter",
            Self::Cull => "entity cull",
            Self::Pose => "entity pose",
            Self::Expand => "entity expand",
        }
    }
}

pub struct EntityGpu {
    capacities: Capacities,
    layouts: Layouts,
    pipelines: Pipelines,
    arrays: Vec<BindGroup>,
    array_textures: Vec<wgpu::Texture>,
    variants: Vec<VariantRecord>,
    statics: StaticBuffers,
    slots: SlotBuffers,
    frame: FrameBuffers,
    pyramid_stand_in: BindGroup,
    atlas: ImpostorAtlas,
    readback: CountsReadback,
    binds: Binds,
    cull_grid: u32,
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
        let slots = SlotBuffers::new(device, slot_capacity);
        let frame = FrameBuffers::new(
            device,
            capacities,
            slot_capacity.max(1024),
            library.definitions.len(),
            library.arrays.len(),
        );
        let limits = device.limits();
        let cull_grid = ((1u32 << 19) / 64)
            .min(limits.max_compute_workgroups_per_dimension)
            .max(1);
        let atlas = ImpostorAtlas::new(device, library, &layouts.impostor_textures);
        let binds = Binds::new(device, &layouts, &slots, &statics, &frame, &atlas);
        let pyramid_stand_in = layouts.pyramid_stand_in(device);
        Self {
            capacities,
            binds,
            atlas,
            readback: CountsReadback::new(device),
            layouts,
            pipelines,
            arrays,
            array_textures,
            variants: library.variants.clone(),
            statics,
            slots,
            frame,
            pyramid_stand_in,
            cull_grid,
            scatter_count: 0,
            slot_count: 0,
            models: library.models.len(),
            figure_capacities: Capacities::for_cap(library, FIGURE_RIGS),
            figure: None,
        }
    }

    fn rebind(&mut self, device: &Device) {
        self.binds = self.binds_of(device, &self.frame);
        if let Some(mut figure) = self.figure.take() {
            figure.binds = self.binds_of(device, &figure.frame);
            self.figure = Some(figure);
        }
    }

    fn binds_of(&self, device: &Device, frame: &FrameBuffers) -> Binds {
        Binds::new(
            device,
            &self.layouts,
            &self.slots,
            &self.statics,
            frame,
            &self.atlas,
        )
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
    pub fn slot_states(&self) -> &Buffer {
        &self.slots.states
    }

    #[must_use]
    pub fn counters(&self) -> &Buffer {
        &self.frame.counters
    }

    #[must_use]
    pub fn bone_matrices(&self) -> &Buffer {
        &self.frame.bone_matrices
    }

    #[must_use]
    pub fn visible(&self) -> &Buffer {
        &self.frame.visible
    }

    pub fn upload(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        upload: &SlotUpload,
    ) {
        if upload.slot_capacity > self.slots.capacity {
            let grown = SlotBuffers::new(device, upload.slot_capacity.next_power_of_two());
            let mut grow = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("entity slot grow"),
            });
            self.slots.copy_into(&grown, &mut grow);
            queue.submit([grow.finish()]);
            self.frame.impostors = impostor_list(device, grown.capacity);
            self.frame.impostor_draws = impostor_draws(device, grown.capacity);
            self.slots = grown;
            self.rebind(device);
        }
        let ticks = upload.ticks.len() as u32;
        if ticks > self.frame.scatter_capacity {
            self.frame.scatter = device.create_buffer(&BufferDescriptor {
                label: Some("entity scatter"),
                size: u64::from(ticks.next_power_of_two()) * size_of::<ScatterEntry>() as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.frame.scatter_capacity = ticks.next_power_of_two();
            self.rebind(device);
        }
        if !upload.ticks.is_empty() {
            queue.write_buffer(&self.frame.scatter, 0, bytemuck::cast_slice(&upload.ticks));
        }
        self.scatter_count = ticks;
        self.slot_count = upload.slot_count;
        for range in &upload.culls {
            queue.write_buffer(
                &self.slots.culls,
                u64::from(range.first) * size_of::<CullRecord>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        for range in &upload.states {
            queue.write_buffer(
                &self.slots.states,
                u64::from(range.first) * size_of::<StateRecord>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        for range in &upload.inputs {
            queue.write_buffer(
                &self.slots.inputs,
                u64::from(range.first) * size_of::<InputRecord>() as u64,
                bytemuck::cast_slice(&range.records),
            );
        }
        for record in upload.states.iter().flat_map(|range| &range.records) {
            self.atlas.note(record);
        }
        self.atlas.bake_noted(
            device,
            queue,
            encoder,
            &BakeResources {
                pipeline: &self.pipelines.bake,
                draw_layout: &self.layouts.draw,
                images_layout: &self.layouts.impostor_textures,
                uniform: &self.frame.uniform,
                models: &self.statics.models,
                cuboids: &self.statics.cuboids,
                variants: &self.statics.variants,
                arrays: &self.arrays,
            },
        );
    }

    pub fn write_texels(&self, queue: &Queue, variant: u16, rgba: &[u8]) {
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

    pub fn take_counts(&mut self) -> Option<EntityFrameCounts> {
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
        queue.write_buffer(&self.frame.uniform, 0, bytemuck::bytes_of(&frame));
    }

    pub fn encode_compute(
        &mut self,
        encoder: &mut CommandEncoder,
        queries: Option<PassQueries<'_>>,
        terrain: Option<&Terrain>,
    ) {
        self.frame.reset_counters(encoder);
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
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Scatter.name()),
                timestamp_writes: writes(ComputePass::Scatter),
            });
            if self.scatter_count > 0 {
                pass.set_pipeline(&self.pipelines.scatter);
                pass.set_bind_group(0, &self.binds.scatter, &[]);
                pass.dispatch_workgroups(self.scatter_count.div_ceil(64), 1, 1);
            }
        }
        self.encode_rigs(encoder, &self.frame, &self.binds, terrain, writes);
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("entity impostor prepare"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.impostor_prepare);
            pass.set_bind_group(0, &self.binds.prepare, &[]);
            pass.dispatch_workgroups_indirect(&self.frame.indirect, self.impostor_args() + 16);
            pass.set_pipeline(&self.pipelines.impostor_draw_args);
            pass.set_bind_group(0, &self.binds.args, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        self.readback.encode(&self.frame.counters, encoder);
    }

    fn encode_rigs<'a>(
        &self,
        encoder: &mut CommandEncoder,
        frame: &FrameBuffers,
        binds: &Binds,
        terrain: Option<&Terrain>,
        writes: impl Fn(ComputePass) -> Option<ComputePassTimestampWrites<'a>>,
    ) {
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Cull.name()),
                timestamp_writes: writes(ComputePass::Cull),
            });
            pass.set_pipeline(&self.pipelines.cull);
            pass.set_bind_group(0, &binds.cull, &[]);
            pass.set_bind_group(PYRAMID_GROUP, &self.pyramid_stand_in, &[]);
            if let Some(terrain) = terrain {
                terrain.bind_depth_pyramid(&mut pass, PYRAMID_GROUP);
            }
            pass.dispatch_workgroups(self.slots.capacity.div_ceil(64).min(self.cull_grid), 1, 1);
            pass.set_pipeline(&self.pipelines.dispatch_args);
            pass.set_bind_group(0, &binds.args, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Pose.name()),
                timestamp_writes: writes(ComputePass::Pose),
            });
            pass.set_bind_group(0, &binds.pose, &[]);
            for (index, definition) in self.pipelines.definitions.iter().enumerate() {
                if let Some(pose) = &definition.pose {
                    pass.set_pipeline(pose);
                    pass.dispatch_workgroups_indirect(&frame.indirect, index as u64 * 12);
                }
            }
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Expand.name()),
                timestamp_writes: writes(ComputePass::Expand),
            });
            pass.set_bind_group(0, &binds.expand, &[]);
            let expand_base =
                MAX_DEFINITIONS.min(self.pipelines.definitions.len().max(1)) as u64 * 12;
            for (index, definition) in self.pipelines.definitions.iter().enumerate() {
                if definition.pose.is_some() {
                    pass.set_pipeline(&definition.expand);
                    pass.dispatch_workgroups_indirect(
                        &frame.indirect,
                        expand_base + index as u64 * 12,
                    );
                }
            }
            pass.set_pipeline(&self.pipelines.draw_args);
            pass.set_bind_group(0, &binds.args, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
    }

    pub fn encode_draw(&self, pass: &mut RenderPass<'_>) {
        self.encode_draw_full_rigs(pass);
        self.encode_draw_impostors(pass);
    }

    pub fn encode_draw_full_rigs(&self, pass: &mut RenderPass<'_>) {
        self.draw_rigs(
            pass,
            [&self.pipelines.draw_opaque, &self.pipelines.draw],
            &self.binds.draw,
            &self.frame.indirect,
        );
    }

    fn draw_rigs(
        &self,
        pass: &mut RenderPass<'_>,
        [opaque, cutout]: [&wgpu::RenderPipeline; 2],
        draw: &BindGroup,
        indirect: &Buffer,
    ) {
        pass.set_pipeline(opaque);
        pass.set_bind_group(0, draw, &[]);
        for (index, array) in self.arrays.iter().enumerate() {
            pass.set_bind_group(1, array, &[]);
            pass.draw_indirect(indirect, self.draw_base() + index as u64 * 16);
        }
        pass.set_pipeline(cutout);
        let cutout_base = self.impostor_args() + 48;
        for (index, array) in self.arrays.iter().enumerate() {
            pass.set_bind_group(1, array, &[]);
            pass.draw_indirect(indirect, cutout_base + index as u64 * 16);
        }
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
            let binds = self.binds_of(device, &frame);
            self.figure = Some(FigureGpu::new(
                device,
                &self.layouts,
                frame,
                binds,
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
        figure: &FigureFrame,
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
            ..figure_uniform(figure, gpu.targets.depth_compare, tick, partial_tick)
        };
        queue.write_buffer(&gpu.frame.uniform, 0, bytemuck::bytes_of(&frame));
        gpu.write_light(queue, figure);
    }

    pub fn encode_figure_compute(&self, encoder: &mut CommandEncoder) {
        let Some(figure) = &self.figure else {
            return;
        };
        figure.frame.reset_counters(encoder);
        self.encode_rigs(encoder, &figure.frame, &figure.binds, None, |_| None);
    }

    pub fn encode_figure_draw(&self, pass: &mut RenderPass<'_>) {
        let Some(figure) = &self.figure else {
            return;
        };
        pass.set_bind_group(2, figure.light_group(), &[]);
        self.draw_rigs(
            pass,
            [&figure.pipelines.draw_opaque, &figure.pipelines.draw],
            &figure.binds.draw,
            &figure.frame.indirect,
        );
    }

    pub fn encode_draw_impostors(&self, pass: &mut RenderPass<'_>) {
        pass.set_pipeline(&self.pipelines.impostor);
        pass.set_bind_group(0, &self.binds.impostor, &[]);
        self.atlas.bind_images(pass, 1);
        pass.draw_indirect(&self.frame.indirect, self.impostor_args());
        pass.set_pipeline(&self.pipelines.impostor_small);
        pass.draw_indirect(&self.frame.indirect, self.impostor_args() + 32);
    }

    fn impostor_args(&self) -> u64 {
        self.draw_base() + self.arrays.len().clamp(1, MAX_ARRAYS) as u64 * 16
    }

    fn draw_base(&self) -> u64 {
        self.pipelines.definitions.len().max(1) as u64 * 24
    }
}
