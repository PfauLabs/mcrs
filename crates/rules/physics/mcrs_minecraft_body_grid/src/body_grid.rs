use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use rustc_hash::FxHashMap;

use crate::GridTile;
use crate::TileBodies;
use crate::TileRows;
use crate::grid_tile::IDLE_TICKS;
use crate::tile_bodies::BUCKETS;
use crate::tile_bodies::NO_BODIES;
use crate::tile_bodies::bucket_xz;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_shape::Aabb;

pub const STALE_ROW_MARGIN: f64 = 4.0;

#[cfg(feature = "bevy")]
#[derive(bevy_ecs::message::Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyGridRequest;

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct BodyGrid {
    index: FxHashMap<TileKey, usize>,
    tiles: Vec<GridTile>,
    reach: f32,
}

impl BodyGrid {
    #[must_use]
    pub fn tile(&self, tile: TileKey) -> &TileBodies {
        (self.index.get(&tile))
            .and_then(|&index| self.tiles.get(index))
            .map_or(&NO_BODIES, |tile| &tile.bodies)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn stage(&self, part: &mut TileRows, row: GridRow) {
        let key = TileKey::at(row.position);
        part.push(row, self.index.get(&key).copied());
    }

    pub fn rebuild(
        &mut self,
        parts: &mut [TileRows],
        sort_parts: impl FnOnce(&mut [TileRows]),
        fill_tiles: impl FnOnce(&mut [GridTile], &[TileRows]),
    ) {
        self.add_missed(parts);
        sort_parts(parts);
        fill_tiles(&mut self.tiles, parts);
        parts.iter_mut().for_each(TileRows::clear);
        self.evict();
        self.reach = (self.tiles.iter()).fold(0.0, |reach, tile| reach.max(tile.reach));
    }

    fn add_missed(&mut self, parts: &mut [TileRows]) {
        let Self { index, tiles, .. } = self;
        for part in parts {
            part.resolve_missed(|key| {
                let id = *index.entry(key).or_insert(tiles.len());
                if id == tiles.len() {
                    tiles.push(GridTile::new(key, id));
                }
                id
            });
        }
    }

    pub fn rows_in(&self, bounds: Aabb, mut each: impl FnMut(&GridRow)) {
        let reach = f64::from(self.reach);
        let low = bounds.min - DVec3::new(reach, 0.0, reach);
        let high = bounds.max + DVec3::new(reach, 0.0, reach);
        let (first, last) = (TileKey::at(low), TileKey::at(high));
        for tile_z in first.z..=last.z {
            for tile_x in first.x..=last.x {
                let tile = TileKey::new(tile_x, 0, tile_z);
                let bodies = self.tile(tile);
                let [x0, z0] = bucket_xz(tile, low);
                let [x1, z1] = bucket_xz(tile, high);
                for z in z0..=z1 {
                    bodies
                        .cells(z * BUCKETS + x0, z * BUCKETS + x1)
                        .iter()
                        .filter(|row| row.bounds().intersects(&bounds))
                        .for_each(&mut each);
                }
            }
        }
    }

    fn evict(&mut self) {
        if self.tiles.iter().all(|tile| tile.idle < IDLE_TICKS) {
            return;
        }
        self.tiles.retain(|tile| tile.idle < IDLE_TICKS);
        self.index.clear();
        for (id, tile) in self.tiles.iter_mut().enumerate() {
            tile.id = id;
            self.index.insert(tile.key, id);
        }
    }
}

impl BodyView for BodyGrid {
    fn colliders(&self, _query: Aabb, _mover: EntityUuid, _out: &mut Vec<EntityCollider>) {}

    fn neighbours(&self, of: &GridRow, out: &mut Vec<GridRow>) {
        self.rows_in(of.bounds(), |row| out.push(*row));
    }

    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        self.rows_in(query, |row| {
            if row.key != except && !row.flags.contains(GridFlags::SPECTATOR) {
                out.push(row.bounds());
            }
        });
    }
}
