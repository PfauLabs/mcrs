use wgpu::{BindGroup, BindGroupEntry, BindGroupLayout, BindingResource, Device};

use crate::gpu_buffers::{FrameBuffers, SlotBuffers, StaticBuffers};
use crate::gpu_layouts::{ARGS, CULL, DRAW, EXPAND, Layouts, POSE, PREPARE, SCATTER, Slot};
use crate::impostor_atlas::ImpostorAtlas;

pub(crate) struct Binds {
    pub(crate) scatter: BindGroup,
    pub(crate) cull: BindGroup,
    pub(crate) pose: BindGroup,
    pub(crate) expand: BindGroup,
    pub(crate) prepare: BindGroup,
    pub(crate) args: BindGroup,
    pub(crate) draw: BindGroup,
    pub(crate) impostor: BindGroup,
}

impl Binds {
    pub(crate) fn new(
        device: &Device,
        layouts: &Layouts,
        s: &SlotBuffers,
        st: &StaticBuffers,
        f: &FrameBuffers,
        atlas: &ImpostorAtlas,
        hiz: &wgpu::TextureView,
    ) -> Self {
        let buffers: [(u32, BindingResource<'_>); 22] = [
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
        ];
        let bind = |label: &str, layout: &BindGroupLayout, bindings: &[(u32, Slot)]| {
            let entries: Vec<BindGroupEntry<'_>> = bindings
                .iter()
                .filter_map(|&(binding, slot)| {
                    let resource = match slot {
                        Slot::Pyramid => BindingResource::TextureView(hiz),
                        _ => buffers.iter().find(|(at, _)| *at == binding)?.1.clone(),
                    };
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
            pose: bind("entity pose", &layouts.pose, &POSE),
            expand: bind("entity expand", &layouts.expand, &EXPAND),
            prepare: bind("entity impostor prepare", &layouts.prepare, &PREPARE),
            args: bind("entity args", &layouts.args, &ARGS),
            draw: bind("entity draw", &layouts.draw, &DRAW),
            impostor: bind(
                "entity impostor",
                &layouts.impostor,
                &[(0, Slot::Frame), (24, Slot::Storage { read_only: true })],
            ),
        }
    }
}
