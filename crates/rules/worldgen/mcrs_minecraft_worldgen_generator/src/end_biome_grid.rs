use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_resource::ResourceKey;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::EROSION;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;

use crate::biome_grid::BiomeGrid;

pub(crate) fn end_biome_grid(
    noise_router: &NoiseRouter,
    end: &EndBiomes<u8>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
) -> Option<BiomeGrid> {
    let (&first, &last) = (y_sections.first()?, y_sections.last()?);
    let rows = (last - first + 1) * 4;
    let row_count = usize::try_from(rows).ok().filter(|&count| count > 0)?;
    let volume = SampleGrid::new(
        IVec3::new(6, rows, 6),
        IVec3::new(block_x - 4, first * 16, block_z - 4),
        IVec3::splat(4),
    );
    let (chunk_x, chunk_z) = (block_x >> 4, block_z >> 4);
    let mut ring = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (chunk_x + dx, chunk_z + dz)));
    if ring.all(|(x, z)| is_central_end_chunk(x, z)) {
        let ids = vec![end.end; volume.len()];
        return Some(BiomeGrid { volume, ids });
    }
    let centres = SampleGrid::new(
        IVec3::new(3, rows, 3),
        IVec3::new(chunk_x * 16 - 8, first * 16, chunk_z * 16 - 8),
        IVec3::new(16, 4, 16),
    );
    let mut erosion = vec![0.0f32; centres.len()];
    noise_router.fill_roots(&mut Workspace::new(), &centres, &[EROSION], &mut erosion);

    let mut ids = Vec::with_capacity(volume.len());
    for z in 0..6 {
        for x in 0..6 {
            let quart_chunk_x = volume.block_x(x) >> 4;
            let quart_chunk_z = volume.block_z(z) >> 4;
            let centre = (quart_chunk_x - chunk_x + 1) + (quart_chunk_z - chunk_z + 1) * 3;
            let column = erosion
                .chunks_exact(row_count)
                .nth(usize::try_from(centre).ok()?)?;
            ids.extend(
                column
                    .iter()
                    .map(|&erosion| end.pick(quart_chunk_x, quart_chunk_z, || f64::from(erosion))),
            );
        }
    }
    Some(BiomeGrid { volume, ids })
}

#[derive(Clone, Copy, Debug)]
pub struct EndBiomes<T = u16> {
    pub end: T,
    pub highlands: T,
    pub midlands: T,
    pub islands: T,
    pub barrens: T,
}

impl<T: Copy> EndBiomes<T> {
    pub(crate) fn pick(&self, chunk_x: i32, chunk_z: i32, erosion: impl FnOnce() -> f64) -> T {
        if is_central_end_chunk(chunk_x, chunk_z) {
            return self.end;
        }
        let erosion = erosion();
        if erosion > 0.25 {
            self.highlands
        } else if erosion >= -0.0625 {
            self.midlands
        } else if erosion < -0.21875 {
            self.islands
        } else {
            self.barrens
        }
    }

    pub(crate) fn try_map<U, E>(
        self,
        mut map: impl FnMut(T) -> Result<U, E>,
    ) -> Result<EndBiomes<U>, E> {
        Ok(EndBiomes {
            end: map(self.end)?,
            highlands: map(self.highlands)?,
            midlands: map(self.midlands)?,
            islands: map(self.islands)?,
            barrens: map(self.barrens)?,
        })
    }
}

impl EndBiomes {
    pub fn from_lookup(
        mut biome: impl FnMut(ResourceKey<'static, Biome>) -> Option<Id<Biome>>,
    ) -> Option<Self> {
        let mut id_of = |key| biome(key).map(Id::number);
        let end = id_of(mcrs_minecraft_worldgen_key::biome_keys::THE_END);
        let highlands = id_of(mcrs_minecraft_worldgen_key::biome_keys::END_HIGHLANDS);
        let midlands = id_of(mcrs_minecraft_worldgen_key::biome_keys::END_MIDLANDS);
        let islands = id_of(mcrs_minecraft_worldgen_key::biome_keys::SMALL_END_ISLANDS);
        let barrens = id_of(mcrs_minecraft_worldgen_key::biome_keys::END_BARRENS);
        Some(EndBiomes {
            end: end?,
            highlands: highlands?,
            midlands: midlands?,
            islands: islands?,
            barrens: barrens?,
        })
    }

    pub(crate) fn at(&self, router: &NoiseRouter, ws: &mut Workspace, quart: IVec3) -> u16 {
        let block: IVec3 = quart << 2;
        let chunk_x = block.x >> 4;
        let chunk_z = block.z >> 4;
        self.pick(chunk_x, chunk_z, || {
            let volume = SampleGrid::new(
                IVec3::ONE,
                IVec3::new((chunk_x * 2 + 1) * 8, block.y, (chunk_z * 2 + 1) * 8),
                IVec3::ONE,
            );
            let mut erosion = [0.0f32];
            router.fill_roots(ws, &volume, &[EROSION], &mut erosion);
            f64::from(erosion[0])
        })
    }
}

pub(crate) fn is_central_end_chunk(chunk_x: i32, chunk_z: i32) -> bool {
    i64::from(chunk_x).pow(2) + i64::from(chunk_z).pow(2) <= 4096
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::stages::dimension_y_sections;
    use glam::IVec3;
    use mcrs_minecraft_worldgen_density::program::Workspace;
    use mcrs_minecraft_worldgen_density_router::NoiseRouter;
    use std::sync::LazyLock;

    pub(crate) const IDS: EndBiomes = EndBiomes {
        end: 1,
        highlands: 2,
        midlands: 3,
        islands: 4,
        barrens: 5,
    };

    pub(crate) static ROUTER: LazyLock<NoiseRouter> = LazyLock::new(|| {
        mcrs_minecraft_worldgen_generator_fixtures::support::build_settings_router("end", 7).router
    });

    fn chunk_on_a_biome_edge(ws: &mut Workspace) -> (i32, i32) {
        let mut pick = |x: i32, z: i32| IDS.at(&ROUTER, ws, IVec3::new(x * 4, 0, z * 4));
        (100..2000)
            .map(|chunk_x| (chunk_x, 37))
            .find(|&(x, z)| {
                [(-1, 0), (-1, 1), (0, 1)]
                    .into_iter()
                    .any(|(dx, dz)| pick(x + dx, z + dz) != pick(x + dz, z + dx))
            })
            .expect("the outer end has biome edges")
    }

    #[test]
    fn every_quart_of_an_end_column_takes_the_biome_the_structures_pick() {
        let narrowed = IDS.try_map(u8::try_from).unwrap();
        let y_sections = dimension_y_sections(&ROUTER, 0, 16);
        let mut ws = Workspace::new();
        let edge = chunk_on_a_biome_edge(&mut ws);
        for (chunk_x, chunk_z) in [(0, 0), (64, 0), (0, -65), edge] {
            let grid = end_biome_grid(&ROUTER, &narrowed, chunk_x * 16, chunk_z * 16, &y_sections)
                .expect("an end column has rows");
            let size = grid.volume.size();
            for z in 0..size.z {
                for x in 0..size.x {
                    for y in 0..size.y {
                        let block = IVec3::new(
                            grid.volume.block_x(x),
                            grid.volume.block_y(y),
                            grid.volume.block_z(z),
                        );
                        assert_eq!(
                            u16::from(grid.get(x, y, z)),
                            IDS.at(&ROUTER, &mut ws, block >> 2),
                            "chunk {chunk_x},{chunk_z}, block {block}"
                        );
                    }
                }
            }
        }
    }
}
