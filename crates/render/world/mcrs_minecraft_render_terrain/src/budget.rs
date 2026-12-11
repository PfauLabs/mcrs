use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;

use mcrs_minecraft_render_sprites::SpriteBudget;

pub const QUAD_BYTES: usize = mcrs_minecraft_mesh_format::pack::QUAD_WORDS * 4;
pub const MODEL_BYTES: usize = 4 * 3 * 4;
pub const FACE_BYTES: usize = mcrs_minecraft_mesh_format::pack::FACE_WORDS * 4;
pub(crate) const VISIBLE_BYTES: usize = 8;

pub struct Budget {
    pub quads: usize,
    pub models: usize,
    pub faces: usize,
    pub groups: usize,
    pub sections: usize,
    pub upload_time: Duration,
    pub sprites: SpriteBudget,
}

#[derive(Resource, Deref)]
pub(crate) struct TerrainBudget(pub(crate) Arc<Budget>);
