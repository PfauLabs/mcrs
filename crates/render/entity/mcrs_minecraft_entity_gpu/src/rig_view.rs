use wgpu::{
    BindGroup, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, BufferDescriptor,
    BufferUsages, CommandEncoder, ComputePassDescriptor, ComputePassTimestampWrites, Device, Queue,
    RenderPass, RenderPipeline,
};

use crate::counts_readback::CountsReadback;
use crate::frame_uniform::FrameUniform;
use crate::gpu_buffers::{FrameBuffers, SlotBuffers, StaticBuffers, impostor_draws, impostor_list};
use crate::gpu_layouts::{
    ARGS, Access, BUCKET, CULL, DRAW, EXPAND, Layouts, POSE, PREPARE, SCATTER, Slot,
};
use crate::gpu_pipelines::Pipelines;
use crate::impostor_atlas::{BakeResources, ImpostorAtlas, SharedBakeResources};
use mcrs_minecraft_entity_library::ScatterEntry;

const PYRAMID_GROUP: u32 = 1;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RigBuffer {
    Counters,
    Visible,
    BoneMatrices,
    Faces,
    Indirect,
}

struct Binds {
    scatter: BindGroup,
    cull: BindGroup,
    bucket: BindGroup,
    pose: BindGroup,
    expand: BindGroup,
    prepare: BindGroup,
    args: BindGroup,
    draw: BindGroup,
    impostor: BindGroup,
}

impl Binds {
    fn new(
        device: &Device,
        layouts: &Layouts,
        s: &SlotBuffers,
        st: &StaticBuffers,
        f: &FrameBuffers,
        atlas: &ImpostorAtlas,
    ) -> Self {
        let buffers: [(u32, BindingResource<'_>); 24] = [
            (0, f.uniform.as_entire_binding()),
            (1, s.ticks.as_entire_binding()),
            (3, s.tick_of_record.as_entire_binding()),
            (4, s.culls.as_entire_binding()),
            (5, s.states.as_entire_binding()),
            (6, s.inputs.as_entire_binding()),
            (8, st.models.as_entire_binding()),
            (9, st.bones.as_entire_binding()),
            (10, st.cuboids.as_entire_binding()),
            (11, f.visible.as_entire_binding()),
            (12, f.bone_matrices.as_entire_binding()),
            (13, f.instances.as_entire_binding()),
            (14, f.faces.as_entire_binding()),
            (15, f.counters.as_entire_binding()),
            (16, f.indirect.as_entire_binding()),
            (17, f.scatter.as_entire_binding()),
            (19, st.variants.as_entire_binding()),
            (20, st.cutout.as_entire_binding()),
            (21, f.impostors.as_entire_binding()),
            (22, atlas.pairs_binding()),
            (24, f.impostor_draws.as_entire_binding()),
            (25, atlas.covers_binding()),
            (26, st.definitions.as_entire_binding()),
            (27, f.unsorted_visible.as_entire_binding()),
        ];
        let bind = |label: &str, layout: &BindGroupLayout, bindings: &[(u32, Slot)]| {
            let entries: Vec<BindGroupEntry<'_>> = bindings
                .iter()
                .filter_map(|&(binding, _)| {
                    let resource = buffers.iter().find(|(at, _)| *at == binding)?.1.clone();
                    Some(BindGroupEntry { binding, resource })
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &entries,
            })
        };
        Self {
            scatter: bind("entity scatter", &layouts.scatter, &SCATTER),
            cull: bind("entity cull", &layouts.cull, &CULL),
            bucket: bind("entity bucket", &layouts.bucket, &BUCKET),
            pose: bind("entity pose", &layouts.pose, &POSE),
            expand: bind("entity expand", &layouts.expand, &EXPAND),
            prepare: bind("entity impostor prepare", &layouts.prepare, &PREPARE),
            args: bind("entity args", &layouts.args, &ARGS),
            draw: bind("entity draw", &layouts.draw, &DRAW),
            impostor: bind(
                "entity impostor",
                &layouts.impostor,
                &[
                    (0, Slot::Frame),
                    (
                        24,
                        Slot::Storage {
                            access: Access::ReadOnly,
                        },
                    ),
                ],
            ),
        }
    }
}

pub(crate) struct RigView {
    frame: FrameBuffers,
    binds: Binds,
    cull_workgroups: u32,
}

impl RigView {
    pub(crate) fn new(
        device: &Device,
        layouts: &Layouts,
        slots: &SlotBuffers,
        statics: &StaticBuffers,
        atlas: &ImpostorAtlas,
        frame: FrameBuffers,
    ) -> Self {
        Self {
            binds: Binds::new(device, layouts, slots, statics, &frame, atlas),
            frame,
            cull_workgroups: cull_workgroups(device, slots),
        }
    }

    pub(crate) fn rebind(
        &mut self,
        device: &Device,
        layouts: &Layouts,
        slots: &SlotBuffers,
        statics: &StaticBuffers,
        atlas: &ImpostorAtlas,
    ) {
        self.binds = Binds::new(device, layouts, slots, statics, &self.frame, atlas);
        self.cull_workgroups = cull_workgroups(device, slots);
    }

    pub(crate) fn grow_impostors(&mut self, device: &Device, slots: u32) {
        self.frame.impostors = impostor_list(device, slots);
        self.frame.impostor_draws = impostor_draws(device, slots);
    }

    pub(crate) fn fit_scatter(&mut self, device: &Device, ticks: u32) -> bool {
        if ticks <= self.frame.scatter_capacity {
            return false;
        }
        self.frame.scatter = device.create_buffer(&BufferDescriptor {
            label: Some("entity scatter"),
            size: u64::from(ticks.next_power_of_two()) * size_of::<ScatterEntry>() as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.frame.scatter_capacity = ticks.next_power_of_two();
        true
    }

    pub(crate) fn write_scatter(&self, queue: &Queue, ticks: &[ScatterEntry]) {
        if !ticks.is_empty() {
            queue.write_buffer(&self.frame.scatter, 0, bytemuck::cast_slice(ticks));
        }
    }

    pub(crate) fn bake_impostors(
        &self,
        atlas: &mut ImpostorAtlas,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        shared: SharedBakeResources<'_>,
    ) {
        let resources = BakeResources {
            shared,
            uniform: &self.frame.uniform,
        };
        atlas.bake_noted(device, queue, encoder, &resources);
    }

    pub(crate) fn write_frame(&self, queue: &Queue, frame: &FrameUniform) {
        queue.write_buffer(&self.frame.uniform, 0, bytemuck::bytes_of(frame));
    }

    pub(crate) fn encode_scatter(
        &self,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
        count: u32,
        timestamp_writes: Option<ComputePassTimestampWrites<'_>>,
    ) {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some(ComputePass::Scatter.name()),
            timestamp_writes,
        });
        if count > 0 {
            pass.set_pipeline(&pipelines.scatter);
            pass.set_bind_group(0, &self.binds.scatter, &[]);
            pass.dispatch_workgroups(count / 64 + u32::from(!count.is_multiple_of(64)), 1, 1);
        }
    }

    pub(crate) fn encode_rigs<'a>(
        &self,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
        pyramid_stand_in: &BindGroup,
        pyramid: Option<&BindGroup>,
        writes: impl Fn(ComputePass) -> Option<ComputePassTimestampWrites<'a>>,
    ) {
        self.frame.reset_counters(encoder);
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Cull.name()),
                timestamp_writes: writes(ComputePass::Cull),
            });
            pass.set_pipeline(&pipelines.cull);
            pass.set_bind_group(0, &self.binds.cull, &[]);
            pass.set_bind_group(PYRAMID_GROUP, pyramid_stand_in, &[]);
            if let Some(pyramid) = pyramid {
                pass.set_bind_group(PYRAMID_GROUP, pyramid, &[]);
            }
            pass.dispatch_workgroups(self.cull_workgroups, 1, 1);
            pass.set_pipeline(&pipelines.dispatch_args);
            pass.set_bind_group(0, &self.binds.args, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            pass.set_pipeline(&pipelines.bucket_visible);
            pass.set_bind_group(0, &self.binds.bucket, &[]);
            pass.dispatch_workgroups_indirect(&self.frame.indirect, self.frame.bucket_args);
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Pose.name()),
                timestamp_writes: writes(ComputePass::Pose),
            });
            pass.set_bind_group(0, &self.binds.pose, &[]);
            for (index, definition) in pipelines.definitions.iter().enumerate() {
                if let Some(pose) = &definition.pose {
                    pass.set_pipeline(pose);
                    pass.dispatch_workgroups_indirect(&self.frame.indirect, index as u64 * 12);
                }
            }
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(ComputePass::Expand.name()),
                timestamp_writes: writes(ComputePass::Expand),
            });
            pass.set_bind_group(0, &self.binds.expand, &[]);
            let expand_base = pipelines.definitions.len() as u64 * 12;
            for (index, definition) in pipelines.definitions.iter().enumerate() {
                if definition.pose.is_some() {
                    pass.set_pipeline(&definition.expand);
                    pass.dispatch_workgroups_indirect(
                        &self.frame.indirect,
                        expand_base + index as u64 * 12,
                    );
                }
            }
            pass.set_pipeline(&pipelines.draw_args);
            pass.set_bind_group(0, &self.binds.args, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
    }

    pub(crate) fn encode_impostor_prepare(
        &self,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
    ) {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("entity impostor prepare"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipelines.impostor_prepare);
        pass.set_bind_group(0, &self.binds.prepare, &[]);
        pass.dispatch_workgroups_indirect(&self.frame.indirect, self.frame.impostor_args + 16);
        pass.set_pipeline(&pipelines.impostor_draw_args);
        pass.set_bind_group(0, &self.binds.args, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }

    pub(crate) fn encode_readback(
        &self,
        readback: &mut CountsReadback,
        encoder: &mut CommandEncoder,
    ) {
        readback.encode(&self.frame.counters, encoder);
    }

    pub(crate) fn draw_rigs(
        &self,
        pass: &mut RenderPass<'_>,
        [opaque, cutout]: [&RenderPipeline; 2],
        arrays: &[BindGroup],
    ) {
        pass.set_pipeline(opaque);
        pass.set_bind_group(0, &self.binds.draw, &[]);
        for (index, array) in arrays.iter().enumerate() {
            pass.set_bind_group(1, array, &[]);
            pass.draw_indirect(
                &self.frame.indirect,
                self.frame.draw_base + index as u64 * 16,
            );
        }
        pass.set_pipeline(cutout);
        let cutout_base = self.frame.impostor_args + 48;
        for (index, array) in arrays.iter().enumerate() {
            pass.set_bind_group(1, array, &[]);
            pass.draw_indirect(&self.frame.indirect, cutout_base + index as u64 * 16);
        }
    }

    pub(crate) fn draw_impostors(
        &self,
        pass: &mut RenderPass<'_>,
        pipelines: &Pipelines,
        atlas: &ImpostorAtlas,
    ) {
        pass.set_pipeline(&pipelines.impostor);
        pass.set_bind_group(0, &self.binds.impostor, &[]);
        atlas.bind_images(pass, 1);
        pass.draw_indirect(&self.frame.indirect, self.frame.impostor_args);
        pass.set_pipeline(&pipelines.impostor_small);
        pass.draw_indirect(&self.frame.indirect, self.frame.impostor_args + 32);
    }

    pub(crate) fn encode_copy_for_reading(
        &self,
        buffer: RigBuffer,
        device: &Device,
        encoder: &mut CommandEncoder,
    ) -> Buffer {
        let source = match buffer {
            RigBuffer::Counters => &self.frame.counters,
            RigBuffer::Visible => &self.frame.visible,
            RigBuffer::BoneMatrices => &self.frame.bone_matrices,
            RigBuffer::Faces => &self.frame.faces,
            RigBuffer::Indirect => &self.frame.indirect,
        };
        let copy = device.create_buffer(&BufferDescriptor {
            label: Some("entity rig readback"),
            size: source.size(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(source, 0, &copy, 0, source.size());
        copy
    }
}

fn cull_workgroups(device: &Device, slots: &SlotBuffers) -> u32 {
    let grid = ((1u32 << 19) / 64)
        .min(device.limits().max_compute_workgroups_per_dimension)
        .max(1);
    (slots.capacity / 64 + u32::from(!slots.capacity.is_multiple_of(64))).min(grid)
}
