use crate::condition::{
    BiomeMaskId, CompiledCondition, CondId, Condition, NoiseDims, NoiseId, RandomId, Scope,
};
use crate::noise_band::{NoiseBand, NoiseBands};
use crate::op::{Op, VeinId};
use crate::proto::{MaterialCondition, MaterialConditionHolder, MaterialRule, MaterialRuleHolder};
use crate::vein_grid::VeinGrid;
use glam::IVec3;
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::CaveSurface;
use mcrs_minecraft_noise::proto::{NoiseHolder, NoiseParam};
use mcrs_minecraft_noise::registry_keys;
use mcrs_minecraft_noise::stack::{NoiseStack, Octave};
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_random::{PositionalRandom, Random, RandomSource};
use mcrs_minecraft_registries::KeySet;
use mcrs_minecraft_resource::{ResourceKey, ResourceLocationBuf, rl};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen_density::noise_node::SamplerId;
use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_density_router::CellBounds;
use mcrs_minecraft_worldgen_density_router::CompileError;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_density_router::RouterBuilder;
use mcrs_minecraft_worldgen_density_router::{NoiseRouter, RouterBlocks};
use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU32;

pub const CLAY_BAND_COUNT: usize = 192;
const CLAY_BANDS: Divisor<NonZeroU32> = Divisor::positive(CLAY_BAND_COUNT as i32).unwrap();

pub const SURFACE_NOISE_NAMES: [ResourceKey<'static, registry_keys::NoiseParam>; 9] = [
    mcrs_minecraft_noise::noise_keys::SURFACE,
    mcrs_minecraft_noise::noise_keys::SURFACE_SECONDARY,
    mcrs_minecraft_noise::noise_keys::CLAY_BANDS_OFFSET,
    mcrs_minecraft_noise::noise_keys::BADLANDS_PILLAR,
    mcrs_minecraft_noise::noise_keys::BADLANDS_PILLAR_ROOF,
    mcrs_minecraft_noise::noise_keys::BADLANDS_SURFACE,
    mcrs_minecraft_noise::noise_keys::ICEBERG_PILLAR,
    mcrs_minecraft_noise::noise_keys::ICEBERG_PILLAR_ROOF,
    mcrs_minecraft_noise::noise_keys::ICEBERG_SURFACE,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OreVein {
    pub ore: VoxelId,
    pub raw_ore: VoxelId,
    pub filler: VoxelId,
    pub raw_ore_chance: f32,
    pub density: usize,
    pub richness: usize,
    pub filler_gap: usize,
    pub random: RandomId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tri {
    Never,
    Maybe,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BiomeMask(Box<[u64]>);

impl BiomeMask {
    fn new(ids: &[u16]) -> Self {
        let words = ids
            .iter()
            .map(|id| usize::from(*id) / 64 + 1)
            .max()
            .unwrap_or(0);
        let mut bits = vec![0u64; words];
        for id in ids {
            if let Some(word) = bits.get_mut(usize::from(*id) / 64) {
                *word |= 1 << (*id % 64);
            }
        }
        BiomeMask(bits.into_boxed_slice())
    }

    #[inline]
    pub fn contains(&self, biome: u16) -> bool {
        self.0
            .get(usize::from(biome) / 64)
            .is_some_and(|word| word >> (biome % 64) & 1 != 0)
    }

    pub fn fold(&self, biomes: impl IntoIterator<Item = u16>) -> Tri {
        let mut any = false;
        let mut all = true;
        for biome in biomes {
            if self.contains(biome) {
                any = true;
            } else {
                all = false;
            }
        }
        match (any, all) {
            (false, _) => Tri::Never,
            (true, true) => Tri::Always,
            (true, false) => Tri::Maybe,
        }
    }
}

pub struct MaterialProgram {
    tape: Box<[Op]>,
    conditions: Box<[CompiledCondition]>,
    noises: Box<[SamplerId]>,
    biome_sets: Box<[BiomeMask]>,
    veins: Box<[OreVein]>,
    randoms: Box<[PositionalRandom]>,
    noise_random: PositionalRandom,
    clay_bands: [VoxelId; CLAY_BAND_COUNT],
    surface_noises: [InternedNoise; 9],
    vein_bounds: Box<[CellBounds]>,
    vein_grids: Box<[Option<VeinGrid>]>,
    vein_column: VeinGrid,
    noise_bands: NoiseBands,
    #[cfg(test)]
    noise_ids: HashMap<(ResourceLocationBuf, NoiseDims), NoiseId>,
    #[cfg(test)]
    random_ids: HashMap<ResourceLocationBuf, RandomId>,
}

impl MaterialProgram {
    #[inline]
    pub fn op(&self, pc: usize) -> Option<Op> {
        self.tape.get(pc).copied()
    }

    #[inline]
    pub(crate) fn noise_band(&self, pc: usize) -> Option<NoiseBand<'_>> {
        self.noise_bands.at(pc)
    }

    #[inline]
    pub fn condition(&self, condition: CondId) -> Option<&CompiledCondition> {
        self.conditions.get(condition as usize)
    }

    pub fn condition_count(&self) -> usize {
        self.conditions.len()
    }

    #[inline]
    pub fn biome_set(&self, set: BiomeMaskId) -> Option<&BiomeMask> {
        self.biome_sets.get(set as usize)
    }

    #[inline]
    pub fn vein(&self, vein: usize) -> Option<&OreVein> {
        self.veins.get(vein)
    }

    pub fn vein_count(&self) -> usize {
        self.veins.len()
    }

    pub(crate) fn fold_biomes(&self, biomes: &[u16], folded: &mut Vec<Option<bool>>) {
        folded.clear();
        for condition in &self.conditions {
            let value = match condition.kind {
                Condition::Biome { set } => match self
                    .biome_sets
                    .get(set as usize)
                    .map(|set| set.fold(biomes.iter().copied()))
                {
                    Some(Tri::Never) | None => Some(false),
                    Some(Tri::Always) => Some(true),
                    Some(Tri::Maybe) => None,
                },
                Condition::Not(inner) => folded
                    .get(inner as usize)
                    .copied()
                    .flatten()
                    .map(|value| !value),
                _ => None,
            };
            folded.push(value);
        }
    }

    pub(crate) fn plan_folded_jumps(&self, folded: &[Option<bool>], jumps: &mut Vec<u32>) {
        let tape = &self.tape;
        jumps.clear();
        jumps.extend((0..tape.len()).map(|pc| pc as u32));
        for pc in (0..tape.len()).rev() {
            let Some(&Op::Guard { condition, skip_to }) = tape.get(pc) else {
                continue;
            };
            let next = match folded.get(condition as usize) {
                Some(&Some(true)) => pc + 1,
                Some(&Some(false)) if skip_to as usize > pc => skip_to as usize,
                _ => continue,
            };
            let to = jumps.get(next).copied().unwrap_or(next as u32);
            if let Some(slot) = jumps.get_mut(pc) {
                *slot = to;
            }
        }
    }

    #[inline]
    pub fn vein_cell_bounds(&self, vein: usize) -> Option<&CellBounds> {
        self.vein_bounds.get(vein)
    }

    #[inline]
    pub(crate) fn vein_grid(&self, vein: usize) -> Option<VeinGrid> {
        self.vein_grids.get(vein).copied().flatten()
    }

    #[inline]
    pub(crate) fn vein_column(&self) -> VeinGrid {
        self.vein_column
    }

    pub fn noise<'p>(
        &self,
        router: &'p NoiseRouter,
        noise: NoiseId,
    ) -> Option<&'p NoiseStack<Octave>> {
        router.sampler(*self.noises.get(noise as usize)?)
    }

    pub fn noise_count(&self) -> usize {
        self.noises.len()
    }

    #[cfg(test)]
    pub(crate) fn noise_id(&self, name: &ResourceLocationBuf, dims: NoiseDims) -> Option<NoiseId> {
        self.noise_ids.get(&(name.clone(), dims)).copied()
    }

    #[cfg(test)]
    pub(crate) fn random_id(&self, name: &ResourceLocationBuf) -> Option<RandomId> {
        self.random_ids.get(name).copied()
    }

    pub fn surface_noise(&self, noise: SurfaceNoise) -> NoiseId {
        self.surface(noise).noise
    }

    pub fn surface_noise_sampler<'p>(
        &self,
        router: &'p NoiseRouter,
        noise: SurfaceNoise,
    ) -> Option<&'p NoiseStack<Octave>> {
        router.sampler(self.surface(noise).sampler)
    }

    fn surface(&self, noise: SurfaceNoise) -> &InternedNoise {
        let [
            surface,
            surface_secondary,
            clay_bands_offset,
            badlands_pillar,
            badlands_pillar_roof,
            badlands_surface,
            iceberg_pillar,
            iceberg_pillar_roof,
            iceberg_surface,
        ] = &self.surface_noises;
        match noise {
            SurfaceNoise::Surface => surface,
            SurfaceNoise::SurfaceSecondary => surface_secondary,
            SurfaceNoise::ClayBandsOffset => clay_bands_offset,
            SurfaceNoise::BadlandsPillar => badlands_pillar,
            SurfaceNoise::BadlandsPillarRoof => badlands_pillar_roof,
            SurfaceNoise::BadlandsSurface => badlands_surface,
            SurfaceNoise::IcebergPillar => iceberg_pillar,
            SurfaceNoise::IcebergPillarRoof => iceberg_pillar_roof,
            SurfaceNoise::IcebergSurface => iceberg_surface,
        }
    }

    pub fn clay_bands(&self) -> &[VoxelId; CLAY_BAND_COUNT] {
        &self.clay_bands
    }

    #[inline]
    pub fn clay_band(&self, height: i32) -> Option<VoxelId> {
        self.clay_bands
            .get(CLAY_BANDS.floor_mod(height) as usize)
            .copied()
    }

    pub fn random_at(&self, random: RandomId, pos: IVec3) -> Option<RandomSource> {
        self.randoms
            .get(random as usize)
            .map(|random| random.at(pos))
    }

    pub fn noise_random_at(&self, pos: IVec3) -> RandomSource {
        self.noise_random.at(pos)
    }
}

#[derive(Debug, Clone, Copy)]
struct InternedNoise {
    noise: NoiseId,
    sampler: SamplerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceNoise {
    Surface,
    SurfaceSecondary,
    ClayBandsOffset,
    BadlandsPillar,
    BadlandsPillarRoof,
    BadlandsSurface,
    IcebergPillar,
    IcebergPillarRoof,
    IcebergSurface,
}

pub struct MaterialInputs<'a, BlockFn, BiomeFn>
where
    BlockFn: ?Sized + Fn(&BlockState) -> Option<VoxelId>,
    BiomeFn:
        ?Sized + Fn(&KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>) -> Option<Vec<u16>>,
{
    pub rules: &'a BTreeMap<ResourceLocationBuf, MaterialRuleHolder>,
    pub conditions: &'a BTreeMap<ResourceLocationBuf, MaterialConditionHolder>,
    pub block: &'a BlockFn,
    pub biomes: &'a BiomeFn,
}

pub fn build_router_and_material<BlockFn, BiomeFn>(
    settings: &NoiseGeneratorSettings,
    registry: &BTreeMap<ResourceLocationBuf, DensityFunctionHolder>,
    noises: &BTreeMap<ResourceLocationBuf, NoiseParam>,
    seed: u64,
    build: RouterBuild,
    blocks: RouterBlocks,
    inputs: &MaterialInputs<'_, BlockFn, BiomeFn>,
) -> Result<(NoiseTerrain, MaterialProgram), CompileError>
where
    BlockFn: ?Sized + Fn(&BlockState) -> Option<VoxelId>,
    BiomeFn:
        ?Sized + Fn(&KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>) -> Option<Vec<u16>>,
{
    let router = RouterBuilder::new(settings, registry, noises, seed, build)?;
    let mut builder = Builder {
        router,
        inputs,
        height: HeightContext {
            min_y: settings.noise.min_y,
            depth: settings.noise.height.get() as i32,
            sea_level: settings.sea_level,
        },
        tape: Vec::new(),
        conditions: Vec::new(),
        interned: HashMap::new(),
        noises: Vec::new(),
        noise_ids: HashMap::new(),
        biome_sets: Vec::new(),
        biome_set_ids: HashMap::new(),
        randoms: Vec::new(),
        random_ids: HashMap::new(),
        veins: Vec::new(),
        rule_stack: Vec::new(),
        condition_stack: Vec::new(),
    };
    let root = inputs
        .rules
        .get(&settings.material_rule)
        .ok_or_else(|| CompileError::UnknownRule(settings.material_rule.as_str().to_string()))?;
    builder.rule(root)?;
    let blocks = match settings.default_block {
        Some(_) => blocks,
        None => builder.blocks_with_fallback(blocks),
    };
    builder.finish(blocks)
}

fn fallback_block(tape: &[Op]) -> Option<VoxelId> {
    let mut at = 0;
    while let Some(op) = tape.get(at) {
        match *op {
            Op::Guard { skip_to, .. } => at = skip_to as usize,
            Op::Block { state } => return Some(state),
            Op::Bandlands => return None,
            Op::OreVein { .. } => at += 1,
        }
    }
    None
}

struct Builder<'c, 'r, BlockFn, BiomeFn>
where
    BlockFn: ?Sized + Fn(&BlockState) -> Option<VoxelId>,
    BiomeFn:
        ?Sized + Fn(&KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>) -> Option<Vec<u16>>,
{
    router: RouterBuilder<'c>,
    inputs: &'r MaterialInputs<'r, BlockFn, BiomeFn>,
    height: HeightContext,
    tape: Vec<Op>,
    conditions: Vec<CompiledCondition>,
    interned: HashMap<Condition, CondId>,
    noises: Vec<SamplerId>,
    noise_ids: HashMap<(ResourceLocationBuf, NoiseDims), NoiseId>,
    biome_sets: Vec<BiomeMask>,
    biome_set_ids: HashMap<BiomeMask, BiomeMaskId>,
    randoms: Vec<PositionalRandom>,
    random_ids: HashMap<ResourceLocationBuf, RandomId>,
    veins: Vec<OreVein>,
    rule_stack: Vec<ResourceLocationBuf>,
    condition_stack: Vec<ResourceLocationBuf>,
}

impl<'r, BlockFn, BiomeFn> Builder<'_, 'r, BlockFn, BiomeFn>
where
    BlockFn: ?Sized + Fn(&BlockState) -> Option<VoxelId>,
    BiomeFn:
        ?Sized + Fn(&KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>) -> Option<Vec<u16>>,
{
    fn rule(&mut self, holder: &'r MaterialRuleHolder) -> Result<(), CompileError> {
        let depth = self.rule_stack.len();
        let rule = self.resolve_rule(holder)?;
        match rule {
            MaterialRule::Block { result_state } => {
                let state = self.block(result_state)?;
                self.tape.push(Op::Block { state });
            }
            MaterialRule::Sequence { sequence } => {
                for member in sequence {
                    self.rule(member)?;
                }
            }
            MaterialRule::Condition { if_true, then_run } => {
                let (condition, _) = self.condition(if_true)?;
                let guard = self.tape.len();
                self.tape.push(Op::Guard {
                    condition,
                    skip_to: 0,
                });
                self.rule(then_run)?;
                let end = self.tape.len() as u32;
                if let Some(Op::Guard { skip_to, .. }) = self.tape.get_mut(guard) {
                    *skip_to = end;
                }
            }
            MaterialRule::Bandlands => self.tape.push(Op::Bandlands),
            MaterialRule::OreVein {
                ore_block,
                raw_ore_block,
                filler_block,
                raw_ore_chance,
                density,
                richness,
                filler_gap,
            } => {
                let vein = OreVein {
                    ore: self.block(ore_block)?,
                    raw_ore: self.block(raw_ore_block)?,
                    filler: self.block(filler_block)?,
                    raw_ore_chance: raw_ore_chance.0 as f32,
                    density: self.router.add_root(density)?,
                    richness: self.router.add_root(richness)?,
                    filler_gap: self.router.add_root(filler_gap)?,
                    random: self.random(&rl!("minecraft:ore").to_buf()),
                };
                let id = self.veins.len() as VeinId;
                self.veins.push(vein);
                self.tape.push(Op::OreVein { vein: id });
            }
        }
        self.rule_stack.truncate(depth);
        Ok(())
    }

    fn resolve_rule(
        &mut self,
        holder: &'r MaterialRuleHolder,
    ) -> Result<&'r MaterialRule, CompileError> {
        let rules = self.inputs.rules;
        let mut holder = holder;
        loop {
            match holder {
                MaterialRuleHolder::Owned(rule) => return Ok(rule),
                MaterialRuleHolder::Reference(id) => {
                    if self.rule_stack.contains(id) {
                        return Err(CompileError::ReferenceCycle(id.as_str().to_string()));
                    }
                    self.rule_stack.push(id.clone());
                    holder = rules
                        .get(id)
                        .ok_or_else(|| CompileError::UnknownRule(id.as_str().to_string()))?;
                }
            }
        }
    }

    fn condition(
        &mut self,
        holder: &'r MaterialConditionHolder,
    ) -> Result<(CondId, Scope), CompileError> {
        let depth = self.condition_stack.len();
        let condition = self.resolve_condition(holder)?;
        let (kind, scope) = match condition {
            MaterialCondition::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            } => (
                Condition::StoneDepth {
                    offset: *offset,
                    add_surface_depth: *add_surface_depth,
                    secondary_depth_range: *secondary_depth_range,
                    ceiling: matches!(surface_type, CaveSurface::Ceiling),
                },
                Scope::Y,
            ),
            MaterialCondition::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => (
                Condition::Water {
                    offset: *offset,
                    surface_depth_multiplier: *surface_depth_multiplier,
                    add_stone_depth: *add_stone_depth,
                },
                Scope::Y,
            ),
            MaterialCondition::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => (
                Condition::YAbove {
                    anchor: anchor.resolve_y(self.height),
                    surface_depth_multiplier: *surface_depth_multiplier,
                    add_stone_depth: *add_stone_depth,
                },
                Scope::Y,
            ),
            MaterialCondition::Biome { biome_is } => (
                Condition::Biome {
                    set: self.biome_set(biome_is)?,
                },
                Scope::Y,
            ),
            MaterialCondition::NoiseThreshold {
                noise,
                min_threshold,
                max_threshold,
                is_3d,
            } => {
                let dims = NoiseDims::of_flag(*is_3d);
                (
                    Condition::NoiseThreshold {
                        noise: self.noise(noise, dims)?.noise,
                        min: *min_threshold,
                        max: *max_threshold,
                        dims,
                    },
                    match dims {
                        NoiseDims::Volumetric => Scope::Y,
                        NoiseDims::Planar => Scope::Xz,
                    },
                )
            }
            MaterialCondition::VerticalGradient {
                random_name,
                true_at_and_below,
                false_at_and_above,
            } => (
                Condition::VerticalGradient {
                    random: self.random(random_name),
                    true_at_and_below: true_at_and_below.resolve_y(self.height),
                    false_at_and_above: false_at_and_above.resolve_y(self.height),
                },
                Scope::Y,
            ),
            MaterialCondition::Steep => (Condition::Steep, Scope::Xz),
            MaterialCondition::Hole => (Condition::Hole, Scope::Xz),
            MaterialCondition::AbovePreliminarySurface => {
                (Condition::AbovePreliminarySurface, Scope::Y)
            }
            MaterialCondition::Not { invert } => {
                let (inner, scope) = self.condition(invert)?;
                (Condition::Not(inner), scope)
            }
            MaterialCondition::Temperature => {
                return Err(CompileError::UnsupportedCondition("temperature"));
            }
        };
        self.condition_stack.truncate(depth);
        Ok((self.intern(kind, scope), scope))
    }

    fn resolve_condition(
        &mut self,
        holder: &'r MaterialConditionHolder,
    ) -> Result<&'r MaterialCondition, CompileError> {
        let registry = self.inputs.conditions;
        let mut holder = holder;
        loop {
            match holder {
                MaterialConditionHolder::Owned(condition) => return Ok(condition),
                MaterialConditionHolder::Reference(id) => {
                    if self.condition_stack.contains(id) {
                        return Err(CompileError::ReferenceCycle(id.as_str().to_string()));
                    }
                    self.condition_stack.push(id.clone());
                    holder = registry
                        .get(id)
                        .ok_or_else(|| CompileError::UnknownCondition(id.as_str().to_string()))?;
                }
            }
        }
    }

    fn intern(&mut self, kind: Condition, scope: Scope) -> CondId {
        if let Some(&id) = self.interned.get(&kind) {
            return id;
        }
        let id = self.conditions.len() as CondId;
        self.interned.insert(kind.clone(), id);
        self.conditions.push(CompiledCondition { kind, scope });
        id
    }

    fn block(&mut self, state: &BlockState) -> Result<VoxelId, CompileError> {
        (self.inputs.block)(state)
            .ok_or_else(|| CompileError::UnknownBlockState(state.name.as_str().to_string()))
    }

    fn biome_set(
        &mut self,
        set: &KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>,
    ) -> Result<BiomeMaskId, CompileError> {
        let ids = (self.inputs.biomes)(set)
            .ok_or_else(|| CompileError::UnknownBiomes(format!("{set:?}")))?;
        let mask = BiomeMask::new(&ids);
        if let Some(&id) = self.biome_set_ids.get(&mask) {
            return Ok(id);
        }
        let id = self.biome_sets.len() as BiomeMaskId;
        self.biome_set_ids.insert(mask.clone(), id);
        self.biome_sets.push(mask);
        Ok(id)
    }

    fn noise(
        &mut self,
        id: &ResourceLocationBuf,
        dims: NoiseDims,
    ) -> Result<InternedNoise, CompileError> {
        if let Some(&noise) = self.noise_ids.get(&(id.clone(), dims))
            && let Some(&sampler) = self.noises.get(noise as usize)
        {
            return Ok(InternedNoise { noise, sampler });
        }
        let sampler = self
            .router
            .noise_sampler(&NoiseHolder::Reference(id.clone()))?;
        let noise = self.noises.len() as NoiseId;
        self.noises.push(sampler);
        self.noise_ids.insert((id.clone(), dims), noise);
        Ok(InternedNoise { noise, sampler })
    }

    fn random(&mut self, name: &ResourceLocationBuf) -> RandomId {
        if let Some(&id) = self.random_ids.get(name) {
            return id;
        }
        let id = self.randoms.len() as RandomId;
        self.randoms.push(PositionalRandom::of(
            &self.router.hashed_random(name.as_str()),
        ));
        self.random_ids.insert(name.clone(), id);
        id
    }

    fn clay_bands(&mut self) -> Result<[VoxelId; CLAY_BAND_COUNT], CompileError> {
        let colours = ClayBandColours {
            terracotta: self.named_block("terracotta")?,
            orange: self.named_block("orange_terracotta")?,
            yellow: self.named_block("yellow_terracotta")?,
            brown: self.named_block("brown_terracotta")?,
            red: self.named_block("red_terracotta")?,
            white: self.named_block("white_terracotta")?,
            light_gray: self.named_block("light_gray_terracotta")?,
        };
        let mut random = self.router.hashed_random("minecraft:clay_bands");
        Ok(generate_clay_bands(&mut random, &colours))
    }

    fn named_block(&mut self, name: &str) -> Result<VoxelId, CompileError> {
        let state = BlockState::minecraft(name)
            .map_err(|error| CompileError::UnknownBlockState(error.to_string()))?;
        self.block(&state)
    }

    fn blocks_with_fallback(&self, blocks: RouterBlocks) -> RouterBlocks {
        match fallback_block(&self.tape) {
            Some(default_block) => RouterBlocks {
                default_block,
                ..blocks
            },
            None => blocks,
        }
    }

    fn finish(
        mut self,
        blocks: RouterBlocks,
    ) -> Result<(NoiseTerrain, MaterialProgram), CompileError> {
        let [
            surface,
            surface_secondary,
            clay_bands_offset,
            badlands_pillar,
            badlands_pillar_roof,
            badlands_surface,
            iceberg_pillar,
            iceberg_pillar_roof,
            iceberg_surface,
        ] = SURFACE_NOISE_NAMES.map(|name| name.location().to_buf());
        let surface_noises = [
            self.noise(&surface, NoiseDims::Planar)?,
            self.noise(&surface_secondary, NoiseDims::Planar)?,
            self.noise(&clay_bands_offset, NoiseDims::Planar)?,
            self.noise(&badlands_pillar, NoiseDims::Planar)?,
            self.noise(&badlands_pillar_roof, NoiseDims::Planar)?,
            self.noise(&badlands_surface, NoiseDims::Planar)?,
            self.noise(&iceberg_pillar, NoiseDims::Planar)?,
            self.noise(&iceberg_pillar_roof, NoiseDims::Planar)?,
            self.noise(&iceberg_surface, NoiseDims::Planar)?,
        ];
        let clay_bands = self.clay_bands()?;
        let noise_random = PositionalRandom::of(&self.router.positional_random());
        let noise_bands = NoiseBands::compile(&self.tape, &self.conditions);
        let terrain = self.router.build(blocks)?;
        let vein_bounds: Box<[CellBounds]> = self
            .veins
            .iter()
            .map(|vein| terrain.router.root_cell_bounds(vein.density))
            .collect();
        let vein_grids = vein_bounds
            .iter()
            .map(|bounds| {
                bounds
                    .cell_size()
                    .and_then(|cell| VeinGrid::cells(cell, terrain.router.noise.height))
            })
            .collect();
        let height = terrain.router.noise.height;
        let vein_column =
            VeinGrid::column(height).ok_or(CompileError::UnsupportedHeight(height))?;
        let material = MaterialProgram {
            tape: self.tape.into_boxed_slice(),
            conditions: self.conditions.into_boxed_slice(),
            noises: self.noises.into_boxed_slice(),
            biome_sets: self.biome_sets.into_boxed_slice(),
            veins: self.veins.into_boxed_slice(),
            randoms: self.randoms.into_boxed_slice(),
            noise_random,
            clay_bands,
            surface_noises,
            vein_bounds,
            vein_grids,
            vein_column,
            noise_bands,
            #[cfg(test)]
            noise_ids: self.noise_ids,
            #[cfg(test)]
            random_ids: self.random_ids,
        };
        Ok((terrain, material))
    }
}

struct ClayBandColours {
    terracotta: VoxelId,
    orange: VoxelId,
    yellow: VoxelId,
    brown: VoxelId,
    red: VoxelId,
    white: VoxelId,
    light_gray: VoxelId,
}

fn generate_clay_bands(
    random: &mut RandomSource,
    colours: &ClayBandColours,
) -> [VoxelId; CLAY_BAND_COUNT] {
    let mut bands = [colours.terracotta; CLAY_BAND_COUNT];
    let count = CLAY_BAND_COUNT as i32;

    let mut i = 0;
    while i < count {
        i += random.next_i32_bound(5) + 1;
        if i < count
            && let Some(band) = bands.get_mut(i as usize)
        {
            *band = colours.orange;
        }
        i += 1;
    }

    make_bands(random, &mut bands, 1, colours.yellow);
    make_bands(random, &mut bands, 2, colours.brown);
    make_bands(random, &mut bands, 1, colours.red);

    let white_bands = random.next_int_between_inclusive(9, 15);
    let mut drawn = 0;
    let mut start = 0;
    while drawn < white_bands && start < count {
        if let Some(band) = bands.get_mut(start as usize) {
            *band = colours.white;
        }
        if start - 1 > 0
            && random.next_bool()
            && let Some(band) = bands.get_mut(start as usize - 1)
        {
            *band = colours.light_gray;
        }
        if start + 1 < count
            && random.next_bool()
            && let Some(band) = bands.get_mut(start as usize + 1)
        {
            *band = colours.light_gray;
        }
        drawn += 1;
        start += random.next_i32_bound(16) + 4;
    }

    bands
}

fn make_bands(random: &mut RandomSource, bands: &mut [VoxelId], base_width: i32, state: VoxelId) {
    let count = random.next_int_between_inclusive(6, 15);
    for _ in 0..count {
        let width = base_width + random.next_i32_bound(3);
        let start = random.next_i32_bound(bands.len() as i32);
        for p in 0..width {
            let Some(band) = bands.get_mut((start + p) as usize) else {
                break;
            };
            *band = state;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mcrs_minecraft_random::RandomAlgorithm;
    pub(crate) const TEST_BLOCKS: RouterBlocks = RouterBlocks {
        default_block: VoxelId(1),
        default_fluid: VoxelId(2),
        water: VoxelId(2),
        lava: VoxelId(3),
    };

    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_minecraft_worldgen_density::program::Workspace;
    use mcrs_minecraft_worldgen_fixtures::registry;
    use std::collections::BTreeSet;

    pub(crate) fn material_corpus() -> (
        BTreeMap<ResourceLocationBuf, MaterialRuleHolder>,
        BTreeMap<ResourceLocationBuf, MaterialConditionHolder>,
    ) {
        (registry("material_rule"), registry("material_condition"))
    }

    pub(crate) fn resolve_block(state: &BlockState) -> Option<VoxelId> {
        Some(VoxelId(hash_id(state.name.as_str()) as u16))
    }

    pub(crate) fn biome_ids(
        set: &KeySet<mcrs_minecraft_worldgen_key::registry_keys::Biome>,
    ) -> Option<Vec<u16>> {
        let id = |name: &ResourceLocationBuf| (hash_id(name.as_str()) % 64) as u16;
        Some(match set {
            KeySet::Tag(tag) => vec![id(tag.location()), (id(tag.location()) + 1) % 64],
            KeySet::List(keys) => keys.iter().map(|key| id(key.location())).collect(),
        })
    }

    fn hash_id(name: &str) -> u32 {
        name.bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        })
    }

    pub(crate) fn settings(name: &str) -> NoiseGeneratorSettings {
        mcrs_minecraft_worldgen_fixtures::read(
            "noise_settings",
            &ResourceLocationBuf::minecraft(name).unwrap(),
        )
    }

    pub(crate) fn build(
        name: &str,
    ) -> (
        mcrs_minecraft_worldgen_density_router::NoiseRouter,
        MaterialProgram,
    ) {
        let (rules, conditions) = material_corpus();
        let inputs = MaterialInputs {
            rules: &rules,
            conditions: &conditions,
            block: &resolve_block,
            biomes: &biome_ids,
        };
        build_router_and_material(
            &settings(name),
            &registry("density_function"),
            &registry("noise"),
            42,
            RouterBuild::default(),
            TEST_BLOCKS,
            &inputs,
        )
        .map_or_else(
            |e| panic!("{name}: {e}"),
            |(terrain, material)| (terrain.router, material),
        )
    }

    #[test]
    fn every_guard_jumps_to_the_end_of_its_own_subtree() {
        let (_, material) = build("overworld");
        let tape = &material.tape[..];
        fn walk(tape: &[Op], mut pc: usize, end: usize) {
            while pc < end {
                match tape[pc] {
                    Op::Guard { skip_to, .. } => {
                        let skip_to = skip_to as usize;
                        assert!(
                            skip_to > pc && skip_to <= end,
                            "guard at {pc} jumps to {skip_to}, outside [{pc}, {end}]"
                        );
                        walk(tape, pc + 1, skip_to);
                        pc = skip_to;
                    }
                    _ => pc += 1,
                }
            }
            assert_eq!(pc, end, "a subtree overshot its end at {end}");
        }
        walk(tape, 0, tape.len());
        assert!(tape.iter().any(|op| matches!(op, Op::Guard { .. })));
    }

    #[test]
    fn the_shared_condition_files_intern_to_one_id_each() {
        let (_, material) = build("overworld");

        let kind_of = |id: CondId| &material.conditions[id as usize].kind;
        let interned = |wanted: fn(&Condition) -> bool| {
            material
                .conditions
                .iter()
                .filter(|condition| wanted(&condition.kind))
                .count()
        };
        let guards_on = |wanted: fn(&Condition) -> bool| {
            material
                .tape
                .iter()
                .filter(|op| match op {
                    Op::Guard { condition, .. } => match kind_of(*condition) {
                        Condition::Not(inner) => wanted(kind_of(*inner)),
                        other => wanted(other),
                    },
                    _ => false,
                })
                .count()
        };

        let stone_depths = interned(|c| matches!(c, Condition::StoneDepth { .. }));
        let waters = interned(|c| matches!(c, Condition::Water { .. }));
        assert!(stone_depths <= 6, "{stone_depths} stone_depth conditions");
        assert!(waters <= 2, "{waters} water conditions");
        assert!(
            guards_on(|c| matches!(c, Condition::StoneDepth { .. } | Condition::Water { .. }))
                >= 3 * (stone_depths + waters),
            "the shared conditions are not shared often enough for this to prove anything"
        );

        let guards = material
            .tape
            .iter()
            .filter(|op| matches!(op, Op::Guard { .. }))
            .count();
        assert!(
            material.conditions.len() * 2 < guards,
            "{} conditions for {guards} guards is not interning",
            material.conditions.len()
        );

        let distinct: BTreeSet<_> = material
            .conditions
            .iter()
            .map(|condition| format!("{:?}", condition.kind))
            .collect();
        assert_eq!(
            distinct.len(),
            material.conditions.len(),
            "two condition slots hold the same structure"
        );
    }

    #[test]
    fn each_condition_kind_carries_the_scope_the_design_assigns_it() {
        let (_, material) = build("overworld");
        assert!(!material.conditions.is_empty());
        for condition in &material.conditions {
            let expected = match &condition.kind {
                Condition::Steep | Condition::Hole => Scope::Xz,
                Condition::NoiseThreshold { dims, .. } => match dims {
                    NoiseDims::Volumetric => Scope::Y,
                    NoiseDims::Planar => Scope::Xz,
                },
                Condition::StoneDepth { .. }
                | Condition::Water { .. }
                | Condition::YAbove { .. }
                | Condition::Biome { .. }
                | Condition::VerticalGradient { .. }
                | Condition::AbovePreliminarySurface => Scope::Y,
                Condition::Not(inner) => material.conditions[*inner as usize].scope,
            };
            assert_eq!(
                condition.scope, expected,
                "wrong scope for {:?}",
                condition.kind
            );
        }

        let has_3d = material.conditions.iter().any(|c| {
            matches!(
                c.kind,
                Condition::NoiseThreshold {
                    dims: NoiseDims::Volumetric,
                    ..
                }
            )
        });
        let has_2d = material.conditions.iter().any(|c| {
            matches!(
                c.kind,
                Condition::NoiseThreshold {
                    dims: NoiseDims::Planar,
                    ..
                }
            )
        });
        assert!(
            has_2d && has_3d,
            "the corpus has both noise_threshold forms"
        );
        assert!(
            material
                .conditions
                .iter()
                .any(|c| matches!(c.kind, Condition::AbovePreliminarySurface)),
            "the overworld rule uses above_preliminary_surface"
        );
    }

    #[test]
    fn every_vein_density_function_is_a_root_and_samples() {
        let (router, material) = build("overworld");
        assert_eq!(material.veins.len(), 2, "copper and iron");

        let mut workspace = Workspace::new();
        let volume = SampleGrid::point(IVec3::new(9, 40, -13));
        let mut out = [0.0f32];
        for vein in &material.veins {
            for root in [vein.density, vein.richness, vein.filler_gap] {
                assert!(root >= 8, "vein roots come after the eight terrain roots");
                router.fill_roots(&mut workspace, &volume, &[root], &mut out);
                assert!(out[0].is_finite(), "root {root} is not finite");
            }
        }
    }

    #[test]
    fn the_band_table_matches_the_reference_draw_order() {
        let colours = ClayBandColours {
            terracotta: VoxelId(0),
            orange: VoxelId(1),
            yellow: VoxelId(2),
            brown: VoxelId(3),
            red: VoxelId(4),
            white: VoxelId(5),
            light_gray: VoxelId(6),
        };
        for (seed, expected) in [
            (
                0i64,
                "540000222000100650133301054401000401334433563300010004406560100000100333101651222000145601050001500100010100001000100012220101220333044122240331010022203301033121010333001004440001001002200330",
            ),
            (
                1,
                "560000100014465400000100000122445633100051000010005033302200065004100010200334401533430100500100100026560065633000133000100001440033301330401000001010044400101000001410100000101010004400104410",
            ),
            (
                123,
                "560101004445603656001000041656102256010033010010001562444365004015100000100103322053331025200222001033365041001000001522000444300010001056220100000121001000010001224410100033144400001010022101",
            ),
            (
                -42,
                "510033561001333300105133300056033330122222205100001001440654010050142256010101000501000444443332203356102225022200330522206561000651000010222001000105010000101010001010044100000133333333333222",
            ),
            (
                5217580947566544282,
                "500010533010050334440133330102265124400010000010100561001000001000656000101014443330056220010065220105644222651022222225000100100105001003331044400010000122201010010000133300200144401000440001",
            ),
        ] {
            let mut random = RandomSource::new(seed as u64, RandomAlgorithm::Legacy);
            let bands = generate_clay_bands(&mut random, &colours);
            let drawn: String = bands.iter().map(|state| state.0.to_string()).collect();
            assert_eq!(drawn, expected, "seed {seed}");
        }
    }

    #[test]
    fn a_biome_set_folds_over_the_columns_biomes() {
        let mask = BiomeMask::new(&[3, 70]);
        assert_eq!(mask.fold([3, 70]), Tri::Always);
        assert_eq!(mask.fold([3, 4]), Tri::Maybe);
        assert_eq!(mask.fold([4, 5]), Tri::Never);
        assert_eq!(mask.fold([]), Tri::Never);
        assert!(!mask.contains(4096));
    }

    fn compile_alone(
        rule: &str,
        block: &dyn Fn(&BlockState) -> Option<VoxelId>,
    ) -> Result<(), CompileError> {
        let (mut rules, conditions) = material_corpus();
        rules.insert(
            rl!("minecraft:overworld").to_buf(),
            serde_json::from_str(rule).unwrap(),
        );
        let inputs = MaterialInputs {
            rules: &rules,
            conditions: &conditions,
            block,
            biomes: &biome_ids,
        };
        build_router_and_material(
            &settings("overworld"),
            &registry("density_function"),
            &registry("noise"),
            42,
            RouterBuild::default(),
            TEST_BLOCKS,
            &inputs,
        )
        .map(|_| ())
    }

    #[test]
    fn a_rule_that_references_itself_is_a_cycle() {
        let error = compile_alone(
            r#"{"type":"minecraft:sequence","sequence":["minecraft:overworld"]}"#,
            &resolve_block,
        )
        .unwrap_err();
        assert!(
            matches!(error, CompileError::ReferenceCycle(_)),
            "{error:?}"
        );
    }

    #[test]
    fn the_nine_surface_noises_are_interned_and_present() {
        let (router, material) = build("overworld");
        let ids = [
            SurfaceNoise::Surface,
            SurfaceNoise::SurfaceSecondary,
            SurfaceNoise::ClayBandsOffset,
            SurfaceNoise::BadlandsPillar,
            SurfaceNoise::BadlandsPillarRoof,
            SurfaceNoise::BadlandsSurface,
            SurfaceNoise::IcebergPillar,
            SurfaceNoise::IcebergPillarRoof,
            SurfaceNoise::IcebergSurface,
        ]
        .map(|noise| material.surface_noise(noise));
        assert_eq!(
            ids.iter().collect::<BTreeSet<_>>().len(),
            9,
            "nine distinct samplers"
        );
        for id in ids {
            assert!(
                material
                    .noise(&router, id)
                    .unwrap()
                    .get(1.0, 2.0, 3.0)
                    .is_finite()
            );
        }

        let threshold = material.conditions.iter().find_map(|c| match c.kind {
            Condition::NoiseThreshold { noise, .. }
                if noise == material.surface_noise(SurfaceNoise::Surface) =>
            {
                Some(noise)
            }
            _ => None,
        });
        assert!(threshold.is_some(), "surface is shared with a threshold");
    }

    #[test]
    fn a_missing_noise_is_a_compile_error() {
        let (rules, conditions) = material_corpus();
        let inputs = MaterialInputs {
            rules: &rules,
            conditions: &conditions,
            block: &resolve_block,
            biomes: &biome_ids,
        };
        let error = build_router_and_material(
            &settings("overworld"),
            &registry("density_function"),
            &BTreeMap::new(),
            42,
            RouterBuild::default(),
            TEST_BLOCKS,
            &inputs,
        )
        .map(|_| ())
        .expect_err("an empty noise registry cannot compile the surface noises");
        assert!(matches!(error, CompileError::UnknownNoise(_)), "{error:?}");
    }
}
