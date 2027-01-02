use bevy::log::info_span;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;

use mcrs_minecraft_mesh_format::pack::{FACE_WORDS, QUAD_WORDS};
use mcrs_minecraft_mesh_format::{Draw, Group};

use crate::budget::{Budget, FACE_BYTES, MODEL_BYTES};
use mcrs_minecraft_render_frame::RenderPath;
use mcrs_minecraft_render_layout::{SECTION_BYTES, SectionDesc};

use crate::upload::UploadAllowance;
use mcrs_minecraft_render_sprites::{Staged, Words};

pub(crate) struct Grown {
    pub geometry: bool,
    pub groups: bool,
}

pub(crate) struct Arenas {
    pub quads: Words,
    pub vertices: Words,
    pub faces: Words,
    pub groups: Words,
    pub sections: Words,
    pub pending: Option<Pending>,
}

impl Arenas {
    pub fn new(path: RenderPath, budget: &Budget, device: &RenderDevice) -> Self {
        let words = |label, limit: usize| Words::arena(path, label, limit as u64, device);
        let records = match path {
            RenderPath::Full => BufferUsages::STORAGE,
            RenderPath::Minimal => BufferUsages::VERTEX,
        };
        Self {
            quads: words("terrain quads", budget.quads * QUAD_WORDS * 4),
            vertices: words("terrain vertices", budget.models * MODEL_BYTES),
            faces: words("terrain faces", budget.faces * FACE_BYTES),
            groups: Words::record_arena(
                "terrain groups",
                (budget.groups * size_of::<Group>()) as u64,
                records,
                device,
            ),
            sections: Words::new(
                path,
                "terrain sections",
                budget.sections as u64 * SECTION_BYTES,
                device,
            ),
            pending: None,
        }
    }

    pub fn group_slots(&self) -> usize {
        self.groups.bytes() as usize / size_of::<Group>()
    }

    pub fn fit(
        &mut self,
        placement: &Placement,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
    ) -> Grown {
        fn end<T>((offset, data): &(u64, Vec<T>)) -> u64 {
            offset + size_of_val(&data[..]) as u64
        }
        let quads = self.quads.fit(end(&placement.quads), device, encoder);
        let vertices = self.vertices.fit(end(&placement.vertices), device, encoder);
        let faces = self.faces.fit(end(&placement.faces), device, encoder);
        let groups_end = placement
            .groups
            .iter()
            .map(|(offset, records)| offset + size_of_val(&records[..]) as u64)
            .max()
            .unwrap_or(0);
        Grown {
            geometry: quads | vertices | faces,
            groups: self.groups.fit(groups_end, device, encoder),
        }
    }
}

#[derive(Default)]
pub struct Placement {
    pub quads: (u64, Vec<[u32; QUAD_WORDS]>),
    pub vertices: (u64, Vec<u32>),
    pub faces: (u64, Vec<[u32; FACE_WORDS]>),
    pub sections: (u64, Vec<SectionDesc>),
    pub groups: Vec<(u64, Vec<Group>)>,
    pub draws: Option<Vec<Draw>>,
}

pub(crate) struct Pending {
    pub placement: Placement,
    part: usize,
    done: usize,
}

impl Pending {
    pub(crate) const fn new(placement: Placement) -> Self {
        Self {
            placement,
            part: 0,
            done: 0,
        }
    }

    pub(crate) fn copy(
        &mut self,
        arenas: &Arenas,
        allowance: &mut UploadAllowance,
        staged: &mut Staged,
    ) -> bool {
        let _copying = info_span!("upload copy").entered();
        let parts = self.placement.parts(arenas);
        while allowance.bytes > 0
            && let Some(&(words, offset, data)) = parts.get(self.part)
        {
            if data.is_empty() {
                self.part += 1;
                self.done = 0;
                continue;
            }
            let left = data.len() - self.done;
            let mut take = left.min(allowance.bytes);
            if take < left {
                take -= take % COPY_BUFFER_ALIGNMENT as usize;
                if take == 0 {
                    break;
                }
            }
            let Some(chunk) = data.get(self.done..self.done + take) else {
                break;
            };
            words.stage(offset + self.done as u64, chunk, staged);
            allowance.spend(take);
            self.done += take;
            if self.done == data.len() {
                self.part += 1;
                self.done = 0;
            }
            if allowance.is_late() {
                break;
            }
        }
        self.part >= parts.len()
    }
}

impl Placement {
    pub(crate) fn bytes(&self) -> usize {
        let groups: usize = self
            .groups
            .iter()
            .map(|(_, records)| size_of_val(records.as_slice()))
            .sum();
        size_of_val(self.quads.1.as_slice())
            + size_of_val(self.vertices.1.as_slice())
            + size_of_val(self.faces.1.as_slice())
            + size_of_val(self.sections.1.as_slice())
            + groups
    }

    pub(crate) fn parts<'a>(&'a self, arenas: &'a Arenas) -> Vec<(&'a Words, u64, &'a [u8])> {
        let mut parts = vec![
            (
                &arenas.quads,
                self.quads.0,
                bytemuck::cast_slice(&self.quads.1),
            ),
            (
                &arenas.vertices,
                self.vertices.0,
                bytemuck::cast_slice(&self.vertices.1),
            ),
            (
                &arenas.faces,
                self.faces.0,
                bytemuck::cast_slice(&self.faces.1),
            ),
            (
                &arenas.sections,
                self.sections.0,
                bytemuck::cast_slice(&self.sections.1),
            ),
        ];
        parts.extend(self.groups.iter().map(|(offset, records)| {
            (
                &arenas.groups,
                *offset,
                bytemuck::cast_slice::<_, u8>(records),
            )
        }));
        parts
    }
}
