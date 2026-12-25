use std::num::NonZero;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_voxel::ColumnPos;

use crate::tint::{self, BiomeTints};
use mcrs_minecraft_render_sprites::tint_texel;
use mcrs_minecraft_render_terrain::{Upload, Uploads};

#[derive(Resource)]
pub struct ColumnTints {
    to_tint: Vec<ColumnPos>,
    tinting: Vec<([u32; 2], Task<Vec<u8>>)>,
    size: [NonZero<u32>; 2],
}

const TINT_SQUARE: NonZero<u32> = NonZero::new(SECTION_SIZE as u32).unwrap();

impl ColumnTints {
    pub fn new(size: [NonZero<u32>; 2]) -> Self {
        Self {
            to_tint: Vec::new(),
            tinting: Vec::new(),
            size,
        }
    }

    #[must_use]
    pub(crate) fn idle(&self) -> bool {
        self.to_tint.is_empty() && self.tinting.is_empty()
    }

    pub(crate) fn owe(&mut self, pos: ColumnPos) {
        if !self.to_tint.contains(&pos) {
            self.to_tint.push(pos);
        }
    }

    pub(crate) fn owe_all(&mut self, columns: impl IntoIterator<Item = ColumnPos>) {
        self.to_tint.clear();
        self.to_tint.extend(columns);
    }

    pub(crate) fn forget(&mut self, pos: ColumnPos) {
        self.to_tint.retain(|queued| *queued != pos);
    }

    pub(crate) fn clear(&mut self) {
        self.to_tint.clear();
        self.tinting.clear();
    }

    pub(crate) fn upload_ready(&mut self, uploads: &Uploads) {
        self.tinting
            .retain_mut(|(origin, task)| match check_ready(task) {
                Some(data) => {
                    uploads.push(Upload::Tints {
                        origin: *origin,
                        size: TINT_SQUARE,
                        data,
                    });
                    false
                }
                None => true,
            });
    }

    pub(crate) fn start_tinting(&mut self, palette: &BiomeTints, store: &ColumnStore) {
        let pool = AsyncComputeTaskPool::get();
        for pos in std::mem::take(&mut self.to_tint) {
            let corner = self.corner(pos);
            let world = store.around(pos);
            let palette = palette.clone();
            self.tinting.retain(|(older, _)| *older != corner);
            self.tinting.push((
                corner,
                pool.spawn(async move { tint::tint_column(&world, &palette, pos) }),
            ));
        }
    }

    pub(crate) fn corner(&self, pos: ColumnPos) -> [u32; 2] {
        let [size_x, size_z] = self.size;
        [
            tint_texel(pos.x * SECTION_SIZE as i32, size_x),
            tint_texel(pos.z * SECTION_SIZE as i32, size_z),
        ]
    }
}
