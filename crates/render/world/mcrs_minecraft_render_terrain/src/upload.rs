use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::ecs::system::SystemParam;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};

use crate::arenas::{Pending, Placement};
use crate::budget::TerrainBudget;
use crate::stats::FrameCounts;
use crate::terrain::{FrameParams, Terrain, WorldView};
use mcrs_minecraft_render_deferred::Lightmap;
use mcrs_minecraft_render_sprites::{SpriteUpload, Sprites, Staged, Staging};

pub enum Upload {
    Sprites(SpriteUpload),
    Geometry(Placement),
}

impl Upload {
    fn bytes(&self) -> usize {
        match self {
            Self::Sprites(upload) => {
                let texels: usize = upload
                    .atlases
                    .iter()
                    .flat_map(|atlas| &atlas.mips)
                    .map(Vec::len)
                    .sum();
                texels
                    + size_of_val(upload.table.as_slice())
                    + size_of_val(upload.animations.as_slice())
            }
            Self::Geometry(placement) => placement.bytes(),
        }
    }
}

#[derive(Default)]
struct Queue {
    sprites: VecDeque<Upload>,
    entries: VecDeque<Upload>,
    bytes: usize,
}

#[derive(Resource, Clone, Default)]
pub struct Uploads(Arc<Mutex<Queue>>);

impl Uploads {
    pub fn push(&self, upload: Upload) {
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.bytes = queue.bytes.saturating_add(upload.bytes());
        match upload {
            upload @ Upload::Sprites(_) => queue.sprites.push_back(upload),
            upload => queue.entries.push_back(upload),
        }
    }

    pub fn pop(&self) -> Option<Upload> {
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let upload = queue
            .sprites
            .pop_front()
            .or_else(|| queue.entries.pop_front())?;
        queue.bytes = queue.bytes.saturating_sub(upload.bytes());
        Some(upload)
    }

    pub fn waiting(&self) -> usize {
        let queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.sprites.len() + queue.entries.len()
    }

    #[must_use]
    pub fn waiting_bytes(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).bytes
    }
}

pub(crate) fn upload_frame(
    _view: ViewQuery<WorldView>,
    mut uploads: UploadParams,
    frame: FrameParams,
    mut ctx: RenderContext,
) {
    apply_uploads(&mut uploads, ctx.command_encoder());
    frame.counts.terrain_draws.store(0, Ordering::Relaxed);
}

#[derive(SystemParam)]
pub(crate) struct UploadParams<'w> {
    terrain: Option<ResMut<'w, Terrain>>,
    sprites: Option<ResMut<'w, Sprites>>,
    lightmap: Option<Res<'w, Lightmap>>,
    staging: Option<ResMut<'w, Staging>>,
    uploads: Res<'w, Uploads>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    pipeline_cache: Res<'w, PipelineCache>,
    counts: Res<'w, FrameCounts>,
    budget: Res<'w, TerrainBudget>,
}

#[expect(
    clippy::too_many_lines,
    reason = "one loop resumes a half-copied geometry upload"
)]
pub(crate) fn apply_uploads(params: &mut UploadParams, encoder: &mut CommandEncoder) {
    let UploadParams {
        terrain,
        sprites,
        lightmap,
        staging,
        uploads,
        device,
        queue,
        pipeline_cache,
        counts,
        budget,
    } = params;
    let (Some(terrain), Some(sprites), Some(lightmap), Some(staging)) = (
        terrain.as_mut(),
        sprites.as_mut(),
        lightmap.as_deref(),
        staging,
    ) else {
        return;
    };
    let terrain = terrain.as_mut();
    let sprites = sprites.as_mut();
    let Staging { belt, texels } = staging.as_mut();
    texels.reset();
    let mut staged = Staged {
        encoder,
        belt,
        texels,
        device,
    };
    let limit = budget.sprites.upload;
    let deadline = Instant::now().checked_add(budget.upload_time);
    let late = || deadline.is_some_and(|deadline| Instant::now() >= deadline);
    let mut budget = limit;

    while budget > 0 && !late() {
        let mut pending = match terrain.arenas.pending.take() {
            Some(pending) => pending,
            None => match uploads.pop() {
                None => break,
                Some(Upload::Sprites(upload)) => {
                    let _adding = info_span!("upload sprites").entered();
                    let (spent, rebound) = match sprites.update(&upload, device, &mut staged) {
                        Ok(done) => done,
                        Err(error) => {
                            error!("sprite upload dropped: {error}");
                            continue;
                        }
                    };
                    if rebound {
                        terrain.rebuild_draw(sprites, lightmap, device, pipeline_cache);
                    }
                    budget = budget.saturating_sub(spent);
                    continue;
                }
                Some(Upload::Geometry(placement)) => {
                    let grown = terrain.arenas.fit(&placement, device, staged.encoder);
                    if grown.geometry {
                        terrain.rebuild_draw(sprites, lightmap, device, pipeline_cache);
                    }
                    if let Some(cull) = &mut terrain.cull {
                        if grown.groups {
                            let groups = terrain.arenas.group_slots();
                            cull.fit_groups(groups, device, staged.encoder);
                        }
                        if grown.groups || grown.geometry {
                            cull.rebind(&terrain.arenas, device, pipeline_cache);
                        }
                    }
                    Pending {
                        placement,
                        part: 0,
                        done: 0,
                    }
                }
            },
        };
        let parts = pending.placement.parts(&terrain.arenas);
        let copying = info_span!("upload copy").entered();
        while budget > 0
            && let Some(&(words, offset, data)) = parts.get(pending.part)
        {
            if data.is_empty() {
                pending.part += 1;
                pending.done = 0;
                continue;
            }
            let left = data.len() - pending.done;
            let mut take = left.min(budget);
            if take < left {
                take -= take % COPY_BUFFER_ALIGNMENT as usize;
                if take == 0 {
                    break;
                }
            }
            let Some(chunk) = data.get(pending.done..pending.done + take) else {
                break;
            };
            words.stage(offset + pending.done as u64, chunk, &mut staged);
            budget = budget.saturating_sub(take);
            pending.done += take;
            if pending.done == data.len() {
                pending.part += 1;
                pending.done = 0;
            }
            if late() {
                break;
            }
        }
        drop(copying);
        if pending.part < parts.len() {
            terrain.arenas.pending = Some(pending);
            break;
        }
        if let Some(draws) = pending.placement.draws
            && let Err(kind) = terrain.list.set_draws(draws)
        {
            error!(
                ?kind,
                "ignored draw list with duplicate DrawKind; each kind owns one args row"
            );
        }
        let _rebuilding = info_span!("upload rebuild params").entered();
        terrain.rebuild_params(sprites, lightmap, device, pipeline_cache);
    }

    {
        let _finishing = info_span!("upload finish").entered();
        staged.belt.finish();
    }
    counts.upload_bytes.store(
        (limit - budget).try_into().unwrap_or(u32::MAX),
        Ordering::Relaxed,
    );
    let _flushing = info_span!("upload flush params").entered();
    terrain.list.flush(&terrain.frame.params, queue);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites(table_from: u32) -> Upload {
        Upload::Sprites(SpriteUpload {
            atlases: Vec::new(),
            table_from,
            table: Vec::new(),
            animations: Vec::new(),
        })
    }

    #[test]
    fn sprite_uploads_pop_ahead_of_tints_and_geometry_in_fifo_order() {
        let uploads = Uploads::default();
        uploads.push(Upload::Tints {
            origin: [0, 0],
            size: NonZero::new(1).unwrap(),
            data: vec![1, 2, 3, 4],
        });
        uploads.push(Upload::Geometry(Placement::default()));
        uploads.push(sprites(1));
        uploads.push(sprites(2));
        assert_eq!(uploads.waiting(), 4);
        assert!(matches!(
            uploads.pop(),
            Some(Upload::Sprites(SpriteUpload { table_from: 1, .. }))
        ));
        assert!(matches!(
            uploads.pop(),
            Some(Upload::Sprites(SpriteUpload { table_from: 2, .. }))
        ));
        assert!(matches!(uploads.pop(), Some(Upload::Tints { .. })));
        assert!(matches!(uploads.pop(), Some(Upload::Geometry(_))));
        assert_eq!(uploads.waiting(), 0);
        assert!(uploads.pop().is_none());
    }
}
