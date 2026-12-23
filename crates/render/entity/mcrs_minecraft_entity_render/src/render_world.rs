use std::collections::HashMap;

use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::prelude::*;
use bevy::render::MainWorld;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::ViewDepthStencilTexture;
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_render_deferred::{DeferredFrame, Hiz, Lightmap, PyramidLevels};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, GBUFFER_FORMATS};
use mcrs_minecraft_render_frame::{PassSlot, PassTimestamps, TerrainShade, WorldFrameView};

use mcrs_minecraft_entity_gpu::{
    DrawTargets, EntityGpu, FULL_RIG_CAP, FigureTargets, FrameUniform, HeightThreshold,
    PassQueries, fitting_capacities, slots_fit, tables_fit,
};
use mcrs_minecraft_entity_library::EntityLibrary;
use mcrs_minecraft_entity_view::{
    EntityAssets, EntityClock, FigureFrame, FigureView, SCATTER_FRESH, SkinSlots, SkinUpload,
    SlotArena, SlotUpload,
};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FigureSurface(pub FigureTargets);

#[derive(bevy::ecs::system::SystemParam)]
pub struct FigureDraw<'w> {
    state: Res<'w, EntityRenderState>,
}

impl FigureDraw<'_> {
    pub fn encode(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.state.figure.is_none() {
            return;
        }
        if let Some(gpu) = &self.state.gpu {
            gpu.encode_figure_draw(pass);
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct EntityRenderState {
    generation: Option<u32>,
    library: Option<EntityLibrary>,
    gpu: Option<EntityGpu>,
    unfit: bool,
    pending: SlotUpload,
    pending_skins: Vec<SkinUpload>,
    clock: EntityClock,
    threshold: HeightThreshold,
    figure: Option<FigureFrame>,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the queued uploads move to the render state on each frame, and the full resend and the library clone happen only after an asset reload"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(10))]
pub(crate) fn extract_entities(mut main: ResMut<MainWorld>, mut state: ResMut<EntityRenderState>) {
    if let Some(clock) = main.get_resource::<EntityClock>()
        && state.clock != *clock
    {
        state.clock = *clock;
    }
    let figure = main
        .get_resource::<FigureView>()
        .and_then(|figure| figure.0);
    if state.figure != figure {
        state.figure = figure;
    }
    if let Some(assets) = main.get_resource::<EntityAssets>()
        && state.generation != Some(assets.generation)
    {
        state.generation = Some(assets.generation);
        state.library = Some(assets.library.clone());
        state.pending_skins.clear();
    }
    if let Some(mut skins) = main.get_resource_mut::<SkinSlots>() {
        let uploads = skins.take_uploads();
        state.pending_skins.extend(uploads);
    }
    let Some(mut arena) = main.get_resource_mut::<SlotArena>() else {
        return;
    };
    if state.library.is_some() {
        arena.resend(state.clock.tick);
    }
    let upload = arena.take_upload();
    merge(&mut state.pending, upload);
}

fn merge(pending: &mut SlotUpload, next: SlotUpload) {
    if pending.ticks.is_empty()
        && pending.culls.is_empty()
        && pending.states.is_empty()
        && pending.inputs.is_empty()
    {
        *pending = next;
        return;
    }
    pending.slot_capacity = next.slot_capacity;
    pending.slot_count = next.slot_count;
    let mut at: HashMap<u32, usize> = pending
        .ticks
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.slot, index))
        .collect();
    for entry in next.ticks {
        if let Some(held) = at
            .get(&entry.slot)
            .and_then(|index| pending.ticks.get_mut(*index))
        {
            let fresh = held.tick & SCATTER_FRESH;
            *held = entry;
            held.tick |= fresh;
        } else {
            at.insert(entry.slot, pending.ticks.len());
            pending.ticks.push(entry);
        }
    }
    pending.culls.extend(next.culls);
    pending.states.extend(next.states);
    if pending.input_values != next.input_values {
        pending.input_values = next.input_values;
        pending.inputs.clear();
    }
    pending.inputs.extend(next.inputs);
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the GPU objects are built only when the entity library loads or the figure targets change"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(70))]
pub(crate) fn prepare_entities(
    mut state: ResMut<EntityRenderState>,
    lightmap: Option<Res<Lightmap>>,
    figure_surface: Option<Res<FigureSurface>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(lightmap) = lightmap else {
        return;
    };
    if let Some(library) = state.library.take() {
        let limits = device.limits();
        let capacities = fitting_capacities(&library, FULL_RIG_CAP, &limits);
        let slots = state.pending.slot_capacity.max(1024);
        let unfit = !tables_fit(&library, &limits)
            || !slots_fit(&library, slots, &limits)
            || capacities.is_none();
        if state.unfit != unfit {
            state.unfit = unfit;
        }
        let Some(capacities) = capacities.filter(|_| !unfit) else {
            warn!(
                models = library.models.len(),
                bones = library.bones.len(),
                variants = library.variants.len(),
                input_values = library.input_values(),
                slots,
                "the entity buffers exceed the uniform or storage limits of this device: entities are not drawn"
            );
            state.gpu = None;
            std::mem::take(&mut state.pending);
            state.pending_skins.clear();
            return;
        };
        state.gpu = Some(EntityGpu::new(
            device.wgpu_device(),
            &library,
            capacities,
            slots,
            DrawTargets {
                colors: GBUFFER_FORMATS,
                depth: CORE_3D_DEPTH_FORMAT,
                depth_compare: DEPTH_COMPARE,
            },
            &queue,
        ));
        info!(
            definitions = library.definitions.len(),
            models = library.models.len(),
            textures = library.variants.len(),
            "entity passes ready"
        );
        for diagnostic in &library.diagnostics {
            warn!("{diagnostic}");
        }
    }
    let state = &mut *state;
    for skin in state.pending_skins.drain(..) {
        if let Some(gpu) = &state.gpu {
            gpu.write_texels(&queue, skin.variant, skin.image.rgba());
        }
    }
    if let (Some(surface), Some(gpu)) = (figure_surface, state.gpu.as_mut()) {
        gpu.prepare_figure(
            device.wgpu_device(),
            surface.0,
            &lightmap.view,
            &lightmap.sampler,
        );
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct EntityFrameParams<'w> {
    frame: Option<Res<'w, DeferredFrame>>,
    levels: Option<Res<'w, PyramidLevels>>,
    hiz: Option<Res<'w, Hiz>>,
    view: Option<Res<'w, WorldFrameView>>,
    shade: Option<Res<'w, TerrainShade>>,
    timestamps: Res<'w, PassTimestamps>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
}

pub(crate) fn draw_entities(
    depth: ViewQuery<&ViewDepthStencilTexture>,
    mut state: ResMut<EntityRenderState>,
    params: EntityFrameParams,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(levels), Some(WorldFrameView(view))) = (
        params.frame.as_deref(),
        params.levels.as_deref(),
        params.view.as_deref(),
    ) else {
        return;
    };
    let depth = depth.into_inner();
    let pending = std::mem::take(&mut state.pending);
    let clock = state.clock;
    let mut threshold = state.threshold;
    let Some(gpu) = state.gpu.as_mut() else {
        if !state.unfit {
            state.pending = pending;
        }
        return;
    };
    if !gpu.can_hold_slots(params.device.wgpu_device(), pending.slot_capacity) {
        warn!(
            slots = pending.slot_capacity,
            "the entity slot buffers exceed the storage limits of this device: entities are not drawn"
        );
        state.gpu = None;
        state.unfit = true;
        return;
    }
    let taken = gpu.take_counts();
    for error in &taken.failures {
        warn!("{error}");
    }
    if let Some(counts) = taken.counts {
        threshold.update(counts.wanted_full_rigs(), gpu.capacities().full_rigs);
    }
    let encoder = ctx.command_encoder();
    gpu.upload(
        params.device.wgpu_device(),
        &params.queue,
        encoder,
        pending.records(),
    );
    let light = params
        .shade
        .map_or_else(CardinalLight::default, |shade| shade.0);
    let mut uniform = FrameUniform::new(view, clock.tick, clock.partial_tick, light);
    uniform.hiz_levels = levels.0;
    uniform.height_threshold = threshold.pixels();
    gpu.write_frame(&params.queue, &uniform, pending.slot_count);
    let queries = params
        .timestamps
        .queries
        .as_ref()
        .map(|(set, first)| PassQueries {
            set,
            first: first + 2 * PassSlot::EntityScatter as u32,
        });
    gpu.encode_compute(encoder, queries, params.hiz.as_deref().map(Hiz::pyramid));
    let color_attachments = frame.targets.each_ref().map(|target| {
        Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("entity gbuffer"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth.attachment.depth_stencil_views().attachment_view(),
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: params.timestamps.render(PassSlot::EntityGbuffer),
        occlusion_query_set: None,
        multiview_mask: None,
    });
    gpu.encode_draw(&mut pass);
    drop(pass);
    if state.threshold != threshold {
        state.threshold = threshold;
    }
}

pub(crate) fn figure_requested(state: Res<EntityRenderState>) -> bool {
    state.figure.is_some()
}

pub(crate) fn run_figure_view(
    state: Res<EntityRenderState>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
) {
    let (Some(figure), Some(gpu)) = (state.figure, state.gpu.as_ref()) else {
        return;
    };
    let clock = state.clock;
    gpu.write_figure_frame(
        &queue,
        figure.clip_from_figure,
        figure.lights,
        clock.tick,
        clock.partial_tick,
    );
    gpu.encode_figure_compute(ctx.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_entity_library::{ScatterEntry, TickRecord};

    fn entry(slot: u32, tick: u32, x: i32) -> ScatterEntry {
        ScatterEntry {
            slot,
            tick,
            record: TickRecord {
                block: [x, 0, 0],
                ..TickRecord::default()
            },
        }
    }

    #[test]
    fn a_lagging_upload_keeps_the_last_tick_record_of_a_slot_and_its_fresh_bit() {
        let mut pending = SlotUpload {
            ticks: vec![entry(3, 5 | SCATTER_FRESH, 1)],
            ..SlotUpload::default()
        };
        let next = SlotUpload {
            slot_capacity: 64,
            slot_count: 5,
            ticks: vec![entry(3, 6, 2), entry(4, 6, 7)],
            ..SlotUpload::default()
        };
        merge(&mut pending, next);
        assert_eq!(
            pending.ticks,
            vec![entry(3, 6 | SCATTER_FRESH, 2), entry(4, 6, 7)]
        );
        assert_eq!((pending.slot_capacity, pending.slot_count), (64, 5));
    }
}
