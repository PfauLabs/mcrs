use mcrs_minecraft_biome::biome_climate;
use mcrs_minecraft_client_options::BlendRadius;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_mesh_format::tint::{Tint, WHITE, fixed_color};
use mcrs_minecraft_volume::BiomeVolume;
use mcrs_voxel::{BlockPos, SectionPos};

const SIDE: i32 = SECTION_SIZE as i32;
const LAYER: usize = SECTION_SIZE * SECTION_SIZE;
const HEIGHTS: usize = SECTION_SIZE + 1;
const BIOME_LAYERS: usize = 4;
const SAMPLES: usize = SECTION_SIZE + 2 * BlendRadius::MAX as usize + 1;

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
const SWAMP_LIGHT: u32 = 0x6a7039;

impl BiomeTint {
    #[must_use]
    pub fn color(&self, tint: Tint, x: i32, z: i32) -> u32 {
        match tint {
            Tint::None => WHITE,
            Tint::Grass => self.grass_at(x, z),
            Tint::Foliage => self.foliage,
            Tint::DryFoliage => self.dry_foliage,
            Tint::Water => self.water,
            Tint::Fixed(index) => fixed_color(index),
        }
    }

    fn grass_at(&self, x: i32, z: i32) -> u32 {
        match self.grass {
            Grass::Color(color) => color,
            Grass::Swamp => {
                let ground =
                    biome_climate::biome_info_noise(f64::from(x) * 0.0225, f64::from(z) * 0.0225);
                if ground < -0.1 {
                    SWAMP_DARK
                } else {
                    SWAMP_LIGHT
                }
            }
        }
    }
}

pub(crate) struct BlendLayers {
    colors: Box<[[u32; LAYER]]>,
    ready: [u32; BIOME_LAYERS],
}

impl BlendLayers {
    pub(crate) fn new() -> Self {
        Self {
            colors: vec![[0; LAYER]; BIOME_LAYERS * HEIGHTS].into_boxed_slice(),
            ready: [0; BIOME_LAYERS],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.ready = [0; BIOME_LAYERS];
    }
}

pub(crate) struct BlockColors<'a, W> {
    world: &'a W,
    tints: &'a [BiomeTint],
    unknown: BiomeTint,
    radius: BlendRadius,
    section: SectionPos,
    uniform: [Option<BiomeTint>; 2],
}

impl<'a, W: BiomeVolume> BlockColors<'a, W> {
    pub(crate) fn new(
        world: &'a W,
        tints: &'a [BiomeTint],
        unknown: BiomeTint,
        radius: BlendRadius,
        section: SectionPos,
    ) -> Self {
        let reach = i32::from(u8::from(radius) > 0);
        let uniform = [section.y - 1, section.y].map(|y| {
            let biome = world.uniform_biome(SectionPos::new(section.x, y, section.z))?;
            let same = (-reach..=reach).all(|dz| {
                (-reach..=reach).all(|dx| {
                    let at = SectionPos::new(section.x + dx, y, section.z + dz);
                    world.uniform_biome(at) == Some(biome)
                })
            });
            same.then(|| *tints.get(usize::from(biome)).unwrap_or(&unknown))
        });
        Self {
            world,
            tints,
            unknown,
            radius,
            section,
            uniform,
        }
    }

    pub(crate) fn color(&self, blend: &mut BlendLayers, tint: Tint, local: [i32; 3]) -> u32 {
        let layer = match tint {
            Tint::None => return WHITE,
            Tint::Fixed(index) => return fixed_color(index),
            Tint::Grass => 0,
            Tint::Foliage => 1,
            Tint::DryFoliage => 2,
            Tint::Water => 3,
        };
        let [x, y, z] = local;
        let height = self.height(self.section.min_block().y + y);
        let uniform = usize::try_from((height >> 4) - self.section.y + 1)
            .ok()
            .and_then(|at| *self.uniform.get(at)?);
        if let Some(biome) = uniform
            && (tint != Tint::Grass || biome.grass != Grass::Swamp)
        {
            return biome.color(tint, 0, 0);
        }
        let row = (y + 1) as usize;
        let (Some(colors), Some(ready)) = (
            blend.colors.get_mut(layer * HEIGHTS + row),
            blend.ready.get_mut(layer),
        ) else {
            return WHITE;
        };
        if *ready >> row & 1 == 0 {
            self.blend(tint, height, colors);
            *ready |= 1 << row;
        }
        colors
            .get((z * SIDE + x) as usize)
            .copied()
            .unwrap_or(WHITE)
    }

    fn height(&self, y: i32) -> i32 {
        let bounds = self.world.bounds();
        y.min(bounds.max.y).max(bounds.min.y)
    }

    fn biome(&self, at: BlockPos) -> &BiomeTint {
        self.world
            .biome_at(at)
            .ok()
            .and_then(|biome| self.tints.get(usize::from(biome)))
            .unwrap_or(&self.unknown)
    }

    fn blend(&self, tint: Tint, y: i32, out: &mut [u32; LAYER]) {
        let width = 2 * usize::from(u8::from(self.radius)) + 1;
        let radius = i32::from(u8::from(self.radius));
        let base = self.section.min_block();
        let mut rows = [[0u64; SECTION_SIZE]; SAMPLES];
        for (row, z) in rows.iter_mut().zip(base.z - radius..base.z + SIDE + radius) {
            let mut samples = [0u64; SAMPLES];
            for (sample, x) in samples
                .iter_mut()
                .zip(base.x - radius..base.x + SIDE + radius)
            {
                *sample = lanes(self.biome(BlockPos::new(x, y, z)).color(tint, x, z));
            }
            let mut sum: u64 = samples.iter().take(width).sum();
            for ((out, leaving), entering) in
                row.iter_mut().zip(&samples).zip(samples.iter().skip(width))
            {
                *out = sum;
                sum = sum + entering - leaving;
            }
        }
        let mut sums = [0u64; SECTION_SIZE];
        for row in rows.iter().take(width) {
            for (sum, value) in sums.iter_mut().zip(row) {
                *sum += value;
            }
        }
        let count = (width * width) as u64;
        for ((out, leaving), entering) in out
            .as_chunks_mut::<SECTION_SIZE>()
            .0
            .iter_mut()
            .zip(&rows)
            .zip(rows.iter().skip(width))
        {
            for (((out, sum), leaving), entering) in
                out.iter_mut().zip(&mut sums).zip(leaving).zip(entering)
            {
                *out = mean(*sum, count);
                *sum = *sum + entering - leaving;
            }
        }
    }
}

fn lanes(color: u32) -> u64 {
    let [_, r, g, b] = color.to_be_bytes();
    u64::from(r) << 32 | u64::from(g) << 16 | u64::from(b)
}

fn mean(sum: u64, count: u64) -> u32 {
    let channel = |shift: u32| ((sum >> shift & 0xffff) / count) as u32;
    channel(32) << 16 | channel(16) << 8 | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_fixtures::fixture;
    use mcrs_minecraft_volume::{Access, Volume};
    use mcrs_minecraft_wire::Hex;
    use mcrs_voxel::BoundingBox;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        biomes: Vec<(String, String, String, String, String)>,
        swamp_noise: Noise,
        worlds: Vec<WorldRow>,
    }

    #[derive(Deserialize)]
    struct Noise {
        first: i32,
        step: i32,
        rows: Vec<NoiseRow>,
        points: Vec<(i32, i32, f32, String)>,
    }

    #[derive(Deserialize)]
    struct NoiseRow {
        z: i32,
        grass: String,
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum WorldRow {
        World {
            biome: String,
            changes: Vec<Change>,
            held_chunks: Vec<(i32, i32)>,
            first_x: i32,
            z: i32,
        },
        Colors {
            world: String,
            radius: u8,
            y: i32,
            grass: Vec<String>,
            foliage: Vec<String>,
            dry_foliage: Vec<String>,
            water: Vec<String>,
        },
    }

    #[derive(Deserialize)]
    struct Change {
        axis: String,
        from: i32,
        biome: String,
    }

    #[derive(Clone)]
    struct Recorded {
        transposed: bool,
        first: u16,
        changes: Vec<(bool, i32, u16)>,
        held: Vec<(i32, i32)>,
    }

    impl Volume for Recorded {
        fn bounds(&self) -> BoundingBox {
            BoundingBox {
                min: BlockPos::new(i32::MIN, -64, i32::MIN),
                max: BlockPos::new(i32::MAX, 319, i32::MAX),
            }
        }

        fn access(&self, _: SectionPos) -> Access {
            Access::Read
        }
    }

    impl BiomeVolume for Recorded {
        fn biome_at(&self, at: BlockPos) -> Result<u16, mcrs_minecraft_volume::Unavailable> {
            assert!((-64..=319).contains(&at.y), "a sample outside the world");
            let (east, south) = if self.transposed {
                (at.z, at.x)
            } else {
                (at.x, at.z)
            };
            if !self.held.contains(&(east >> 4, south >> 4)) {
                return Err(mcrs_minecraft_volume::Unavailable::Unloaded);
            }
            Ok(self
                .changes
                .iter()
                .fold(self.first, |biome, &(x, from, to)| {
                    if (if x { east } else { at.y }) >= from {
                        to
                    } else {
                        biome
                    }
                }))
        }

        fn uniform_biome(&self, at: SectionPos) -> Option<u16> {
            if !(-4..20).contains(&at.y) {
                return None;
            }
            let blocks = at.blocks();
            let low = self.biome_at(blocks.min).ok()?;
            (self.biome_at(blocks.max).ok()? == low).then_some(low)
        }
    }

    fn recorded() -> Fixture {
        serde_json::from_str(&fixture("biome_tint").text()).unwrap()
    }

    fn hex(text: &str) -> u32 {
        Hex::parse_u32(text).unwrap()
    }

    fn shown(
        world: &Recorded,
        biomes: &[BiomeTint],
        unknown: BiomeTint,
        radius: BlendRadius,
        tint: Tint,
        [x, y, z]: [i32; 3],
    ) -> u32 {
        let (x, z) = if world.transposed { (z, x) } else { (x, z) };
        let sy = (y + 1) >> 4;
        let section = SectionPos::new(x >> 4, sy, z >> 4);
        BlockColors::new(world, biomes, unknown, radius, section).color(
            &mut BlendLayers::new(),
            tint,
            [x & 15, y - sy * 16, z & 15],
        )
    }

    #[test]
    fn the_blended_colours_of_the_recorded_borders_are_those_of_the_client() {
        let recorded = recorded();
        let biomes: Vec<BiomeTint> = recorded
            .biomes
            .iter()
            .map(|(name, grass, foliage, dry_foliage, water)| BiomeTint {
                grass: if name == "minecraft:swamp" {
                    Grass::Swamp
                } else {
                    Grass::Color(hex(grass))
                },
                foliage: hex(foliage),
                dry_foliage: hex(dry_foliage),
                water: hex(water),
            })
            .collect();
        let id = |name: &str| {
            recorded
                .biomes
                .iter()
                .position(|row| row.0 == name)
                .unwrap() as u16
        };
        let plains = biomes[usize::from(id("minecraft:plains"))];

        let mut stated = None;
        for row in &recorded.worlds {
            let (name, radius, y, layers) = match row {
                WorldRow::World {
                    biome,
                    changes,
                    held_chunks,
                    first_x,
                    z,
                } => {
                    let world = Recorded {
                        transposed: false,
                        first: id(biome),
                        changes: changes
                            .iter()
                            .map(|change| (change.axis == "x", change.from, id(&change.biome)))
                            .collect(),
                        held: held_chunks.clone(),
                    };
                    stated = Some((world, *first_x, *z));
                    continue;
                }
                WorldRow::Colors {
                    world,
                    radius,
                    y,
                    grass,
                    foliage,
                    dry_foliage,
                    water,
                } => (
                    world,
                    BlendRadius::try_from(*radius).unwrap(),
                    *y,
                    [
                        (Tint::Grass, grass),
                        (Tint::Foliage, foliage),
                        (Tint::DryFoliage, dry_foliage),
                        (Tint::Water, water),
                    ],
                ),
            };
            let (world, first_x, z) = stated.as_ref().unwrap();
            let turns: &[bool] = if name == "column_border" {
                &[false, true]
            } else {
                &[false]
            };
            for &transposed in turns {
                let world = Recorded {
                    transposed,
                    ..world.clone()
                };
                for (tint, colors) in layers {
                    let expected: Vec<u32> = colors.iter().map(|color| hex(color)).collect();
                    let actual: Vec<u32> = (*first_x..)
                        .take(expected.len())
                        .map(|x| shown(&world, &biomes, plains, radius, tint, [x, y, *z]))
                        .collect();
                    assert_eq!(
                        actual, expected,
                        "{name} {tint:?} radius {radius:?} y {y} transposed {transposed}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_swamp_grass_of_the_recorded_grid_is_that_of_the_client() {
        let swamp = BiomeTint {
            grass: Grass::Swamp,
            foliage: WHITE,
            dry_foliage: WHITE,
            water: WHITE,
        };
        let noise = recorded().swamp_noise;
        let (first, step) = (noise.first, noise.step);
        let grid = noise.rows.iter().flat_map(|row| {
            let z = row.z;
            row.grass
                .chars()
                .zip((0..).map(move |column| first + column * step))
                .map(move |(shade, x)| {
                    (
                        x,
                        z,
                        if shade == 'D' {
                            SWAMP_DARK
                        } else {
                            SWAMP_LIGHT
                        },
                    )
                })
        });
        let points = noise
            .points
            .iter()
            .map(|(x, z, _, color)| (*x, *z, hex(color)));
        let wrong: Vec<_> = grid
            .chain(points)
            .filter(|&(x, z, color)| swamp.color(Tint::Grass, x, z) != color)
            .collect();
        assert_eq!(wrong, []);
    }
}
