use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::EROSION;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_seed_map::{EndBiomes, is_central_end_chunk};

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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::stages::dimension_y_sections;
    use glam::IVec3;
    use mcrs_minecraft_heightmap::heightmap_predicates;
    use mcrs_minecraft_registry_fixtures::{block_tags, blocks};
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
    use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
    use mcrs_minecraft_worldgen_seed_map::{BiomeLookup, IndexInputs, StructureIndex};
    use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
    use std::sync::{Arc, LazyLock};

    pub(crate) const IDS: EndBiomes = EndBiomes {
        end: 1,
        highlands: 2,
        midlands: 3,
        islands: 4,
        barrens: 5,
    };

    pub(crate) static TERRAIN: LazyLock<Arc<NoiseTerrain>> =
        LazyLock::new(|| Arc::new(build_settings_router("end", 7).unwrap()));

    fn end_index() -> StructureIndex {
        StructureIndex::new(IndexInputs {
            tables: Arc::new(DimensionStructureTables {
                frozen: Arc::default(),
                live: Vec::new(),
            }),
            seed: 7,
            terrain: Arc::clone(&TERRAIN),
            biomes: BiomeLookup::TheEnd(IDS),
            predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
            world: Arc::default(),
            climate: Arc::from([]),
            accessor_min_y: 0,
            accessor_height: 256,
        })
        .expect("empty tables place no set at the origin")
    }

    fn chunk_on_a_biome_edge(biome: &mut impl FnMut(IVec3) -> Option<u16>) -> (i32, i32) {
        let mut pick = |x: i32, z: i32| biome(IVec3::new(x * 16, 0, z * 16));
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
        let router = &TERRAIN.router;
        let y_sections = dimension_y_sections(router, 0, 16);
        let index = end_index();
        let mut biome = index.noise_biomes();
        let edge = chunk_on_a_biome_edge(&mut biome);
        for (chunk_x, chunk_z) in [(0, 0), (64, 0), (0, -65), edge] {
            let grid = end_biome_grid(router, &narrowed, chunk_x * 16, chunk_z * 16, &y_sections)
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
                            Some(u16::from(grid.get(x, y, z))),
                            biome(block),
                            "chunk {chunk_x},{chunk_z}, block {block}"
                        );
                    }
                }
            }
        }
    }
}
