use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_client_column::Column;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

const COLUMN_AREA: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoofSurface {
    pub y: i32,
    pub top: f32,
    pub biome_id: Option<u16>,
}

type Tile = [Option<RoofSurface>; COLUMN_AREA];

#[derive(Resource, Debug)]
pub struct Roofs {
    tiles: HashMap<ColumnPos, Tile>,
    filled_sections: HashSet<SectionPos>,
    sky_light: bool,
}

impl Default for Roofs {
    fn default() -> Self {
        Self {
            tiles: HashMap::new(),
            filled_sections: HashSet::new(),
            sky_light: true,
        }
    }
}

impl Roofs {
    #[must_use]
    pub fn surface_at(&self, x: i32, z: i32) -> Option<RoofSurface> {
        let pos = ColumnPos::new(x >> 4, z >> 4);
        let idx = (((z & 15) as usize) << 4) | ((x & 15) as usize);
        *self.tiles.get(&pos)?.get(idx)?
    }

    #[must_use]
    pub fn surface_y(&self, x: i32, z: i32) -> Option<i32> {
        self.surface_at(x, z).map(|surface| surface.y)
    }

    #[must_use]
    pub fn is_sheltered(&self, pos: DVec3) -> bool {
        if !pos.is_finite() {
            return false;
        }
        let x = pos.x.floor() as i32;
        let z = pos.z.floor() as i32;
        self.surface_at(x, z)
            .is_some_and(|surface| f64::from(surface.top) > pos.y)
    }

    #[must_use]
    pub fn sky_light(&self) -> bool {
        self.sky_light
    }

    pub fn set_sky_light(&mut self, sky_light: bool) {
        self.sky_light = sky_light;
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
        self.filled_sections.clear();
    }

    pub fn remove_column(&mut self, pos: ColumnPos) {
        self.tiles.remove(&pos);
        self.filled_sections
            .retain(|section| section.x != pos.x || section.z != pos.z);
    }

    pub fn mark_filled_section(&mut self, section: SectionPos) {
        self.filled_sections.insert(section);
    }

    pub fn scan_column(&mut self, pos: ColumnPos, column: &Column, blocks: &BlockDefinitions) {
        let tile = scan_tile(pos, column, blocks, &self.filled_sections);
        self.tiles.insert(pos, tile);
    }

    pub fn update_block(&mut self, at: BlockPos, column: &Column, blocks: &BlockDefinitions) {
        let col_pos = ColumnPos::from(at);
        let Some(tile) = self.tiles.get_mut(&col_pos) else {
            self.scan_column(col_pos, column, blocks);
            return;
        };
        let lx = (at.x & 15) as u8;
        let lz = (at.z & 15) as u8;
        let idx = (usize::from(lz) << 4) | usize::from(lx);
        if let Some(slot) = tile.get_mut(idx) {
            *slot = scan_cell(col_pos, lx, lz, column, blocks, &self.filled_sections);
        }
    }

    pub fn retain_around(&mut self, center_x: i32, center_z: i32, radius_chunks: u32) {
        self.tiles.retain(|pos, _| {
            pos.x.abs_diff(center_x) <= radius_chunks && pos.z.abs_diff(center_z) <= radius_chunks
        });
    }

    #[must_use]
    pub fn has_column(&self, pos: ColumnPos) -> bool {
        self.tiles.contains_key(&pos)
    }
}

#[must_use]
pub fn is_rain_blocking(blocks: &BlockDefinitions, id: BlockStateId) -> Option<f32> {
    let state = blocks.state(id);
    if state.flags.contains(BlockStateFlags::IS_AIR) {
        return None;
    }
    let solid_height = blocks
        .shape(state.collision_shape)
        .iter()
        .map(|box_aabb| box_aabb.max.y)
        .fold(0.0_f32, f32::max);
    let snow_height = snow_layer_height(blocks, id);
    let height = solid_height.max(snow_height);
    if height > 0.0 {
        return Some(height.min(1.0));
    }
    if let Some(fluid) = state.fluid {
        return Some((f32::from(fluid.level) / 9.0).clamp(0.1, 1.0));
    }
    None
}

fn snow_layer_height(blocks: &BlockDefinitions, id: BlockStateId) -> f32 {
    if blocks.block_index(id) != Some(Block::Snow.id()) {
        return 0.0;
    }
    let Some(entry) = blocks.owner(id) else {
        return 0.0;
    };
    let layers = entry
        .value_of(id, "layers")
        .and_then(|value| {
            (1u8..=8).find(|&count| {
                let digit = [b'0' + count];
                core::str::from_utf8(&digit).is_ok_and(|text| value.renders_to(text))
            })
        })
        .unwrap_or(1);
    f32::from(layers) / 8.0
}

fn scan_tile(
    pos: ColumnPos,
    column: &Column,
    blocks: &BlockDefinitions,
    filled_sections: &HashSet<SectionPos>,
) -> Tile {
    let mut tile = [None; COLUMN_AREA];
    let layers: Vec<_> = column
        .sections()
        .filter_map(|(sy, section)| Some((sy, section?)))
        .collect();
    for (layer_idx, &(sy, section)) in layers.iter().enumerate().rev() {
        for (idx, dst) in tile.iter_mut().enumerate() {
            if dst.is_some() {
                continue;
            }
            let lx = (idx & 15) as u8;
            let lz = (idx >> 4) as u8;
            for ly in (0..16u8).rev() {
                let local = LocalPos::new(lx, ly, lz);
                let Some(&id) = section.blocks.get(local.index()) else {
                    continue;
                };
                let Some(height) = is_rain_blocking(blocks, id) else {
                    continue;
                };
                let block_y = sy * 16 + i32::from(ly);
                let biome_id = biome_for_surface(pos, &layers, layer_idx, local, filled_sections);
                *dst = Some(RoofSurface {
                    y: block_y + 1,
                    top: block_y as f32 + height,
                    biome_id,
                });
                break;
            }
        }
        if tile.iter().all(Option::is_some) {
            break;
        }
    }
    tile
}

fn scan_cell(
    pos: ColumnPos,
    lx: u8,
    lz: u8,
    column: &Column,
    blocks: &BlockDefinitions,
    filled_sections: &HashSet<SectionPos>,
) -> Option<RoofSurface> {
    let layers: Vec<_> = column
        .sections()
        .filter_map(|(sy, section)| Some((sy, section?)))
        .collect();
    for (layer_idx, &(sy, section)) in layers.iter().enumerate().rev() {
        for ly in (0..16u8).rev() {
            let local = LocalPos::new(lx, ly, lz);
            let Some(&id) = section.blocks.get(local.index()) else {
                continue;
            };
            let Some(height) = is_rain_blocking(blocks, id) else {
                continue;
            };
            let block_y = sy * 16 + i32::from(ly);
            let biome_id = biome_for_surface(pos, &layers, layer_idx, local, filled_sections);
            return Some(RoofSurface {
                y: block_y + 1,
                top: block_y as f32 + height,
                biome_id,
            });
        }
    }
    None
}

fn biome_for_surface(
    pos: ColumnPos,
    layers: &[(i32, &mcrs_minecraft_client_column::Section)],
    layer_idx: usize,
    local: LocalPos,
    filled_sections: &HashSet<SectionPos>,
) -> Option<u16> {
    let &(sy, section) = layers.get(layer_idx)?;
    let section_pos = SectionPos::new(pos.x, sy, pos.z);
    if !filled_sections.contains(&section_pos) {
        return Some(u16::from(section.biomes.get_local(local)));
    }
    layers
        .get(..layer_idx)
        .and_then(|below| {
            below.iter().rev().find(|&&(below_sy, _)| {
                !filled_sections.contains(&SectionPos::new(pos.x, below_sy, pos.z))
            })
        })
        .map(|&(_, below_section)| {
            let top_local = LocalPos::new(local.x(), 15, local.z());
            u16::from(below_section.biomes.get_local(top_local))
        })
        .or_else(|| Some(u16::from(section.biomes.get_local(local))))
}
