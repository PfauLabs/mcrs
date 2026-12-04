use wgpu::{BindGroup, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, Device};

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
        let buffers: [(u32, &Buffer); 22] = [
            (0, &f.uniform),
            (1, &s.ticks),
            (3, &s.tick_of_record),
            (4, &s.culls),
            (5, &s.states),
            (6, &s.inputs),
            (8, &st.models),
            (9, &st.bones),
            (10, &st.cuboids),
            (11, &f.visible),
            (12, &f.bone_matrices),
            (13, &f.instances),
            (14, &f.faces),
            (15, &f.counters),
            (16, &f.indirect),
            (17, &f.scatter),
            (19, &st.variants),
            (20, &st.cutout),
            (21, &f.impostors),
            (22, &atlas.pairs),
            (24, &f.impostor_draws),
            (25, &atlas.covers),
        ];
        let bind = |label: &str, layout: &BindGroupLayout, bindings: &[(u32, Slot)]| {
            let entries: Vec<BindGroupEntry<'_>> = bindings
                .iter()
                .filter_map(|&(binding, slot)| {
                    let resource = match slot {
                        Slot::Pyramid => BindingResource::TextureView(hiz),
                        _ => buffers
                            .iter()
                            .find(|(at, _)| *at == binding)?
                            .1
                            .as_entire_binding(),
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
