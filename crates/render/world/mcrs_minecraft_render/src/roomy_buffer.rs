use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::{RenderDevice, RenderQueue};

pub(crate) fn write_roomy(
    slot: &mut Option<Buffer>,
    label: &str,
    usage: BufferUsages,
    bytes: &[u8],
    device: &RenderDevice,
    queue: &RenderQueue,
) -> bool {
    let len = bytes.len() as u64;
    let is_reallocated = slot.as_ref().is_none_or(|buffer| buffer.size() < len);
    if is_reallocated {
        *slot = Some(device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: (len * 2).next_power_of_two(),
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    if let Some(buffer) = slot {
        queue.write_buffer(buffer, 0, bytes);
    }
    is_reallocated
}
