use bevy::prelude::*;
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice};
use bevy::render::view::ViewDepthStencilTexture;
use wgpu::RenderPassTimestampWrites;

use crate::attachment::{attachment, depth_view};
use crate::gbuffer_bindings::{GbufferEntries, PresentEntries};
use crate::transparency_targets::TransparencyTargets;
use mcrs_minecraft_render_format::{GBUFFER_FORMATS, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::uniform_buffer;
use mcrs_minecraft_render_layout::RECONSTRUCTION_SIZE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorLoad {
    Clear,
    Keep,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeferredFrameSystems;

#[derive(Resource)]
pub struct DeferredFrame {
    pub targets: [TextureView; 3],
    pub world: TextureView,
    pub present: BindGroup,
    pub(crate) lighting: Buffer,
    nearest: Sampler,
    pub bind_group: BindGroup,
    pub transparency: Option<TransparencyTargets>,
    size: UVec2,
    depth: TextureId,
}

impl DeferredFrame {
    pub fn new(
        depth: &ViewDepthStencilTexture,
        device: &RenderDevice,
        cache: &PipelineCache,
    ) -> Self {
        let size = size_of(depth);
        let targets = targets(size, device);
        let world = world_image(size, device);
        let present = present_bind_group(&world, device, cache);
        let lighting = uniform_buffer("deferred lighting", RECONSTRUCTION_SIZE, device);
        let nearest = nearest_sampler(device);
        let bind_group = bind_group(&targets, &lighting, &nearest, depth, device, cache);
        Self {
            targets,
            world,
            present,
            lighting,
            nearest,
            bind_group,
            transparency: None,
            size,
            depth: depth.texture().id(),
        }
    }

    pub fn fit(
        &mut self,
        depth: &ViewDepthStencilTexture,
        improved: bool,
        device: &RenderDevice,
        cache: &PipelineCache,
    ) {
        let size = size_of(depth);
        let rebuilt = size != self.size;
        if rebuilt {
            self.targets = targets(size, device);
            self.world = world_image(size, device);
            self.present = present_bind_group(&self.world, device, cache);
            self.size = size;
        }
        let rebound = rebuilt || self.depth != depth.texture().id();
        if rebound {
            self.depth = depth.texture().id();
            self.bind_group = bind_group(
                &self.targets,
                &self.lighting,
                &self.nearest,
                depth,
                device,
                cache,
            );
        }
        if !improved {
            self.transparency = None;
            return;
        }
        if rebound || self.transparency.is_none() {
            self.transparency = Some(TransparencyTargets::new(
                &self.targets,
                &self.lighting,
                &self.nearest,
                depth,
                device,
                cache,
            ));
        }
    }

    pub fn gbuffer_pass<'a>(
        &self,
        ctx: &'a mut RenderContext,
        label: &'static str,
        depth: &ViewDepthStencilTexture,
        color: ColorLoad,
        timestamp_writes: Option<RenderPassTimestampWrites<'_>>,
    ) -> TrackedRenderPass<'a> {
        let color_attachments = self.targets.each_ref().map(|view| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: match color {
                        ColorLoad::Clear => LoadOp::Clear(default()),
                        ColorLoad::Keep => LoadOp::Load,
                    },
                    store: StoreOp::Store,
                },
            })
        });
        ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(label),
            color_attachments: &color_attachments,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: depth.attachment.depth_stencil_views().attachment_view(),
                depth_ops: Some(Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    #[must_use]
    pub fn gbuffer_layout() -> BindGroupLayoutDescriptor {
        GbufferEntries::layout()
    }

    #[must_use]
    pub fn present_layout() -> BindGroupLayoutDescriptor {
        PresentEntries::layout()
    }
}

fn world_image(size: UVec2, device: &RenderDevice) -> TextureView {
    attachment("world image", size, WORLD_IMAGE_FORMAT, device).create_view(&default())
}

fn present_bind_group(
    world: &TextureView,
    device: &RenderDevice,
    cache: &PipelineCache,
) -> BindGroup {
    device.create_bind_group(
        "present",
        &cache.get_bind_group_layout(&PresentEntries::layout()),
        &PresentEntries { world }.entries(),
    )
}

fn size_of(depth: &ViewDepthStencilTexture) -> UVec2 {
    UVec2::new(depth.texture().width(), depth.texture().height())
}

fn targets(size: UVec2, device: &RenderDevice) -> [TextureView; 3] {
    GBUFFER_FORMATS
        .map(|format| attachment("gbuffer", size, format, device).create_view(&default()))
}

pub fn nearest_sampler(device: &RenderDevice) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        label: Some("depth"),
        ..SamplerDescriptor::default()
    })
}

fn bind_group(
    targets: &[TextureView; 3],
    lighting: &Buffer,
    nearest: &Sampler,
    depth: &ViewDepthStencilTexture,
    device: &RenderDevice,
    cache: &PipelineCache,
) -> BindGroup {
    let [albedo_ao, normal_motion, light] = targets;
    let depth_view = depth_view(depth.texture());
    device.create_bind_group(
        "deferred gbuffer",
        &cache.get_bind_group_layout(&GbufferEntries::layout()),
        &GbufferEntries {
            albedo_ao,
            normal_motion,
            light,
            depth: &depth_view,
            reconstruction: lighting,
            nearest,
        }
        .entries(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gbuffer_fits_the_attachment_budget() {
        let bytes: u32 = GBUFFER_FORMATS
            .iter()
            .map(|format| {
                format
                    .target_pixel_byte_cost()
                    .expect("colour formats have a cost")
            })
            .sum();
        assert!(bytes <= WgpuLimits::default().max_color_attachment_bytes_per_sample);
    }
}
