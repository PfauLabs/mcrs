use crate::aquifer_config::AquiferConfig;
use crate::beta::BetaTerrainNoises;
use crate::compile::{CompileError, Compiler};
use crate::router::{NoiseRouter, RouterBlocks};
use crate::router_key::RouterBuild;
use crate::spawn_targets::{KeyRange, SpawnTargetRoots};
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::proto::{NoiseHolder, NoiseParam};
use mcrs_minecraft_random::RandomSource;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_density::density_node::NodeId;
use mcrs_minecraft_worldgen_density::noise_node::SamplerId;
use mcrs_minecraft_worldgen_density_function::{
    Aquifers, DensityFunctionHolder, NoiseGeneratorSettings, SpawnTargetPoint,
};
use std::collections::BTreeMap;

pub struct NoiseTerrain {
    pub router: NoiseRouter,
    pub aquifer: Option<AquiferConfig>,
    pub beta: Option<BetaTerrainNoises>,
}

pub struct RouterBuilder<'a> {
    compiler: Compiler<'a>,
    roots: Vec<NodeId>,
    settings: &'a NoiseGeneratorSettings,
    seed: u64,
    build: RouterBuild,
}

impl<'a> RouterBuilder<'a> {
    pub fn new(
        settings: &'a NoiseGeneratorSettings,
        registry: &'a BTreeMap<ResourceLocationBuf, DensityFunctionHolder>,
        noises: &'a BTreeMap<ResourceLocationBuf, NoiseParam>,
        seed: u64,
        build: RouterBuild,
    ) -> Result<Self, CompileError> {
        let mut builder = Self {
            compiler: Compiler::new(registry, noises, seed, settings.legacy_random_source),
            roots: Vec::with_capacity(8),
            settings,
            seed,
            build,
        };
        for holder in settings.noise_router.roots() {
            builder.add_root(holder)?;
        }
        Ok(builder)
    }

    pub fn add_root(&mut self, holder: &DensityFunctionHolder) -> Result<usize, CompileError> {
        let node = self.compiler.compile(holder)?;
        self.roots.push(node);
        Ok(self.roots.len() - 1)
    }

    pub fn noise_sampler(&mut self, holder: &NoiseHolder) -> Result<SamplerId, CompileError> {
        self.compiler.noise_sampler(holder)
    }

    #[must_use]
    pub fn hashed_random(&self, name: &str) -> RandomSource {
        self.compiler.hashed_random(name)
    }

    #[must_use]
    pub fn positional_random(&self) -> RandomSource {
        self.compiler.positional_random()
    }

    pub fn build(mut self, blocks: RouterBlocks) -> Result<NoiseTerrain, CompileError> {
        let settings = self.settings;
        let aquifer = settings
            .aquifers
            .as_ref()
            .map(|aquifers| self.compile_aquifer(aquifers))
            .transpose()?;
        let spawn_targets = self.compile_spawn_targets(&settings.spawn_target)?;
        let program = self.compiler.into_program(self.roots)?;
        let router = NoiseRouter::new(
            program,
            settings,
            self.seed,
            self.build,
            blocks,
            spawn_targets,
        );
        let beta = settings
            .legacy_random_source
            .then(|| BetaTerrainNoises::new(self.seed));
        Ok(NoiseTerrain {
            router,
            aquifer,
            beta,
        })
    }

    fn compile_spawn_targets(
        &mut self,
        points: &[SpawnTargetPoint],
    ) -> Result<SpawnTargetRoots, CompileError> {
        let mut roots = SpawnTargetRoots::default();
        let mut rows = BTreeMap::new();
        for point in points {
            let mut target = Vec::with_capacity(point.len());
            for (id, range) in point {
                let row = if let Some(&row) = rows.get(id) {
                    row
                } else {
                    let holder = DensityFunctionHolder::Reference(id.clone());
                    let row = roots.keys.len();
                    roots.keys.push(self.add_root(&holder)?);
                    rows.insert(id, row);
                    row
                };
                target.push(KeyRange::new(row, range));
            }
            roots.targets.push(target.into());
        }
        Ok(roots)
    }

    fn compile_aquifer(&mut self, aquifers: &Aquifers) -> Result<AquiferConfig, CompileError> {
        let barrier = self.add_root(&aquifers.barrier)?;
        let floodedness = self.add_root(&aquifers.fluid_level_floodedness)?;
        let spread = self.add_root(&aquifers.fluid_level_spread)?;
        let lava = self.add_root(&aquifers.lava)?;
        let exclusion = self.add_root(&aquifers.exclusion)?;
        let surface_level = self.add_root(&aquifers.surface_level)?;
        let barrier_max = self
            .roots
            .get(barrier)
            .map_or(Interval::INFINITE, |&id| self.compiler.range_of(id))
            .max();
        let (margin_above, margin_below) = AquiferConfig::margins(barrier_max);
        Ok(AquiferConfig {
            barrier,
            floodedness,
            spread,
            lava,
            exclusion,
            surface_level,
            random: self.compiler.hashed_random("minecraft:aquifer"),
            margin_above,
            margin_below,
        })
    }
}
