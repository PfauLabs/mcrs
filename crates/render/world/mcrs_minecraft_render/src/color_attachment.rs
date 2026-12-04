use bevy::render::render_resource::{
    LoadOp, Operations, RenderPassColorAttachment, StoreOp, TextureView,
};

pub(crate) fn color_attachment(
    view: &TextureView,
    load: LoadOp<wgpu::Color>,
) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load,
            store: StoreOp::Store,
        },
    }
}

pub(crate) fn loaded(view: &TextureView) -> RenderPassColorAttachment<'_> {
    color_attachment(view, LoadOp::Load)
}
