use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_resource::ResourceKey;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::EROSION;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;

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

    pub(crate) fn at(&self, router: &NoiseRouter, ws: &mut Workspace, quart: IVec3) -> T {
        let block: IVec3 = quart << 2;
        let chunk_x = block.x >> 4;
        let chunk_z = block.z >> 4;
        self.pick(chunk_x, chunk_z, || {
            let volume = SampleGrid::new(
                UVec3::ONE,
                IVec3::new((chunk_x * 2 + 1) * 8, block.y, (chunk_z * 2 + 1) * 8),
                GridStep::ONE,
            );
            let mut erosion = [0.0f32];
            router.fill_roots(ws, &volume, &[EROSION], &mut erosion);
            f64::from(erosion[0])
        })
    }

    pub fn try_map<E>(self, mut map: impl FnMut(T) -> Result<u8, E>) -> Result<EndBiomes<u8>, E> {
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
}

pub(crate) fn is_central_end_chunk(chunk_x: i32, chunk_z: i32) -> bool {
    i64::from(chunk_x).pow(2) + i64::from(chunk_z).pow(2) <= 4096
}
