use std::num::NonZero;

use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;
use bevy::shader::ShaderDefVal;

use wgpu::ComputePassTimestampWrites;

use crate::arenas::Arenas;
use crate::binds::Bindings;
use crate::budget::{Budget, VISIBLE_BYTES};
use crate::cull_bindings::{CullOrderedEntries, CullQuadEntries};
use crate::draw_mask::DrawMask;
use crate::draws::{DrawList, PARAMS_STRIDE};
use crate::layer::LayerGroup;
use mcrs_minecraft_mesh_format::DrawKind;
use mcrs_minecraft_render_deferred::Hiz;
use mcrs_minecraft_render_frame::{PassSlot, PassTimestamps};
use mcrs_minecraft_render_layout::{DrawArgRow, DrawArgs};

use mcrs_minecraft_render_sprites::{HEADROOM, Words};

const VISIBLE_STEP: usize = 1 << 20;

fn quad_list() -> DrawArgs {
    DrawArgs {
        instance_count: 1,
        ..default()
    }
}

pub fn args_reset() -> Vec<DrawArgs> {
    let dispatch = DrawArgs {
        vertex_count: 0,
        instance_count: 1,
        first_vertex: 1,
        first_instance: 0,
    };
    let mut rows = vec![DrawArgs::default(); DrawArgRow::TOTAL_SLOTS];
    for row in [DrawArgRow::FirstPassDraws, DrawArgRow::SecondPassDraws] {
        let first = row.first_slot();
        if let Some(draws) = rows.get_mut(first..first + DrawKind::COUNT) {
            draws.fill(quad_list());
        }
    }
    for row in [
        DrawArgRow::FirstPassQuadDispatch,
        DrawArgRow::SecondPassQuadDispatch,
        DrawArgRow::CandidateDispatch,
    ] {
        let first = row.first_slot();
        if let Some(dispatches) = rows.get_mut(first..first + DrawKind::COUNT) {
            dispatches.fill(dispatch);
        }
    }
    rows
}

const _: () = {
    assert!(
        DrawArgRow::FirstPassQuadDispatch.index() + 1 == DrawArgRow::SecondPassQuadDispatch.index()
    );
    assert!(
        DrawArgRow::SecondPassQuadDispatch.index() + 1 == DrawArgRow::CandidateDispatch.index()
    );
};

const DISPATCHES: u64 = DrawArgRow::FirstPassQuadDispatch.first_offset_bytes();
const DISPATCH_BYTES: u64 = DrawArgRow::byte_len(3);

const fn dispatch_offset(row: DrawArgRow, draw: DrawKind) -> Option<u64> {
    match row {
        DrawArgRow::FirstPassQuadDispatch
        | DrawArgRow::SecondPassQuadDispatch
        | DrawArgRow::CandidateDispatch => row.offset_bytes(draw).checked_sub(DISPATCHES),
        _ => None,
    }
}

pub const MODEL_DEPTH_BIAS: DepthBiasState = DepthBiasState {
    constant: 2,
    slope_scale: 1.0,
    clamp: 0.0,
};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TerrainCullSystems;

pub(crate) const CULL_THREADS: NonZero<u32> = NonZero::new(32).unwrap();
pub(crate) const GROUP_THREADS: NonZero<u32> = NonZero::new(256).unwrap();
const GROUPS_PER_STEP: u32 = 2;
const PYRAMID_GROUP: u32 = 2;

const _: () = assert!(
    mcrs_minecraft_mesh_format::pack::GROUP_QUADS <= CULL_THREADS.get() as usize
        && CULL_THREADS.get() <= 32
);

struct Pipelines {
    sections: CachedComputePipelineId,
    groups: CachedComputePipelineId,
    quads: CachedComputePipelineId,
    count: CachedComputePipelineId,
    scan: CachedComputePipelineId,
    scatter: CachedComputePipelineId,
    groups_second: CachedComputePipelineId,
    quads_second: CachedComputePipelineId,
}

struct Lists {
    visible: Buffer,
    batches: Words,
    candidates: Words,
    cave: Buffer,
    args: Buffer,
}

struct Layouts {
    ordered: BindGroupLayoutDescriptor,
    quad: BindGroupLayoutDescriptor,
}

struct Binds {
    ordered: BindGroup,
    quad: BindGroup,
}

#[derive(Clone, Copy)]
pub(crate) struct CullInputs<'a> {
    pub binds: &'a Bindings,
    pub list: &'a DrawList,
    pub hiz: &'a Hiz,
}

pub(crate) struct Cull {
    lists: Lists,
    args_reset: Buffer,
    dispatch: Buffer,
    layouts: Layouts,
    binds: Binds,
    pipelines: Pipelines,
    cull_grid: u32,
    group_grid: u32,
}

fn batch_bytes(groups: usize) -> u64 {
    const THREADS: usize = CULL_THREADS.get() as usize;
    ((groups / THREADS + usize::from(!groups.is_multiple_of(THREADS))) * 4) as u64
}

fn candidate_bytes(groups: usize) -> u64 {
    (groups * 12) as u64
}

fn visible_list(entries: usize, device: &RenderDevice) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("terrain visible list"),
        size: (entries * VISIBLE_BYTES) as u64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn cull_grid(limits: &WgpuLimits, threads: u32) -> u32 {
    const RESIDENT_INVOCATIONS: u32 = 1 << 19;
    let threads = threads
        .min(limits.max_compute_invocations_per_workgroup)
        .max(1);
    (RESIDENT_INVOCATIONS / threads)
        .min(limits.max_compute_workgroups_per_dimension)
        .max(1)
}

impl Pipelines {
    fn new(
        view_layout: &BindGroupLayoutDescriptor,
        layouts: &Layouts,
        section_slots: usize,
        device: &RenderDevice,
        asset_server: &AssetServer,
        pipeline_cache: &PipelineCache,
    ) -> Self {
        let shader: Handle<Shader> =
            asset_server.load("embedded://mcrs_minecraft_render_terrain/shaders/cull.wesl");
        let pyramid = Hiz::pyramid_layout();
        let ordered = vec![
            view_layout.clone(),
            layouts.ordered.clone(),
            pyramid.clone(),
        ];
        let quad = vec![view_layout.clone(), layouts.quad.clone(), pyramid];
        let mut shader_defs = vec![
            ShaderDefVal::UInt("CULL_THREADS".into(), CULL_THREADS.get()),
            ShaderDefVal::UInt("GROUP_THREADS".into(), GROUP_THREADS.get()),
            ShaderDefVal::UInt("GROUPS_PER_STEP".into(), GROUPS_PER_STEP),
            ShaderDefVal::UInt("SECTION_SLOTS".into(), section_slots as u32),
            ShaderDefVal::UInt(
                "CAVE_WORDS".into(),
                (section_slots / 32 + usize::from(!section_slots.is_multiple_of(32))) as u32,
            ),
            ShaderDefVal::UInt(
                "MAX_WORKGROUPS".into(),
                device.limits().max_compute_workgroups_per_dimension,
            ),
            ShaderDefVal::Int("MODEL_BIAS_CONSTANT".into(), MODEL_DEPTH_BIAS.constant),
            ShaderDefVal::UInt(
                "MODEL_BIAS_SLOPE_BITS".into(),
                MODEL_DEPTH_BIAS.slope_scale.to_bits(),
            ),
        ];
        if device.features().contains(WgpuFeatures::SUBGROUP) {
            shader_defs.push("SUBGROUPS".into());
        }
        let compute = |label: &str, layout: &Vec<BindGroupLayoutDescriptor>, entry: &str| {
            pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(label.to_owned().into()),
                layout: layout.clone(),
                shader: shader.clone(),
                shader_defs: shader_defs.clone(),
                entry_point: Some(entry.to_owned().into()),
                zero_initialize_workgroup_memory: true,
                ..default()
            })
        };
        Self {
            sections: compute("terrain cull sections", &quad, "cull_sections"),
            groups: compute("terrain cull groups", &quad, "cull_groups"),
            quads: compute("terrain cull quads", &quad, "cull_quads"),
            count: compute("terrain cull count", &ordered, "count_ordered"),
            scan: compute("terrain cull scan", &ordered, "scan_ordered"),
            scatter: compute("terrain cull scatter", &ordered, "scatter_ordered"),
            groups_second: compute("terrain cull groups second", &quad, "cull_groups_second"),
            quads_second: compute("terrain cull quads second", &quad, "cull_quads_second"),
        }
    }
}

impl Binds {
    fn new(
        layouts: &Layouts,
        lists: &Lists,
        arenas: &Arenas,
        device: &RenderDevice,
        cache: &PipelineCache,
    ) -> Self {
        Self {
            ordered: device.create_bind_group(
                "terrain cull",
                &cache.get_bind_group_layout(&layouts.ordered),
                &CullOrderedEntries {
                    groups: &arenas.groups,
                    visible: &lists.visible,
                    args: &lists.args,
                    cave_visible: &lists.cave,
                    sections: &arenas.sections,
                    batches: &lists.batches,
                    candidates: &lists.candidates,
                }
                .entries(),
            ),
            quad: device.create_bind_group(
                "terrain quad cull",
                &cache.get_bind_group_layout(&layouts.quad),
                &CullQuadEntries {
                    groups: &arenas.groups,
                    visible: &lists.visible,
                    args: &lists.args,
                    cave_visible: &lists.cave,
                    sections: &arenas.sections,
                    candidates: &lists.candidates,
                    quad_words: &arenas.quads,
                    model_words: &arenas.vertices,
                }
                .entries(),
            ),
        }
    }
}

impl Cull {
    pub fn new(
        budget: &Budget,
        arenas: &Arenas,
        view_layout: &BindGroupLayoutDescriptor,
        device: &RenderDevice,
        asset_server: &AssetServer,
        pipeline_cache: &PipelineCache,
    ) -> Self {
        let args_init = args_reset();
        let storage =
            |label, limit| Words::record_arena(label, limit, BufferUsages::STORAGE, device);
        let lists = Lists {
            visible: visible_list(VISIBLE_STEP, device),
            batches: storage("terrain cull batches", batch_bytes(budget.groups)),
            candidates: storage("terrain cull candidates", candidate_bytes(budget.groups)),
            cave: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("terrain cave visibility"),
                contents: bytemuck::cast_slice(&vec![
                    u32::MAX;
                    2 * (budget.sections / 32
                        + usize::from(
                            !budget.sections.is_multiple_of(32)
                        ))
                ]),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            }),
            args: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("terrain draw args"),
                contents: bytemuck::cast_slice(&args_init),
                usage: BufferUsages::STORAGE
                    | BufferUsages::INDIRECT
                    | BufferUsages::COPY_DST
                    | BufferUsages::COPY_SRC,
            }),
        };
        let layouts = Layouts {
            ordered: CullOrderedEntries::layout(),
            quad: CullQuadEntries::layout(),
        };
        let limits = device.limits();
        Self {
            binds: Binds::new(&layouts, &lists, arenas, device, pipeline_cache),
            pipelines: Pipelines::new(
                view_layout,
                &layouts,
                budget.sections,
                device,
                asset_server,
                pipeline_cache,
            ),
            lists,
            args_reset: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("terrain draw args reset"),
                contents: bytemuck::cast_slice(&args_init),
                usage: BufferUsages::COPY_SRC,
            }),
            dispatch: device.create_buffer(&BufferDescriptor {
                label: Some("terrain cull dispatch"),
                size: DISPATCH_BYTES,
                usage: BufferUsages::INDIRECT | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layouts,
            cull_grid: cull_grid(&limits, CULL_THREADS.get()),
            group_grid: cull_grid(&limits, GROUP_THREADS.get()),
        }
    }

    pub fn rebind(&mut self, arenas: &Arenas, device: &RenderDevice, cache: &PipelineCache) {
        self.binds = Binds::new(&self.layouts, &self.lists, arenas, device, cache);
    }

    pub fn visible(&self) -> &Buffer {
        &self.lists.visible
    }

    pub fn args(&self) -> &Buffer {
        &self.lists.args
    }

    pub fn fit_groups(
        &mut self,
        groups: usize,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
    ) {
        let lists = &mut self.lists;
        lists.batches.fit(batch_bytes(groups), device, encoder);
        lists
            .candidates
            .fit(candidate_bytes(groups), device, encoder);
    }

    pub fn holds_visible(&self, entries: usize) -> bool {
        (entries * VISIBLE_BYTES) as u64 <= self.lists.visible.size()
    }

    pub fn grow_visible(&mut self, entries: usize, device: &RenderDevice) {
        let grown = entries + entries / HEADROOM;
        let entries = (grown / VISIBLE_STEP * VISIBLE_STEP
            + VISIBLE_STEP * usize::from(!grown.is_multiple_of(VISIBLE_STEP)))
        .max(VISIBLE_STEP);
        bevy::log::info!(entries, "growing the visible list");
        self.lists.visible = visible_list(entries, device);
    }

    pub fn cave(&self) -> &Buffer {
        &self.lists.cave
    }

    pub fn second_pass(&self, list: &DrawList, pipeline_cache: &PipelineCache) -> bool {
        list.visible_entries != 0
            && pipeline_cache
                .get_compute_pipeline(self.pipelines.groups_second)
                .is_some()
    }

    pub fn cull(
        &self,
        CullInputs { binds, list, hiz }: CullInputs,
        section_slots: usize,
        pipeline_cache: &PipelineCache,
        timestamps: &PassTimestamps,
        mask: &DrawMask,
        encoder: &mut CommandEncoder,
    ) {
        let pipelines = &self.pipelines;
        let (Some(sections), Some(groups), Some(quads), Some(count), Some(scan), Some(scatter)) = (
            pipeline_cache.get_compute_pipeline(pipelines.sections),
            pipeline_cache.get_compute_pipeline(pipelines.groups),
            pipeline_cache.get_compute_pipeline(pipelines.quads),
            pipeline_cache.get_compute_pipeline(pipelines.count),
            pipeline_cache.get_compute_pipeline(pipelines.scan),
            pipeline_cache.get_compute_pipeline(pipelines.scatter),
        ) else {
            return;
        };

        let reset = self.args_reset.size();
        encoder.copy_buffer_to_buffer(&self.args_reset, 0, &self.lists.args, 0, reset);

        {
            let mut pass = timed_compute(
                encoder,
                "terrain cull sections",
                timestamps.compute(PassSlot::CullSections),
            );
            pass.set_pipeline(sections);
            pass.set_bind_group(0, &binds.view, &[0]);
            pass.set_bind_group(1, &self.binds.quad, &[]);
            hiz.bind(&mut pass, PYRAMID_GROUP);
            pass.dispatch_workgroups(
                ((section_slots as u32) / CULL_THREADS
                    + u32::from(!(section_slots as u32).is_multiple_of(CULL_THREADS.get())))
                .min(self.cull_grid),
                1,
                1,
            );
        }
        {
            let mut pass = timed_compute(
                encoder,
                "terrain cull blended",
                timestamps.compute(PassSlot::CullBlended),
            );
            pass.set_bind_group(1, &self.binds.ordered, &[]);
            hiz.bind(&mut pass, PYRAMID_GROUP);
            let blended = LayerGroup::Translucent;
            let batched = Dispatch {
                per_workgroup: CULL_THREADS,
                grid: self.cull_grid,
            };
            cull_group(&mut pass, binds, list, blended, count, mask, batched);
            pass.set_pipeline(scan);
            for (index, _) in list.drawn(blended, mask) {
                pass.set_bind_group(0, &binds.view, &[index as u32 * PARAMS_STRIDE]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            cull_group(&mut pass, binds, list, blended, scatter, mask, batched);
        }
        {
            let mut pass =
                timed_compute(encoder, "terrain cull", timestamps.compute(PassSlot::Cull));
            pass.set_bind_group(1, &self.binds.quad, &[]);
            hiz.bind(&mut pass, PYRAMID_GROUP);
            let grouped = Dispatch {
                per_workgroup: GROUP_THREADS,
                grid: self.group_grid,
            };
            cull_group(
                &mut pass,
                binds,
                list,
                LayerGroup::Opaque,
                groups,
                mask,
                grouped,
            );
        }
        self.copy_dispatches(encoder);
        {
            let mut pass = timed_compute(
                encoder,
                "terrain cull quads",
                timestamps.compute(PassSlot::CullQuads),
            );
            pass.set_bind_group(1, &self.binds.quad, &[]);
            hiz.bind(&mut pass, PYRAMID_GROUP);
            self.cull_indirect(
                &mut pass,
                binds,
                list,
                LayerGroup::Opaque,
                quads,
                mask,
                DrawArgRow::FirstPassQuadDispatch,
            );
        }
    }

    pub fn cull_second(
        &self,
        CullInputs { binds, list, hiz }: CullInputs,
        pipeline_cache: &PipelineCache,
        timestamps: &PassTimestamps,
        mask: &DrawMask,
        encoder: &mut CommandEncoder,
    ) {
        hiz.build(pipeline_cache, timestamps.compute(PassSlot::Hiz), encoder);
        let (Some(groups), Some(quads)) = (
            pipeline_cache.get_compute_pipeline(self.pipelines.groups_second),
            pipeline_cache.get_compute_pipeline(self.pipelines.quads_second),
        ) else {
            return;
        };
        self.copy_dispatches(encoder);
        {
            let mut pass = timed_compute(
                encoder,
                "terrain cull second",
                timestamps.compute(PassSlot::CullSecond),
            );
            pass.set_bind_group(1, &self.binds.quad, &[]);
            hiz.bind(&mut pass, PYRAMID_GROUP);
            for group in LayerGroup::ALL {
                self.cull_indirect(
                    &mut pass,
                    binds,
                    list,
                    group,
                    groups,
                    mask,
                    DrawArgRow::CandidateDispatch,
                );
            }
        }
        self.copy_dispatches(encoder);
        let mut pass = timed_compute(
            encoder,
            "terrain cull quads second",
            timestamps.compute(PassSlot::CullQuadsSecond),
        );
        pass.set_bind_group(1, &self.binds.quad, &[]);
        hiz.bind(&mut pass, PYRAMID_GROUP);
        for group in LayerGroup::ALL {
            self.cull_indirect(
                &mut pass,
                binds,
                list,
                group,
                quads,
                mask,
                DrawArgRow::SecondPassQuadDispatch,
            );
        }
    }

    fn copy_dispatches(&self, encoder: &mut CommandEncoder) {
        encoder.copy_buffer_to_buffer(
            &self.lists.args,
            DISPATCHES,
            &self.dispatch,
            0,
            DISPATCH_BYTES,
        );
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "independent inputs of one layer group"
        )
    )]
    fn cull_indirect<'pass>(
        &'pass self,
        pass: &mut ComputePass<'pass>,
        binds: &'pass Bindings,
        list: &DrawList,
        group: LayerGroup,
        pipeline: &'pass ComputePipeline,
        mask: &DrawMask,
        row: DrawArgRow,
    ) {
        pass.set_pipeline(pipeline);
        for (index, draw) in list.drawn(group, mask) {
            let Some(offset) = dispatch_offset(row, draw.kind) else {
                continue;
            };
            pass.push_debug_group(draw.kind.label());
            pass.set_bind_group(0, &binds.view, &[index as u32 * PARAMS_STRIDE]);
            pass.dispatch_workgroups_indirect(&self.dispatch, offset);
            pass.pop_debug_group();
        }
    }
}

fn timed_compute<'e>(
    encoder: &'e mut CommandEncoder,
    label: &'static str,
    timestamp_writes: Option<ComputePassTimestampWrites<'_>>,
) -> ComputePass<'e> {
    encoder.begin_compute_pass(&ComputePassDescriptor {
        label: Some(label),
        timestamp_writes,
    })
}

#[derive(Clone, Copy)]
struct Dispatch {
    per_workgroup: NonZero<u32>,
    grid: u32,
}

fn cull_group<'pass>(
    pass: &mut ComputePass<'pass>,
    binds: &'pass Bindings,
    list: &DrawList,
    group: LayerGroup,
    pipeline: &'pass ComputePipeline,
    mask: &DrawMask,
    dispatch: Dispatch,
) {
    pass.set_pipeline(pipeline);
    let mut open = None;
    for (index, draw) in list.drawn(group, mask) {
        if open != Some(draw.kind) {
            if open.is_some() {
                pass.pop_debug_group();
            }
            pass.push_debug_group(draw.kind.label());
            open = Some(draw.kind);
        }
        pass.set_bind_group(0, &binds.view, &[index as u32 * PARAMS_STRIDE]);
        pass.dispatch_workgroups(
            (draw.group_count / dispatch.per_workgroup
                + u32::from(
                    !draw
                        .group_count
                        .is_multiple_of(dispatch.per_workgroup.get()),
                ))
            .min(dispatch.grid),
            1,
            1,
        );
    }
    if open.is_some() {
        pass.pop_debug_group();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fmt::Write as _;
    use std::path::Path;

    use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources, TestGpu};
    use mcrs_minecraft_render_layout::{CameraUniform, SectionDesc};
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use wesl::CompileOptions;
    use wesl::syntax::{ModulePath, PathOrigin};
    use wgpu::{
        BufferDescriptor, BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor,
        ComputePipeline, ComputePipelineDescriptor, MapMode, PipelineCompilationOptions, PollType,
        ShaderModuleDescriptor, ShaderSource,
    };

    use crate::terrain_bindings::TerrainViewEntries;

    const SECTION_SLOTS: u32 = 64;
    const CAVE_WORDS: usize = 2;
    const COLUMN_STRIDE: usize = 4;
    const CAMERA_SECTION: [i32; 3] = [5, 4, -3];

    struct Column {
        offset: [i32; 2],
        drawn: bool,
    }

    struct Run {
        render_distance: u8,
        columns: &'static [Column],
    }

    const fn column(dx: i32, dz: i32, drawn: bool) -> Column {
        Column {
            offset: [dx, dz],
            drawn,
        }
    }

    const RUNS: [Run; 3] = [
        Run {
            render_distance: 2,
            columns: &[
                column(0, 0, true),
                column(1, 0, true),
                column(-1, 1, true),
                column(1, -1, true),
                column(2, 0, true),
                column(0, -2, true),
                column(3, 0, false),
                column(-3, 0, false),
                column(0, 3, false),
                column(2, 2, true),
                column(-2, -2, true),
                column(3, 2, false),
                column(2, -3, false),
            ],
        },
        Run {
            render_distance: 5,
            columns: &[
                column(5, 0, true),
                column(4, 4, true),
                column(4, 5, false),
                column(-5, -4, false),
            ],
        },
        Run {
            render_distance: 96,
            columns: &[
                column(0, 0, true),
                column(1, 1, true),
                column(96, 0, true),
                column(0, -96, true),
                column(97, 0, false),
                column(-97, 1, false),
                column(1, 97, false),
                column(68, 68, true),
                column(-68, 68, true),
                column(69, -68, true),
                column(69, 69, false),
                column(-69, -69, false),
                column(300, 0, false),
            ],
        },
    ];

    fn cull_wgsl(section_slots: u32) -> String {
        let packages = [
            ShaderPackage {
                name: "mcrs_minecraft_render_terrain",
                directory: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            },
            ShaderPackage {
                name: "mcrs_minecraft_render_layout",
                directory: Path::new(concat!(
                    env!("MCRS_WORKSPACE_ROOT"),
                    "/crates/render/world/mcrs_minecraft_render_layout/src"
                )),
            },
            ShaderPackage {
                name: "mcrs_minecraft_render_format",
                directory: Path::new(concat!(
                    env!("MCRS_WORKSPACE_ROOT"),
                    "/crates/render/world/mcrs_minecraft_render_format/src"
                )),
            },
        ];
        let mut options = CompileOptions {
            imports: true,
            condcomp: true,
            visibility: false,
            ..CompileOptions::default()
        };
        let mut constants = String::new();
        for (name, value) in [
            ("CULL_THREADS", 32),
            ("GROUP_THREADS", 256),
            ("GROUPS_PER_STEP", 2),
            ("SECTION_SLOTS", i64::from(section_slots)),
            ("CAVE_WORDS", i64::from(section_slots.div_ceil(32))),
            ("MAX_WORKGROUPS", 65535),
            ("MODEL_BIAS_CONSTANT", 0),
            ("MODEL_BIAS_SLOPE_BITS", 0),
        ] {
            options.features.flags.insert(name.to_owned(), true.into());
            writeln!(constants, "const {name} = {value};").unwrap();
        }
        let sources = ShaderSources {
            packages: &packages,
            constants,
        };
        let main = ModulePath {
            origin: PathOrigin::Package("mcrs_minecraft_render_terrain".to_owned()),
            components: vec!["shaders".to_owned(), "cull".to_owned()],
        };
        wesl::compile(&main, &options, &sources)
            .unwrap_or_else(|error| panic!("cull: {error}"))
            .to_string()
    }

    fn cull_sections(gpu: &TestGpu) -> ComputePipeline {
        let module = gpu.device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(cull_wgsl(SECTION_SLOTS).into()),
        });
        gpu.device
            .create_compute_pipeline(&ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &module,
                entry_point: Some("cull_sections"),
                compilation_options: PipelineCompilationOptions {
                    zero_initialize_workgroup_memory: true,
                    ..Default::default()
                },
                cache: None,
            })
    }

    fn shown(gpu: &TestGpu, pipeline: &ComputePipeline, run: &Run) -> u64 {
        let camera_data = CameraUniform {
            frustum: [[0.0, 0.0, 0.0, 1.0]; 5],
            section: CAMERA_SECTION,
            render_distance: u32::from(run.render_distance),
            ..CameraUniform::default()
        };
        let mut sections = [SectionDesc::default(); SECTION_SLOTS as usize];
        for (desc, column) in sections.iter_mut().step_by(COLUMN_STRIDE).zip(run.columns) {
            *desc = SectionDesc {
                section: [
                    CAMERA_SECTION[0] + column.offset[0],
                    0,
                    CAMERA_SECTION[2] + column.offset[1],
                ],
                scale: 1,
                face_base: 0,
            };
        }
        let mut cave = [0u32; 2 * CAVE_WORDS];
        cave[..CAVE_WORDS].fill(u32::MAX);

        let camera = gpu.buffer(bytemuck::bytes_of(&camera_data), BufferUsages::UNIFORM);
        let sections = gpu.buffer(bytemuck::cast_slice(&sections), BufferUsages::STORAGE);
        let cave = gpu.buffer(
            bytemuck::cast_slice(&cave),
            BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        );
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: cave.size(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view = gpu.bind(pipeline, 0, &[(TerrainViewEntries::CAMERA, &camera)]);
        let terrain = gpu.bind(
            pipeline,
            1,
            &[
                (CullQuadEntries::CAVE_VISIBLE, &cave),
                (CullQuadEntries::SECTIONS, &sections),
            ],
        );
        let mut encoder = gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &view, &[]);
            pass.set_bind_group(1, &terrain, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&cave, 0, &read, 0, cave.size());
        gpu.queue.submit([encoder.finish()]);
        read.slice(..).map_async(MapMode::Read, |_| {});
        gpu.device.poll(PollType::wait_indefinitely()).unwrap();
        let words: Vec<u32> =
            bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
        read.unmap();
        u64::from(words[CAVE_WORDS]) | (u64::from(words[CAVE_WORDS + 1]) << 32)
    }

    #[test]
    fn the_cull_shader_compiles_for_the_full_path() {
        let module = naga::front::wgsl::parse_str(&cull_wgsl(64))
            .unwrap_or_else(|error| panic!("cull: {error}"));
        if let Err(error) =
            Validator::new(ValidationFlags::all(), Capabilities::default()).validate(&module)
        {
            panic!("cull: {error:?}");
        }
    }

    #[test]
    fn the_section_cull_keeps_a_column_only_inside_the_render_distance() {
        let Some(gpu) = TestGpu::new("render tests") else {
            panic!("no adapter");
        };
        let pipeline = cull_sections(&gpu);
        let mut wrong = Vec::new();
        for run in &RUNS {
            let shown = shown(&gpu, &pipeline, run);
            for (index, column) in run.columns.iter().enumerate() {
                if (shown >> (index * COLUMN_STRIDE)) & 1 != u64::from(column.drawn) {
                    wrong.push((run.render_distance, column.offset, column.drawn));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "(r, offset, drawn by the rule) the kernel decided otherwise for: {wrong:?}"
        );
    }

    #[test]
    fn the_cull_grid_fits_a_dispatch_whatever_the_device_reports() {
        for limits in [
            WgpuLimits::downlevel_webgl2_defaults(),
            WgpuLimits::downlevel_defaults(),
            WgpuLimits::default(),
            WgpuLimits {
                max_compute_workgroups_per_dimension: 1,
                ..WgpuLimits::default()
            },
        ] {
            for threads in [CULL_THREADS, GROUP_THREADS] {
                let grid = cull_grid(&limits, threads.get());
                assert!(grid >= 1);
                assert!(grid <= limits.max_compute_workgroups_per_dimension.max(1));
            }
        }
    }
}
