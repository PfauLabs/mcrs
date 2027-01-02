use mcrs_minecraft_mesh_format::pass::Pass;

use crate::quad_sink::Sink;
use mcrs_minecraft_mesh_format::pack::FACE_NONE;

const FACE_GROUPS: usize = FACE_NONE as usize + 1;

pub(crate) const UNGROUPED: usize = FACE_GROUPS - 1;

type FaceGroups = [Vec<u32>; FACE_GROUPS];

#[derive(Default)]
pub(crate) struct ModelGroups {
    solid: FaceGroups,
    cutout: FaceGroups,
    translucent: FaceGroups,
}

impl ModelGroups {
    pub(crate) fn clear(&mut self) {
        for groups in [&mut self.solid, &mut self.cutout, &mut self.translucent] {
            groups.iter_mut().for_each(Vec::clear);
        }
    }

    const fn of(&self, pass: Pass) -> &FaceGroups {
        match pass {
            Pass::Solid => &self.solid,
            Pass::Cutout => &self.cutout,
            Pass::Translucent => &self.translucent,
        }
    }

    pub(crate) const fn of_mut(&mut self, pass: Pass) -> &mut FaceGroups {
        match pass {
            Pass::Solid => &mut self.solid,
            Pass::Cutout => &mut self.cutout,
            Pass::Translucent => &mut self.translucent,
        }
    }

    pub(crate) fn emit(&self, sink: &mut Sink) {
        for pass in Pass::ALL {
            for (group, verts) in self.of(pass).iter().enumerate() {
                sink.model(pass, group as u64, verts);
            }
        }
    }
}
