use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_chunk::voxel_palette::BlockPalette;
use mcrs_voxel::{BlockStateId, SectionPos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatLayer {
    pub state: BlockStateId,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlatLayers {
    layers: Vec<FlatLayer>,
}

impl FlatLayers {
    const SECTION_HEIGHT: i32 = 1 << SectionPos::BITS;

    #[must_use]
    pub fn new(layers: Vec<FlatLayer>) -> Self {
        Self { layers }
    }

    #[must_use]
    pub fn block_palettes(&self, y_sections: &[i32]) -> Vec<BlockPalette> {
        let min_y = y_sections
            .first()
            .map_or(0, |&bottom| bottom.saturating_mul(Self::SECTION_HEIGHT));
        y_sections
            .iter()
            .map(|&section_y| self.section(min_y, section_y))
            .collect()
    }

    fn section(&self, min_y: i32, section_y: i32) -> BlockPalette {
        let bottom = section_y.saturating_mul(Self::SECTION_HEIGHT);
        let top = bottom.saturating_add(Self::SECTION_HEIGHT);
        let mut palette = BlockPalette::homogeneous(VoxelId::default());
        let mut y = min_y;
        for layer in &self.layers {
            if y >= top {
                break;
            }
            let height = i32::try_from(layer.height).unwrap_or(i32::MAX);
            let layer_top = y.saturating_add(height);
            let local = |world_y: i32| usize::try_from(world_y.clamp(bottom, top) - bottom).ok();
            if let Some((from, to)) = local(y).zip(local(layer_top)) {
                let state = VoxelId(layer.state.number());
                palette.fill_box(0, SectionPos::SIZE, from, to, 0, SectionPos::SIZE, state);
            }
            y = layer_top;
        }
        palette
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_stack_from_the_bottom_of_the_dimension() {
        let y_sections: Vec<i32> = (-4..20).collect();
        let state = |number| BlockStateId::checked(number, 4).expect("below the bound");
        let (bedrock, dirt, grass) = (state(1), state(2), state(3));
        let layers = FlatLayers::new(vec![
            FlatLayer {
                state: bedrock,
                height: 1,
            },
            FlatLayer {
                state: dirt,
                height: 2,
            },
            FlatLayer {
                state: grass,
                height: 1,
            },
        ]);
        let palettes = layers.block_palettes(&y_sections);
        let at = |y: usize, x: usize, z: usize| palettes[0].get_cell(x, y, z).expect("inside");
        assert_eq!(
            [
                at(0, 0, 0),
                at(1, 5, 9),
                at(2, 15, 15),
                at(3, 7, 3),
                at(4, 0, 0)
            ],
            [
                VoxelId(1),
                VoxelId(2),
                VoxelId(2),
                VoxelId(3),
                VoxelId::default()
            ],
            "the grass block is the top block, at y = -61"
        );
    }
}
