use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_entity_key::TileKey;

use crate::TileBodies;
use crate::TileRows;

pub(crate) const IDLE_TICKS: u16 = 600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridTile {
    pub(crate) key: TileKey,
    pub(crate) id: usize,
    pub(crate) staged: Vec<GridRow>,
    pub(crate) bodies: TileBodies,
    pub(crate) reach: f32,
    pub(crate) idle: u16,
}

impl GridTile {
    pub(crate) fn new(key: TileKey, id: usize) -> Self {
        Self {
            key,
            id,
            ..Self::default()
        }
    }

    pub fn fill(&mut self, parts: &[TileRows]) {
        self.staged.clear();
        for part in parts {
            self.staged.extend_from_slice(part.rows_of(self.id));
        }
        if self.staged.is_empty() {
            self.idle = self.idle.saturating_add(1);
            self.bodies.clear();
            self.reach = 0.0;
        } else {
            self.idle = 0;
            self.reach = self.bodies.fill(self.key, &self.staged);
        }
    }
}
