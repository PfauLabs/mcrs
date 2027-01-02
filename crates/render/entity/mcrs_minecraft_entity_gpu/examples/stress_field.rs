//! The stress scene S1 of `docs/entity-render-budget.md`, section 5.1: 100,000 pigs on a field
//! of 316 × 316 blocks, one pig on each block, 10% with a saddle, half of them walking. The
//! camera stands at a corner at the eye height 1.62 and looks along the diagonal, at 2560 × 1440.
//!
//! ```sh
//! cargo run --release -p mcrs_minecraft_entity_gpu --example stress_field
//! ```
//!
//! It times each compute pass of the entity passes with pass timestamps. It also prints the
//! difference of the wall time of frames with and without the draw, which does not measure the
//! draw on Metal; `tools/metal-trace` does (section 4.15). Each frame starts with a
//! compute pass of arithmetic, `MCRS_GPU_HOT` workgroups (16384 by default), that holds the GPU
//! at its clock. It writes the last counter of the entity passes, so the
//! passes wait for it.
//!
//! The pigs are entities of a Bevy app with `EntityViewPlugin`, so each one has the slot
//! records, the layers and the input record that the client gives it. It times one update of
//! that app, which is the CPU work of the main world for the drawn entities, and the upload of
//! its records. A frame with a tick and a frame between two ticks have their own medians. It
//! says when the pig needs no input record, because no frame then evaluates its animation.
//!
//! Every pass has a label, so `tools/metal-trace` reads the GPU time of each one from a Metal
//! System Trace: `gbuffer entities` and `gbuffer no entities` alternate. With `MCRS_SPLIT_DRAW`
//! the draw is two passes, `gbuffer full rigs` and `gbuffer impostors`. `MCRS_DRAW_ONLY=full_rigs`
//! or `impostors` leaves the other draw out of `gbuffer entities`.

#[path = "../tests/support/gpu.rs"]
mod gpu;

use std::time::{Duration, Instant};

use anyhow::{Context, ensure};
use bevy::prelude::{App, Entity, Fixed, MinimalPlugins, Time, World};
use bevy::time::TimeUpdateStrategy;
use glam::camera::rh::proj::directx;
use glam::camera::rh::view;
use glam::{DVec3, Vec2, Vec3};
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_entity_animation::ScopeRate;
use mcrs_minecraft_entity_gpu::{
    ComputePass, EntityFrameCounts, EntityGpu, FULL_RIG_CAP, FrameUniform, HeightThreshold,
    PassQueries, RigBuffer, fitting_capacities,
};
use mcrs_minecraft_entity_library::{Capacities, EntityLibrary, host_properties};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::{
    EntityAssets, EntityClock, EntityPasses, EntityViewPlugin, SlotArena,
};
use mcrs_minecraft_entity_visual::{ClientEntity, Equipment, Living, Motion};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_motion_state::{Age, Rotation, Transform};
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_render_format::FrameView;
use mcrs_minecraft_resource_fixtures::resource_set;
use wgpu::CommandEncoderDescriptor;
use wgpu::PipelineCompilationOptions;
use wgpu::TextureViewDescriptor;

const SIDE: i32 = 316;
const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;
const FRAMES_PER_TICK: u32 = 3;
const WARMUP: u32 = 60;
const MEASURED: u32 = 256;

/// The time from one frame to the next. Three frames make one tick exactly, and the first
/// frame of each three is the one with the tick.
const FRAME_TIMES: [Duration; FRAMES_PER_TICK as usize] = [
    Duration::from_nanos(16_666_667),
    Duration::from_nanos(16_666_666),
    Duration::from_nanos(16_666_667),
];
const TICK_TIME: Duration = Duration::from_millis(50);

struct Pig {
    entity: Entity,
    walking: bool,
    heading: f32,
}

fn random(state: &mut u64) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

/// The app of the main world with the entity assets of the corpus.
fn view_app(array_layers: u32) -> anyhow::Result<App> {
    let assets = EntityAssets::build(
        resource_set(),
        test_registries(),
        &host_properties()?,
        array_layers,
        1,
    );
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, EntityViewPlugin))
        .insert_resource(assets)
        .insert_resource(Time::<Fixed>::from_duration(TICK_TIME));
    app.finish();
    app.insert_resource(EntityPasses(true));
    Ok(app)
}

/// The pigs of the field, one on each block.
fn spawn(world: &mut World, seed: &mut u64) -> Vec<Pig> {
    let mut pigs = Vec::new();
    for x in 0..SIDE {
        for z in 0..SIDE {
            if pigs.len() == 100_000 {
                break;
            }
            let mut equipment = Equipment::default();
            if random(seed) < 0.1 {
                let saddle = ItemTemplate::new(Kind(1), Count::ONE);
                equipment.set(EquipmentSlot::Saddle, Some(saddle));
            }
            let walking = random(seed) < 0.5;
            let heading = random(seed) * 360.0;
            let position = DVec3::new(f64::from(x) + 0.5, 64.0, f64::from(z) + 0.5);
            let transform =
                Transform::from_translation(position).with_rotation(Rotation::new(heading, 0.0));
            let mut living = Living::new(heading + 20.0);
            living.body_yaw = heading;
            let entity = world
                .spawn((
                    ClientEntity {
                        network_id: pigs.len() as i32,
                        uuid: <_>::default(),
                    },
                    EntityType::Pig,
                    (transform, Motion::new(transform, position)),
                    Age::new(0),
                    living,
                    equipment,
                ))
                .id();
            pigs.push(Pig {
                entity,
                walking,
                heading,
            });
        }
    }
    pigs
}

/// The colour targets and the depth target of the frame.
struct Gbuffer {
    colors: [wgpu::TextureView; 3],
    depth: wgpu::TextureView,
}

fn gbuffer(device: &wgpu::Device) -> Gbuffer {
    let target = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: WIDTH,
                    height: HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor::default())
    };
    Gbuffer {
        colors: [
            target(wgpu::TextureFormat::Rgba8Unorm),
            target(wgpu::TextureFormat::Rgba16Float),
            target(wgpu::TextureFormat::Rgba16Float),
        ],
        depth: target(wgpu::TextureFormat::Depth32Float),
    }
}

/// One tick: each pig gets older, and a walking pig makes a step along a seeded path.
fn walk(world: &mut World, pigs: &mut [Pig], seed: &mut u64) -> anyhow::Result<()> {
    let mut moving = world.query::<(&mut Age, &mut Motion, &mut Transform, &mut Living)>();
    for pig in pigs {
        let (mut age, mut motion, mut transform, mut living) = moving.get_mut(world, pig.entity)?;
        age.advance();
        if !pig.walking {
            continue;
        }
        pig.heading += (random(seed) - 0.5) * 10.0;
        let direction = f64::from(pig.heading.to_radians());
        let step = 0.05 + 0.1 * random(seed);
        motion.previous = *transform;
        let side = f64::from(SIDE);
        let position = &mut transform.translation;
        position.x = (position.x - direction.sin() * f64::from(step)).clamp(0.0, side);
        position.z = (position.z + direction.cos() * f64::from(step)).clamp(0.0, side);
        transform.rotation = Rotation::new(pig.heading, 0.0);
        living.previous_body_yaw = living.body_yaw;
        living.previous_head_yaw = living.head_yaw;
        living.body_yaw = pig.heading;
        living.head_yaw = pig.heading + 20.0;
        living.walk.advance(4.0 * step, 1.0);
    }
    Ok(())
}

/// The camera at the corner of the field, at the eye height, along the diagonal.
fn camera() -> FrameView {
    let eye = Vec3::new(0.0, 64.0 + 1.62, 0.0);
    let section = (eye / 16.0).floor().as_ivec3();
    let offset = eye - section.as_vec3() * 16.0;
    let projection = directx::perspective_infinite_reverse(
        70f32.to_radians(),
        WIDTH as f32 / HEIGHT as f32,
        0.05,
    );
    let view = view::look_to_mat4(offset, Vec3::new(1.0, -0.05, 1.0).normalize(), Vec3::Y);
    FrameView::new(
        projection,
        view,
        section,
        offset,
        Vec2::new(WIDTH as f32, HEIGHT as f32),
    )
}

/// Which entity draws a frame makes, each in its own labelled render pass so that a Metal
/// System Trace times it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntityDraw {
    None,
    All,
    /// The full rigs and the impostors in two passes; the second pass loads the targets.
    Split,
}

/// What a gbuffer pass does with the contents of its targets.
#[derive(Clone, Copy)]
enum Targets {
    Clear,
    Load,
}

/// A gbuffer render pass on `targets`, cleared or loaded.
fn gbuffer_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    targets: &'a Gbuffer,
    label: &str,
    load: Targets,
) -> wgpu::RenderPass<'a> {
    let colors: Vec<Option<wgpu::RenderPassColorAttachment<'_>>> = targets
        .colors
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: match load {
                        Targets::Clear => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        Targets::Load => wgpu::LoadOp::Load,
                    },
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &colors,
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &targets.depth,
            depth_ops: Some(wgpu::Operations {
                load: match load {
                    Targets::Clear => wgpu::LoadOp::Clear(0.0),
                    Targets::Load => wgpu::LoadOp::Load,
                },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// The gbuffer passes of a frame.
fn draw_gbuffer(
    encoder: &mut wgpu::CommandEncoder,
    targets: &Gbuffer,
    entity_gpu: &EntityGpu,
    draw: EntityDraw,
) {
    match draw {
        EntityDraw::None => {
            gbuffer_pass(encoder, targets, "gbuffer no entities", Targets::Clear);
        }
        EntityDraw::All => {
            let mut pass = gbuffer_pass(encoder, targets, "gbuffer entities", Targets::Clear);
            match std::env::var("MCRS_DRAW_ONLY").as_deref() {
                Ok("full_rigs") => entity_gpu.encode_draw_full_rigs(&mut pass),
                Ok("impostors") => entity_gpu.encode_draw_impostors(&mut pass),
                _ => entity_gpu.encode_draw(&mut pass),
            }
        }
        EntityDraw::Split => {
            entity_gpu.encode_draw_full_rigs(&mut gbuffer_pass(
                encoder,
                targets,
                "gbuffer full rigs",
                Targets::Clear,
            ));
            entity_gpu.encode_draw_impostors(&mut gbuffer_pass(
                encoder,
                targets,
                "gbuffer impostors",
                Targets::Load,
            ));
        }
    }
}

/// A compute pass of arithmetic that keeps the GPU at its clock.
struct Heater {
    pipeline: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    workgroups: u32,
}

impl Heater {
    /// A heater that writes the last word of its own sink.
    fn new(device: &wgpu::Device) -> Self {
        let sink = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("heater sink"),
            size: 64 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("heater"),
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var<storage, read_write> sink: array<f32>;
                @compute @workgroup_size(64)
                fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
                    var x = f32(id.x);
                    for (var i = 0u; i < 4096u; i = i + 1u) { x = fma(x, 1.0001, 0.5); }
                    if (x == 0.125) { sink[63] = x; }
                }"
                .into(),
            ),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("heater"),
            layout: None,
            module: &module,
            entry_point: Some("heat"),
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sink.as_entire_binding(),
            }],
        });
        let workgroups = std::env::var("MCRS_GPU_HOT")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(16384);
        Self {
            pipeline,
            bind,
            workgroups,
        }
    }

    fn encode(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("heater"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.dispatch_workgroups(self.workgroups, 1, 1);
    }
}

/// The samples of the measured frames.
#[derive(Default)]
struct Measurements {
    pass_times: [Vec<f64>; 4],
    wall_with: Vec<f64>,
    wall_without: Vec<f64>,
    tick_frames: CpuFrames,
    other_frames: CpuFrames,
}

/// The CPU samples of the frames of one kind.
#[derive(Default)]
struct CpuFrames {
    update: Vec<f64>,
    upload: Vec<f64>,
    bytes: Vec<f64>,
}

fn report(measured: &mut Measurements) {
    let mut sum = 0.0;
    for (pass, times) in ComputePass::ALL.iter().zip(&mut measured.pass_times) {
        let value = median(times);
        sum += value;
        println!(
            "{:<16} {value:.4} ms median of {}",
            pass.name(),
            times.len()
        );
    }
    let draw = median(&mut measured.wall_with) - median(&mut measured.wall_without);
    println!(
        "draw (wall with − without) {draw:.4} ms; wall with {:.3} ms, without {:.3} ms",
        median(&mut measured.wall_with),
        median(&mut measured.wall_without)
    );
    println!("all entity passes {:.4} ms", sum + draw);
    for (name, frames) in [
        ("with a tick", &mut measured.tick_frames),
        ("between ticks", &mut measured.other_frames),
    ] {
        println!(
            "CPU frame {name}: update {:.3} ms, upload {:.3} ms, {:.2} MB (medians)",
            median(&mut frames.update),
            median(&mut frames.upload),
            median(&mut frames.bytes) / 1e6
        );
    }
}

/// How the pig of the corpus divides its animation between the CPU and the GPU.
fn report_inputs(library: &EntityLibrary) -> anyhow::Result<()> {
    let Some(tables) = library
        .definitions
        .iter()
        .find(|tables| tables.identifier == "minecraft:pig")
    else {
        println!("the corpus has no pig");
        return Ok(());
    };
    let program = tables
        .program
        .as_ref()
        .map_err(|error| anyhow::anyhow!("the pig has no program: {error}"))?;
    if program.inputs.is_used() {
        println!(
            "the pig needs an input record; a slot holds {} values",
            library.input_values()
        );
    } else {
        println!("the pig needs no input record");
    }
    println!(
        "the CPU evaluates its animation: {}",
        tables.pace != ScopeRate::Change
    );
    Ok(())
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// The timestamps of the four compute passes of a frame.
struct PassClock {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    period: f64,
}

impl PassClock {
    fn new(gpu: &gpu::Gpu) -> Self {
        Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 8,
            }),
            resolve: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 64,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            period: f64::from(gpu.queue.get_timestamp_period()),
        }
    }

    fn sample(&self, gpu: &gpu::Gpu, pass_times: &mut [Vec<f64>; 4]) -> anyhow::Result<()> {
        let bytes = gpu.read(&self.resolve)?;
        let stamps: &[[u64; 2]] = bytemuck::cast_slice(&bytes);
        for (&[begin, end], times) in stamps.iter().zip(pass_times) {
            if end > begin {
                times.push((end - begin) as f64 * self.period / 1e6);
            }
        }
        Ok(())
    }
}

/// The field of pigs and all that draws it.
struct Stress {
    gpu: gpu::Gpu,
    app: App,
    seed: u64,
    pigs: Vec<Pig>,
    capacities: Capacities,
    entity_gpu: EntityGpu,
    targets: Gbuffer,
    frame_view: FrameView,
    heater: Heater,
    clock: PassClock,
    split: bool,
    threshold: HeightThreshold,
    measured: Measurements,
}

impl Stress {
    fn new() -> anyhow::Result<Self> {
        let gpu = gpu::Gpu::new().context("no adapter")?;
        println!("adapter: {}", gpu.name);
        let mut app = view_app(gpu.device.limits().max_texture_array_layers)?;
        report_inputs(&app.world().resource::<EntityAssets>().library)?;

        let mut seed = 0x5eed_u64;
        let pigs = spawn(app.world_mut(), &mut seed);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.update();
        let library = &app.world().resource::<EntityAssets>().library;
        let capacities = fitting_capacities(library, FULL_RIG_CAP, &gpu.device.limits())
            .context("the library does not fit the device limits")?;
        println!("full rig cap: {}", capacities.full_rigs);
        let slots = app.world().resource::<SlotArena>().capacity();
        let entity_gpu = gpu.entity_gpu(library, capacities, slots);
        Ok(Self {
            targets: gbuffer(&gpu.device),
            frame_view: camera(),
            heater: Heater::new(&gpu.device),
            clock: PassClock::new(&gpu),
            split: std::env::var_os("MCRS_SPLIT_DRAW").is_some(),
            threshold: HeightThreshold::new(),
            measured: Measurements::default(),
            gpu,
            app,
            seed,
            pigs,
            capacities,
            entity_gpu,
        })
    }

    /// Runs one frame with the step `step`. The measurements keep it after the warm up.
    fn frame(&mut self, frame_index: u32, step: Duration) -> anyhow::Result<()> {
        let measured = frame_index.checked_sub(WARMUP);
        let draw = measured.unwrap_or(0).is_multiple_of(2);
        let ticks = frame_index.is_multiple_of(FRAMES_PER_TICK);
        if ticks {
            walk(self.app.world_mut(), &mut self.pigs, &mut self.seed)?;
        }
        self.app
            .insert_resource(TimeUpdateStrategy::ManualDuration(step));
        let started = Instant::now();
        self.app.update();
        let update = started.elapsed();
        let clock = *self.app.world().resource::<EntityClock>();
        ensure!(
            clock.tick == frame_index / FRAMES_PER_TICK + 1,
            "frame {frame_index} is in tick {}",
            clock.tick
        );

        let gpu = &self.gpu;
        let mut encoder = gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        self.heater.encode(&mut encoder);
        let started = Instant::now();
        let upload = self
            .app
            .world_mut()
            .resource_mut::<SlotArena>()
            .take_upload();
        self.entity_gpu
            .upload(&gpu.device, &gpu.queue, &mut encoder, upload.records());
        if measured.is_some() {
            let frames = if ticks {
                &mut self.measured.tick_frames
            } else {
                &mut self.measured.other_frames
            };
            frames.update.push(update.as_secs_f64() * 1e3);
            frames.upload.push(started.elapsed().as_secs_f64() * 1e3);
            frames.bytes.push(upload.bytes() as f64);
        }
        let taken = self.entity_gpu.take_counts();
        for error in &taken.failures {
            eprintln!("{error}");
        }
        if let Some(counts) = taken.counts {
            self.threshold
                .update(counts.largest_demand(self.capacities));
        }
        let uniform = FrameUniform {
            height_threshold: self.threshold.pixels(),
            ..FrameUniform::new(
                &self.frame_view,
                clock.tick,
                clock.partial_tick,
                CardinalLight::Default,
            )
        };
        self.entity_gpu
            .write_frame(&gpu.queue, &uniform, upload.slot_count);
        self.encode_passes(&mut encoder, draw);
        let submitted = Instant::now();
        self.gpu.queue.submit([encoder.finish()]);
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        let wall = submitted.elapsed().as_secs_f64() * 1e3;
        if measured.is_none() {
            return Ok(());
        }
        if draw {
            self.measured.wall_with.push(wall);
        } else {
            self.measured.wall_without.push(wall);
        }
        self.clock.sample(&self.gpu, &mut self.measured.pass_times)
    }

    fn encode_passes(&mut self, encoder: &mut wgpu::CommandEncoder, draw: bool) {
        self.entity_gpu.encode_compute(
            encoder,
            Some(PassQueries {
                set: &self.clock.queries,
                first: 0,
            }),
            None,
        );
        let entity_draw = match (draw, self.split) {
            (false, _) => EntityDraw::None,
            (true, false) => EntityDraw::All,
            (true, true) => EntityDraw::Split,
        };
        draw_gbuffer(encoder, &self.targets, &self.entity_gpu, entity_draw);
        encoder.resolve_query_set(&self.clock.queries, 0..8, &self.clock.resolve, 0);
    }

    fn report(mut self) -> anyhow::Result<()> {
        let counters = self.gpu.read_rig(&self.entity_gpu, RigBuffer::Counters)?;
        let counts = EntityFrameCounts::of(bytemuck::cast_slice(&counters));
        println!(
            "slots {} full rigs {} impostors {} faces {} dropped {}; height threshold {:.1} px; {} impostor image sets",
            self.pigs.len(),
            counts.full_rigs,
            counts.impostors,
            counts.faces,
            counts.dropped,
            self.threshold.pixels(),
            self.entity_gpu.impostor_sets()
        );
        report(&mut self.measured);
        Ok(())
    }
}

fn main() -> anyhow::Result<()> {
    let mut stress = Stress::new()?;
    let steps = FRAME_TIMES.into_iter().cycle().skip(1);
    for (frame_index, step) in
        (0..WARMUP + 2 * MEASURED).zip(std::iter::once(TICK_TIME).chain(steps))
    {
        stress.frame(frame_index, step)?;
    }
    stress.report()
}
