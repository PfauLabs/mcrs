use mcrs_minecraft_biome::biome_climate;
use mcrs_minecraft_mesh_format::tint::{Tint, WHITE, fixed_color};
use mcrs_minecraft_volume::BiomeVolume;
use mcrs_voxel::{BlockPos, SectionPos};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct BiomeTint {
    pub grass: Grass,
    pub foliage: u32,
    pub dry_foliage: u32,
    pub water: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Grass {
    Color(u32),
    Swamp,
}

const SWAMP_DARK: u32 = 0x4c763c;
const SWAMP_LIGHT: u32 = 0x6a5d39;

impl BiomeTint {
    fn grass_at(&self, x: i32, z: i32) -> u32 {
        match self.grass {
            Grass::Color(color) => color,
            Grass::Swamp => {
                let ground =
                    biome_climate::biome_info_noise(f64::from(x) * 0.0225, f64::from(z) * 0.0225);
                if (ground as f32) < -0.1 {
                    SWAMP_DARK
                } else {
                    SWAMP_LIGHT
                }
            }
        }
    }
}

pub(crate) struct BlockColors<'a, W> {
    world: &'a W,
    tints: &'a [BiomeTint],
    section: SectionPos,
    uniform: Option<u16>,
}

impl<'a, W: BiomeVolume> BlockColors<'a, W> {
    pub(crate) fn new(world: &'a W, tints: &'a [BiomeTint], section: SectionPos) -> Self {
        Self {
            world,
            tints,
            section,
            uniform: world.uniform_biome(section),
        }
    }

    pub(crate) fn color(&self, tint: Tint, local: [i32; 3]) -> u32 {
        let base = self.section.min_block();
        let at = BlockPos::new(base.x + local[0], base.y + local[1], base.z + local[2]);
        let biome = || {
            let biome = self.uniform.or_else(|| self.world.biome_at(at).ok())?;
            self.tints.get(usize::from(biome))
        };
        match tint {
            Tint::None => WHITE,
            Tint::Grass => biome().map_or(WHITE, |biome| biome.grass_at(at.x, at.z)),
            Tint::Foliage => biome().map_or(WHITE, |biome| biome.foliage),
            Tint::DryFoliage => biome().map_or(WHITE, |biome| biome.dry_foliage),
            Tint::Water => biome().map_or(WHITE, |biome| biome.water),
            Tint::Fixed(index) => fixed_color(index),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swamp_grass_is_one_of_two_colours_by_where_it_grows() {
        let swamp = BiomeTint {
            grass: Grass::Swamp,
            foliage: WHITE,
            dry_foliage: WHITE,
            water: WHITE,
        };
        let seen: std::collections::BTreeSet<u32> = (0..64)
            .flat_map(|x| (0..64).map(move |z| (x * 16, z * 16)))
            .map(|(x, z)| swamp.grass_at(x, z))
            .collect();
        assert_eq!(seen, [SWAMP_DARK, SWAMP_LIGHT].into_iter().collect());
    }
}
