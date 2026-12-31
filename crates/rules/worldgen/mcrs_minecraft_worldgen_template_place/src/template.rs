use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_core::{Axis, Direction};
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_numeric::remap_clamped;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::{Random, block_pos_seed, shuffled};
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKey};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::compile::{
    BlockResolver, FeatureCompileError, StateQuery, compile_rule, state_of, states_of,
};
use mcrs_minecraft_worldgen_feature::placer::{Reach, Rule, Site, WorldGenVolume, WorldStates};
use mcrs_minecraft_worldgen_feature::proto::{
    LinearPos, PosRuleTest, ProcessorRule, RuleBlockEntityModifier, StructureProcessor,
};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_feature::template::{
    FinalState, FrozenBlockEntity, FrozenTemplate, JigsawBlock, transform,
};
use mcrs_voxel::{BlockPos, BoundingBox};

use crate::entity::GeneratedEntity;
use mcrs_minecraft_block_entity::{SavedBlockEntity, is_loot_container};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Debug, Clone, PartialEq)]
pub struct PosRule {
    pub linear: LinearPos,
    pub axis: Option<Axis>,
}

impl PosRule {
    fn test<R: Random>(&self, world_pos: IVec3, reference: IVec3, rng: &mut R) -> bool {
        let dist = match self.axis {
            None => (world_pos - reference).abs().element_sum(),
            Some(axis) => (world_pos - reference).abs()[axis as usize],
        };
        let l = &self.linear;
        rng.next_f32()
            <= remap_clamped(
                dist as f32,
                l.min_dist as f32,
                l.max_dist as f32,
                l.min_chance as f32,
                l.max_chance as f32,
            )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppendLoot {
    pub loot_table: String,
}

impl AppendLoot {
    fn apply(
        &self,
        kind: Option<BlockEntityType>,
        rng: &mut LegacyRandom,
        held: &mut Option<FrozenBlockEntity>,
    ) {
        let takes_table = kind
            .is_some_and(|kind| is_loot_container(kind) || kind == BlockEntityType::BrushableBlock);
        if !takes_table {
            return;
        }
        let compound = &mut held.get_or_insert_default().compound;
        put_loot_table(compound, self.loot_table.clone(), rng.next_java_long());
    }
}

pub fn put_loot_table(compound: &mut NbtCompound, table: String, seed: i64) {
    compound.retain(|key, _| !["Items", "item", "LootTableSeed"].contains(&key));
    compound.insert("LootTable", table);
    if seed != 0 {
        compound.insert("LootTableSeed", seed);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledRule {
    pub input: Rule,
    pub location: Rule,
    pub position: Option<PosRule>,
    pub output: VoxelId,
    pub modifier: Option<AppendLoot>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CompiledProcessor {
    BlockIgnore(StateMask),
    JigsawReplacement {
        jigsaw: StateMask,
    },
    Rule(Vec<CompiledRule>),
    ProtectedBlocks(StateMask),
    BlockRot {
        rottable: Option<StateMask>,
        integrity: f32,
    },
    Gravity {
        heightmap: HeightmapName,
        offset: i32,
    },
    Capped {
        delegate: Box<CompiledProcessor>,
        limit: IntProvider,
        world_seed: i64,
    },
    BlockAge(BlockAgeTables),
    BlackstoneReplace(Vec<(StateMask, VoxelId)>),
    LavaSubmergedBlock {
        full_outline: StateMask,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockAgeTables {
    pub mossiness: f32,
    pub full_stone: StateMask,
    pub stairs: StateMask,
    pub slabs: StateMask,
    pub walls: StateMask,
    pub obsidian: StateMask,
    pub cracked_stone_bricks: VoxelId,
    pub mossy_stone_bricks: VoxelId,
    pub stone_brick_stairs: VoxelId,
    pub mossy_stone_brick_stairs: VoxelId,
    pub stone_slab: VoxelId,
    pub stone_brick_slab: VoxelId,
    pub mossy_stone_brick_slab: VoxelId,
    pub mossy_stone_brick_wall: VoxelId,
    pub crying_obsidian: VoxelId,
}

impl BlockAgeTables {
    fn age<R: Random>(&self, world: &WorldStates, state: VoxelId, rng: &mut R) -> Option<VoxelId> {
        let id = state.0 as usize;
        if self.full_stone.contains(id) {
            if rng.next_f32() >= 0.5 {
                return None;
            }
            let non_mossy = [
                self.cracked_stone_bricks,
                random_facing_stairs(world, self.stone_brick_stairs, rng),
            ];
            let mossy = [
                self.mossy_stone_bricks,
                random_facing_stairs(world, self.mossy_stone_brick_stairs, rng),
            ];
            Some(self.pick(rng, non_mossy, mossy))
        } else if self.stairs.contains(id) {
            if rng.next_f32() >= 0.5 {
                return None;
            }
            let mossy = [
                world.with_properties_of(self.mossy_stone_brick_stairs, state),
                self.mossy_stone_brick_slab,
            ];
            Some(self.pick(rng, [self.stone_slab, self.stone_brick_slab], mossy))
        } else if self.slabs.contains(id) {
            (rng.next_f32() < self.mossiness)
                .then(|| world.with_properties_of(self.mossy_stone_brick_slab, state))
        } else if self.walls.contains(id) {
            (rng.next_f32() < self.mossiness)
                .then(|| world.with_properties_of(self.mossy_stone_brick_wall, state))
        } else if self.obsidian.contains(id) {
            (rng.next_f32() < 0.15).then_some(self.crying_obsidian)
        } else {
            None
        }
    }

    fn pick<R: Random>(
        &self,
        rng: &mut R,
        non_mossy: [VoxelId; 2],
        mossy: [VoxelId; 2],
    ) -> VoxelId {
        let from = if rng.next_f32() < self.mossiness {
            mossy
        } else {
            non_mossy
        };
        let [first, second] = from;
        if rng.next_i32_bound(2) == 0 {
            first
        } else {
            second
        }
    }
}

fn random_facing_stairs<R: Random>(world: &WorldStates, stairs: VoxelId, rng: &mut R) -> VoxelId {
    let facing = Direction::HORIZONTAL
        .get(rng.next_i32_bound(4) as usize)
        .copied()
        .unwrap_or(Direction::North);
    let half = if rng.next_i32_bound(2) == 0 {
        "top"
    } else {
        "bottom"
    };
    let Some(layout) = world.layout_of(stairs) else {
        return stairs;
    };
    let out = layout.try_set(stairs, "facing", facing.name());
    layout.try_set(out, "half", half)
}

const BLACKSTONE_REPLACEMENTS: [(Block, Block); 23] = [
    (Block::Cobblestone, Block::Blackstone),
    (Block::MossyCobblestone, Block::Blackstone),
    (Block::Stone, Block::PolishedBlackstone),
    (Block::StoneBricks, Block::PolishedBlackstoneBricks),
    (Block::MossyStoneBricks, Block::PolishedBlackstoneBricks),
    (Block::CobblestoneStairs, Block::BlackstoneStairs),
    (Block::MossyCobblestoneStairs, Block::BlackstoneStairs),
    (Block::StoneStairs, Block::PolishedBlackstoneStairs),
    (
        Block::StoneBrickStairs,
        Block::PolishedBlackstoneBrickStairs,
    ),
    (
        Block::MossyStoneBrickStairs,
        Block::PolishedBlackstoneBrickStairs,
    ),
    (Block::CobblestoneSlab, Block::BlackstoneSlab),
    (Block::MossyCobblestoneSlab, Block::BlackstoneSlab),
    (Block::SmoothStoneSlab, Block::PolishedBlackstoneSlab),
    (Block::StoneSlab, Block::PolishedBlackstoneSlab),
    (Block::StoneBrickSlab, Block::PolishedBlackstoneBrickSlab),
    (
        Block::MossyStoneBrickSlab,
        Block::PolishedBlackstoneBrickSlab,
    ),
    (Block::StoneBrickWall, Block::PolishedBlackstoneBrickWall),
    (
        Block::MossyStoneBrickWall,
        Block::PolishedBlackstoneBrickWall,
    ),
    (Block::CobblestoneWall, Block::BlackstoneWall),
    (Block::MossyCobblestoneWall, Block::BlackstoneWall),
    (
        Block::ChiseledStoneBricks,
        Block::ChiseledPolishedBlackstone,
    ),
    (
        Block::CrackedStoneBricks,
        Block::CrackedPolishedBlackstoneBricks,
    ),
    (Block::IronBars, Block::IronChain),
];

pub type CompiledChain = Vec<CompiledProcessor>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainKind {
    Piece {
        projection: Projection,
        legacy: bool,
    },
    Feature,
}

pub fn block_mask(
    blocks: &impl BlockResolver,
    list: &[Block],
) -> Result<StateMask, FeatureCompileError> {
    let names: Vec<ResourceLocationBuf> =
        list.iter().map(|block| block.location().into()).collect();
    states_of(blocks, StateQuery::Names(&names))
}

pub fn state(
    blocks: &impl BlockResolver,
    block: Block,
    properties: &[(&str, &str)],
) -> Result<VoxelId, FeatureCompileError> {
    state_of(
        blocks,
        &BlockState {
            name: block.location().to_buf(),
            properties: (!properties.is_empty()).then(|| {
                properties
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.to_string()))
                    .collect()
            }),
        },
    )
}

pub fn compile_chain(
    list: &[StructureProcessor],
    kind: ChainKind,
    blocks: &impl BlockResolver,
    world_seed: i64,
) -> Result<CompiledChain, FeatureCompileError> {
    let mut processors = Vec::with_capacity(list.len() + 3);
    if let ChainKind::Piece { legacy, .. } = kind {
        if !legacy {
            processors.push(CompiledProcessor::BlockIgnore(block_mask(
                blocks,
                &[Block::StructureBlock],
            )?));
        }
        processors.push(CompiledProcessor::JigsawReplacement {
            jigsaw: block_mask(blocks, &[Block::Jigsaw])?,
        });
    }
    for (index, processor) in list.iter().enumerate() {
        if let Some(compiled) = compile_processor(processor, blocks, world_seed)
            .map_err(|e| e.within(format!("processor {index}")))?
        {
            processors.push(compiled);
        }
    }
    if let ChainKind::Piece { projection, legacy } = kind {
        if projection == Projection::TerrainMatching {
            processors.push(CompiledProcessor::Gravity {
                heightmap: HeightmapName::WorldSurfaceWg,
                offset: -1,
            });
        }
        if legacy {
            processors.push(CompiledProcessor::BlockIgnore(block_mask(
                blocks,
                &[Block::Air, Block::StructureBlock],
            )?));
        }
    }
    Ok(processors)
}

fn compile_processor(
    processor: &StructureProcessor,
    blocks: &impl BlockResolver,
    world_seed: i64,
) -> Result<Option<CompiledProcessor>, FeatureCompileError> {
    use StructureProcessor::{
        BlackstoneReplace, BlockAge, BlockIgnore, BlockRot, Capped, Gravity, JigsawReplacement,
        LavaSubmergedBlock, Nop, ProtectedBlocks, Rule,
    };
    Ok(Some(match processor {
        Nop => return Ok(None),
        BlockIgnore { blocks: states } => CompiledProcessor::BlockIgnore(states_of(
            blocks,
            StateQuery::Names(
                &states
                    .iter()
                    .map(|state| state.name.clone())
                    .collect::<Vec<_>>(),
            ),
        )?),
        JigsawReplacement => CompiledProcessor::JigsawReplacement {
            jigsaw: block_mask(blocks, &[Block::Jigsaw])?,
        },
        Rule { rules } => CompiledProcessor::Rule(
            rules
                .iter()
                .map(|rule| compile_processor_rule(rule, blocks))
                .collect::<Result<_, _>>()?,
        ),
        ProtectedBlocks { value } => {
            CompiledProcessor::ProtectedBlocks(states_of(blocks, StateQuery::Blocks(value))?)
        }
        BlockRot {
            rottable_blocks,
            integrity,
        } => CompiledProcessor::BlockRot {
            rottable: rottable_blocks
                .as_ref()
                .map(|set| states_of(blocks, StateQuery::Blocks(set)))
                .transpose()?,
            integrity: integrity.0 as f32,
        },
        Gravity { heightmap, offset } => CompiledProcessor::Gravity {
            heightmap: heightmap.unwrap_or(HeightmapName::WorldSurfaceWg),
            offset: *offset,
        },
        Capped { delegate, limit } => CompiledProcessor::Capped {
            delegate: Box::new(
                compile_processor(delegate, blocks, world_seed)?
                    .unwrap_or(CompiledProcessor::Rule(Vec::new())),
            ),
            limit: limit.clone(),
            world_seed,
        },
        BlackstoneReplace => CompiledProcessor::BlackstoneReplace(
            BLACKSTONE_REPLACEMENTS
                .iter()
                .map(|&(from, to)| Ok((block_mask(blocks, &[from])?, state(blocks, to, &[])?)))
                .collect::<Result<_, FeatureCompileError>>()?,
        ),
        BlockAge { mossiness } => {
            let tag = |tag: TagKey<'static, Block>| {
                states_of(blocks, StateQuery::BlockTag(&tag.location().to_buf()))
            };
            CompiledProcessor::BlockAge(BlockAgeTables {
                mossiness: *mossiness as f32,
                full_stone: block_mask(
                    blocks,
                    &[Block::StoneBricks, Block::Stone, Block::ChiseledStoneBricks],
                )?,
                stairs: tag(mcrs_minecraft_block_key::block_tag_keys::STAIRS)?,
                slabs: tag(mcrs_minecraft_block_key::block_tag_keys::SLABS)?,
                walls: tag(mcrs_minecraft_block_key::block_tag_keys::WALLS)?,
                obsidian: block_mask(blocks, &[Block::Obsidian])?,
                cracked_stone_bricks: state(blocks, Block::CrackedStoneBricks, &[])?,
                mossy_stone_bricks: state(blocks, Block::MossyStoneBricks, &[])?,
                stone_brick_stairs: state(blocks, Block::StoneBrickStairs, &[])?,
                mossy_stone_brick_stairs: state(blocks, Block::MossyStoneBrickStairs, &[])?,
                stone_slab: state(blocks, Block::StoneSlab, &[])?,
                stone_brick_slab: state(blocks, Block::StoneBrickSlab, &[])?,
                mossy_stone_brick_slab: state(blocks, Block::MossyStoneBrickSlab, &[])?,
                mossy_stone_brick_wall: state(blocks, Block::MossyStoneBrickWall, &[])?,
                crying_obsidian: state(blocks, Block::CryingObsidian, &[])?,
            })
        }
        LavaSubmergedBlock => CompiledProcessor::LavaSubmergedBlock {
            full_outline: states_of(blocks, StateQuery::FullOutline)?,
        },
    }))
}

fn compile_processor_rule(
    rule: &ProcessorRule,
    blocks: &impl BlockResolver,
) -> Result<CompiledRule, FeatureCompileError> {
    let position = match &rule.position_predicate {
        None | Some(PosRuleTest::AlwaysTrue) => None,
        Some(PosRuleTest::LinearPos(linear)) => Some(PosRule {
            linear: linear.clone(),
            axis: None,
        }),
        Some(PosRuleTest::AxisAlignedLinearPos { linear, axis }) => Some(PosRule {
            linear: linear.clone(),
            axis: Some(axis.unwrap_or(Axis::Y)),
        }),
    };
    let modifier = match &rule.block_entity_modifier {
        None | Some(RuleBlockEntityModifier::Passthrough) => None,
        Some(RuleBlockEntityModifier::AppendLoot { loot_table }) => Some(AppendLoot {
            loot_table: loot_table.to_string(),
        }),
        Some(RuleBlockEntityModifier::Clear) => {
            return Err(FeatureCompileError::Unsupported("clear".to_owned()));
        }
    };
    Ok(CompiledRule {
        input: compile_rule(&rule.input_predicate, blocks)?,
        location: compile_rule(&rule.location_predicate, blocks)?,
        position,
        output: state_of(blocks, &rule.output_state)?,
        modifier,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsRandom {
    Positional,
    Stream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitySpawning {
    Skip,
    Spawn,
}

pub struct Placement<'a> {
    pub template: &'a FrozenTemplate,
    pub jigsaws: &'a [JigsawBlock],
    pub palette: usize,
    pub position: IVec3,
    pub reference: IVec3,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub pivot: IVec3,
    pub random: SettingsRandom,
    pub clip: Option<BoundingBox>,
    pub chain: &'a CompiledChain,
    pub liquid: LiquidSettings,
    pub entities: EntitySpawning,
}

impl<'a> Placement<'a> {
    fn jigsaws_after_placement(&self) -> &'a [JigsawBlock] {
        let replaced_by_chain = self
            .chain
            .iter()
            .any(|p| matches!(p, CompiledProcessor::JigsawReplacement { .. }));
        if replaced_by_chain { &[] } else { self.jigsaws }
    }
}

fn run_processor<W: WorldGenVolume>(
    processor: &CompiledProcessor,
    site: &mut Site<'_, W>,
    p: &Placement<'_>,
    b: &mut Processed,
) -> bool {
    match p.random {
        SettingsRandom::Positional => {
            let mut positional = LegacyRandom::new(block_pos_seed(b.world_pos));
            processor.process(&mut site.with_rng(&mut positional), p, b)
        }
        SettingsRandom::Stream => processor.process(site, p, b),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Processed {
    pub world_pos: IVec3,
    pub template_pos: IVec3,
    pub state: VoxelId,
    pub entity: Option<FrozenBlockEntity>,
}

fn jigsaw_at(jigsaws: &[JigsawBlock], template_pos: IVec3) -> Option<&JigsawBlock> {
    jigsaws
        .iter()
        .find(|j| IVec3::from(j.pos.map(i32::from)) == template_pos)
}

fn replace_jigsaw(jigsaw: &StateMask, p: &Placement<'_>, b: &mut Processed) -> bool {
    if !jigsaw.contains(b.state.0 as usize) || b.entity.is_none() {
        return true;
    }
    match jigsaw_at(p.jigsaws, b.template_pos) {
        None => true,
        Some(JigsawBlock {
            final_state: FinalState::StructureVoid | FinalState::NoState,
            ..
        }) => false,
        Some(JigsawBlock {
            final_state: FinalState::State(state),
            ..
        }) => {
            b.state = *state;
            b.entity = None;
            true
        }
    }
}

fn apply_rules<W: WorldGenVolume, R>(
    rules: &[CompiledRule],
    site: &mut Site<'_, W, R>,
    p: &Placement<'_>,
    b: &mut Processed,
) {
    let mut rng = LegacyRandom::new(block_pos_seed(b.world_pos));
    let y = b.world_pos.y;
    let location = site.get(b.world_pos.into());
    for rule in rules {
        let passes = rule.input.test(b.state, y, &mut rng)
            && rule.location.test(location, y, &mut rng)
            && rule
                .position
                .as_ref()
                .is_none_or(|t| t.test(b.world_pos, p.reference, &mut rng));
        if passes {
            b.state = rule.output;
            if let Some(loot) = &rule.modifier {
                let kind = site.states.block_entity_of(b.state);
                loot.apply(kind, &mut rng, &mut b.entity);
            }
            return;
        }
    }
}

fn replace_blackstone(table: &[(StateMask, VoxelId)], world: &WorldStates, b: &mut Processed) {
    let Some((_, target)) = table
        .iter()
        .find(|(mask, _)| mask.contains(b.state.0 as usize))
    else {
        return;
    };
    let mut out = *target;
    if let (Some(from), Some(into)) = (world.layout_of(b.state), world.layout_of(out)) {
        for name in ["facing", "half", "type"] {
            if let Some(value) = from.value_of(b.state, name) {
                out = into.try_set(out, name, value);
            }
        }
    }
    b.state = out;
}

impl CompiledProcessor {
    fn process<W: WorldGenVolume, R: Random>(
        &self,
        site: &mut Site<'_, W, R>,
        p: &Placement<'_>,
        b: &mut Processed,
    ) -> bool {
        match self {
            CompiledProcessor::BlockIgnore(mask) => !mask.contains(b.state.0 as usize),
            CompiledProcessor::JigsawReplacement { jigsaw } => replace_jigsaw(jigsaw, p, b),
            CompiledProcessor::Rule(rules) => {
                apply_rules(rules, site, p, b);
                true
            }
            CompiledProcessor::ProtectedBlocks(mask) => {
                !mask.contains(site.get(b.world_pos.into()).0 as usize)
            }
            CompiledProcessor::BlockRot {
                rottable,
                integrity,
            } => {
                !rottable
                    .as_ref()
                    .is_none_or(|mask| mask.contains(b.state.0 as usize))
                    || site.rng.next_f32() <= *integrity
            }
            CompiledProcessor::Gravity { heightmap, offset } => {
                b.world_pos.y = site.height(*heightmap, b.world_pos.x, b.world_pos.z)
                    + offset
                    + b.template_pos.y;
                true
            }
            CompiledProcessor::Capped { .. } => true,
            CompiledProcessor::BlockAge(age) => {
                if let Some(aged) = age.age(site.states, b.state, site.rng) {
                    b.state = aged;
                }
                true
            }
            CompiledProcessor::BlackstoneReplace(table) => {
                replace_blackstone(table, site.states, b);
                true
            }
            CompiledProcessor::LavaSubmergedBlock { full_outline } => {
                let current = site.get(b.world_pos.into());
                if site.states.lava_states.contains(current.0 as usize)
                    && !full_outline.contains(b.state.0 as usize)
                {
                    b.state = site.states.lava;
                }
                true
            }
        }
    }

    fn finalize<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        p: &Placement<'_>,
        processed: &mut [Processed],
    ) {
        let CompiledProcessor::Capped {
            delegate,
            limit,
            world_seed,
        } = self
        else {
            return;
        };
        let (_, upper) = limit.bounds();
        if upper == 0 || processed.is_empty() {
            return;
        }
        let mut rng = LegacyRandom::new(*world_seed as u64).fork_at(p.position);
        let to_replace = limit.sample(&mut rng).min(processed.len() as i32);
        if to_replace < 1 {
            return;
        }
        let order = shuffled(&(0..processed.len()).collect::<Vec<_>>(), &mut rng);
        let mut replaced = 0;
        for index in order {
            if replaced >= to_replace {
                break;
            }
            let Some(slot) = processed.get_mut(index) else {
                continue;
            };
            let mut altered = slot.clone();
            if run_processor(delegate, site, p, &mut altered) && altered != *slot {
                *slot = altered;
                replaced += 1;
            }
        }
    }
}

fn has_waterlogged(world: &WorldStates, state: VoxelId) -> bool {
    world
        .layout_of(state)
        .is_some_and(|layout| layout.property("waterlogged").is_some())
}

fn place_liquid<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    pos: BlockPos,
    state: VoxelId,
    fluid: VoxelId,
) {
    let world = site.states;
    let Some(layout) = world.layout_of(state) else {
        return;
    };
    if layout.value_of(state, "waterlogged") != Some("false")
        || !world.water_source.contains(fluid.0 as usize)
        || layout.value_of(state, "type") == Some("double")
    {
        return;
    }
    let mut wet = layout.try_set(state, "waterlogged", "true");
    wet = layout.try_set(wet, "lit", "false");
    site.set(pos, wet);
}

pub fn place_template<W: WorldGenVolume>(
    p: &Placement<'_>,
    site: &mut Site<'_, W>,
    spawns: &mut Vec<GeneratedEntity>,
) -> bool {
    let Some(palette) = p.template.palettes.get(p.palette) else {
        return false;
    };
    if palette.blocks().is_empty() || p.template.size.contains(&0) {
        return false;
    }
    let inside = |pos: IVec3| p.clip.is_none_or(|clip| clip.is_inside(pos.into()));
    let whole_piece = p
        .chain
        .iter()
        .any(|p| matches!(p, CompiledProcessor::Capped { .. }));
    let replaced_after_placement = p.jigsaws_after_placement();

    let mut processed = Vec::with_capacity(palette.blocks().len());
    for (block, entity) in palette.iter() {
        let template_pos = IVec3::from(block.pos.map(i32::from));
        let world_pos = transform(template_pos, p.mirror, p.rotation, p.pivot) + p.position;
        if !whole_piece && !inside(world_pos) {
            continue;
        }
        let mut b = Processed {
            world_pos,
            template_pos,
            state: block.state,
            entity: entity.cloned(),
        };
        if p.chain
            .iter()
            .all(|processor| run_processor(processor, site, p, &mut b))
        {
            processed.push(b);
        }
    }
    for processor in p.chain {
        processor.finalize(site, p, &mut processed);
    }

    let mut to_fill = Vec::new();
    let mut locked = Vec::new();
    for b in processed {
        if !inside(b.world_pos) {
            continue;
        }
        let pos = BlockPos::from(b.world_pos);
        let previous = (p.liquid == LiquidSettings::ApplyWaterlogging).then(|| site.get(pos));
        let world = site.states;
        let state = world.rotate_state(world.mirror_state(b.state, p.mirror), p.rotation);
        site.set(pos, state);
        let kind = world.block_entity_of(state).filter(|_| {
            jigsaw_at(replaced_after_placement, b.template_pos).is_none()
                && site.volume.reach(pos) != Reach::OutsideExtent
        });
        if let Some((kind, held)) = kind.zip(b.entity) {
            let seed = is_loot_container(kind).then(|| site.rng.next_java_long());
            let mut placed =
                SavedBlockEntity::read_placed(held.compound, kind, pos, held.front).entity;
            if let Some(seed) = seed {
                placed.set_loot_seed(seed);
            }
            site.place_block_entity(pos, placed);
        }
        if let Some(previous) = previous {
            if is_source_fluid(world, state) {
                locked.push(pos);
            } else if has_waterlogged(world, state) {
                place_liquid(site, pos, state, previous);
                if !is_source_fluid(world, previous) {
                    to_fill.push(pos);
                }
            }
        }
    }

    spread_waterlog(site, &mut to_fill, &locked);
    for jigsaw in replaced_after_placement {
        let template_pos = IVec3::from(jigsaw.pos.map(i32::from));
        let world_pos = transform(template_pos, p.mirror, p.rotation, p.pivot) + p.position;
        if inside(world_pos) {
            let state = match jigsaw.final_state {
                FinalState::State(state) => state,
                FinalState::StructureVoid => site.states.structure_void,
                FinalState::NoState => site.states.air,
            };
            site.set(BlockPos::from(world_pos), state);
        }
    }

    if p.entities == EntitySpawning::Skip {
        return true;
    }
    for entity in &p.template.entities {
        let block_pos =
            transform(IVec3::from(entity.block_pos), p.mirror, p.rotation, p.pivot) + p.position;
        if !inside(block_pos) {
            continue;
        }
        if let Some(spawn) = GeneratedEntity::from_template(
            entity, p.mirror, p.rotation, p.pivot, p.position, site.rng,
        ) {
            spawns.push(spawn);
        }
    }
    true
}

fn is_source_fluid(world: &WorldStates, state: VoxelId) -> bool {
    world.any_source_fluid.contains(state.0 as usize)
}

fn spread_waterlog<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    to_fill: &mut Vec<BlockPos>,
    locked: &[BlockPos],
) {
    let world = site.states;
    let mut filled = true;
    while filled && !to_fill.is_empty() {
        filled = false;
        to_fill.retain(|&pos| {
            let mut fluid = site.get(pos);
            for direction in [Direction::Up].into_iter().chain(Direction::HORIZONTAL) {
                if is_source_fluid(world, fluid) {
                    break;
                }
                let neighbor = pos + direction.normal();
                let candidate = site.get(neighbor);
                if is_source_fluid(world, candidate) && !locked.contains(&neighbor) {
                    fluid = candidate;
                }
            }
            let state = site.get(pos);
            if is_source_fluid(world, fluid) && has_waterlogged(world, state) {
                place_liquid(site, pos, state, fluid);
                filled = true;
                return false;
            }
            true
        });
    }
}

pub fn ignore_blocks(
    blocks: &impl BlockResolver,
    names: &[Block],
) -> Result<CompiledChain, FeatureCompileError> {
    Ok(vec![CompiledProcessor::BlockIgnore(block_mask(
        blocks, names,
    )?)])
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fixedbitset::FixedBitSet;

    use super::*;
    use mcrs_minecraft_block_entity::{JigsawFront, TrialSpawnerPhase, TypedBlockEntity};
    use mcrs_minecraft_core::VERSION;
    use mcrs_minecraft_nbt::NbtTag;
    use mcrs_minecraft_nbt::TagRef;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_registry_fixtures::corpus;
    use mcrs_minecraft_resource::rl;
    use mcrs_minecraft_worldgen_feature::placer::{
        BlockLayout, BoxRegion, DeniedAccesses, PropertyLayout, mask_of,
    };
    use mcrs_minecraft_worldgen_feature::template::{
        FrozenBlock, FrozenPalette, Template, TemplateBlock,
    };

    const AIR: VoxelId = VoxelId(0);
    const STRUCTURE_BLOCK: VoxelId = VoxelId(1);
    const JIGSAW: VoxelId = VoxelId(2);
    const WATER: VoxelId = VoxelId(3);
    const DIRT: VoxelId = VoxelId(4);
    const STONE: VoxelId = VoxelId(5);
    const STRUCTURE_VOID: VoxelId = VoxelId(6);
    const CHEST: VoxelId = VoxelId(7);
    const SUSPICIOUS_SAND: VoxelId = VoxelId(8);
    const BARREL: VoxelId = VoxelId(9);
    const FURNACE: VoxelId = VoxelId(10);
    const SHULKER_BOX: VoxelId = VoxelId(11);
    const FENCE: VoxelId = VoxelId(32);
    const CANDLE: VoxelId = VoxelId(64);
    const SLAB: VoxelId = VoxelId(96);

    fn property(name: &str, values: &[&str], stride: u16) -> PropertyLayout {
        PropertyLayout {
            name: Arc::from(name),
            values: values.iter().map(|v| Arc::from(*v)).collect(),
            stride,
        }
    }

    const BOOL: [&str; 2] = ["true", "false"];

    fn world() -> WorldStates {
        let sides = |base: u16| BlockLayout {
            base,
            properties: vec![
                property("north", &BOOL, 16),
                property("east", &BOOL, 8),
                property("south", &BOOL, 4),
                property("west", &BOOL, 2),
                property("waterlogged", &BOOL, 1),
            ],
        };
        let layouts: Vec<BlockLayout> = vec![
            BlockLayout {
                base: 0,
                properties: vec![],
            },
            sides(FENCE.0),
            BlockLayout {
                base: CANDLE.0,
                properties: vec![property("lit", &BOOL, 2), property("waterlogged", &BOOL, 1)],
            },
            BlockLayout {
                base: SLAB.0,
                properties: vec![
                    property("type", &["top", "bottom", "double"], 2),
                    property("waterlogged", &BOOL, 1),
                ],
            },
        ];
        let mut block_of_state = vec![Block::Air.id(); 128];
        let mut any_source = FixedBitSet::with_capacity(128);
        any_source.insert(WATER.0 as usize);
        for (block, layout) in Block::ALL.iter().zip(&layouts) {
            for id in layout.base..layout.base + 32 {
                block_of_state[id as usize] = block.id();
                if layout.value_of(VoxelId(id), "waterlogged") == Some("true") {
                    any_source.insert(id as usize);
                }
            }
        }
        WorldStates {
            air: AIR,
            structure_void: STRUCTURE_VOID,
            air_states: mask_of([AIR.0]),
            water: WATER,
            water_states: mask_of([WATER.0]),
            water_source: any_source.clone().into(),
            any_source_fluid: any_source.into(),
            block_entity_of_state: [
                None,
                None,
                Some(BlockEntityType::Jigsaw),
                None,
                None,
                None,
                None,
                Some(BlockEntityType::Chest),
                Some(BlockEntityType::BrushableBlock),
                Some(BlockEntityType::Barrel),
                Some(BlockEntityType::Furnace),
                Some(BlockEntityType::ShulkerBox),
            ]
            .into(),
            block_of_state: block_of_state.into(),
            layouts: layouts.into(),
            ..WorldStates::default()
        }
    }

    fn with(base: VoxelId, pairs: &[(&str, &str)]) -> VoxelId {
        let world = world();
        let layout = world.layout_of(base).unwrap();
        pairs.iter().fold(base, |state, (name, value)| {
            layout.try_set(state, name, value)
        })
    }

    fn dry_fence() -> VoxelId {
        with(
            FENCE,
            &[
                ("north", "false"),
                ("east", "false"),
                ("south", "false"),
                ("west", "false"),
                ("waterlogged", "false"),
            ],
        )
    }

    fn block(pos: [u16; 3], state: VoxelId) -> FrozenBlock {
        FrozenBlock { pos, state }
    }

    fn plain(blocks: impl IntoIterator<Item = FrozenBlock>) -> FrozenPalette {
        FrozenPalette::new(blocks, [])
    }

    fn with_nbt(pos: [u16; 3], state: VoxelId, id: &str) -> (FrozenBlock, NbtCompound) {
        let mut nbt = NbtCompound::default();
        nbt.insert("id", id.to_owned());
        (block(pos, state), nbt)
    }

    fn saved((block, compound): (FrozenBlock, NbtCompound)) -> (FrozenBlock, FrozenBlockEntity) {
        let entity = FrozenBlockEntity {
            compound,
            front: JigsawFront::default(),
        };
        (block, entity)
    }

    fn template() -> FrozenTemplate {
        let mut blocks = Vec::new();
        for z in 0..3 {
            for x in 0..3 {
                blocks.push(block([x, 0, z], DIRT));
            }
        }
        blocks.push(block([0, 1, 0], AIR));
        blocks.push(block([1, 1, 1], STONE));
        let (chest, mut nbt) = with_nbt([2, 1, 2], CHEST, "minecraft:chest");
        nbt.insert("LootTable", "minecraft:chests/simple_dungeon".to_owned());
        FrozenTemplate {
            entities: vec![],
            size: [3, 2, 3],
            palettes: vec![FrozenPalette::new(blocks, [saved((chest, nbt))])],
        }
    }

    fn region_with_water_at(at: BlockPos) -> BoxRegion {
        let mut region = new_region();
        region.seed(at, WATER);
        region
    }

    fn new_region() -> BoxRegion {
        let mut region = BoxRegion::new(BlockPos::new(-8, 0, -8), BlockPos::new(24, 16, 24), AIR);
        region.world = world();
        region
    }

    fn placement<'a>(
        template: &'a FrozenTemplate,
        chain: &'a CompiledChain,
        rotation: Rotation,
        clip: Option<BoundingBox>,
    ) -> Placement<'a> {
        Placement {
            template,
            jigsaws: &[],
            palette: 0,
            position: IVec3::new(4, 5, 4),
            reference: IVec3::new(4, 5, 4),
            rotation,
            mirror: Mirror::None,
            pivot: IVec3::ZERO,
            random: SettingsRandom::Positional,
            clip,
            chain,
            liquid: LiquidSettings::IgnoreWaterlogging,
            entities: EntitySpawning::Spawn,
        }
    }

    fn place(p: &Placement<'_>) -> (BoxRegion, Vec<TypedBlockEntity>, WorldgenRandom, bool) {
        let mut region = new_region();
        let mut rng = WorldgenRandom::new(7);
        let placed = place_into(p, &mut region, &mut rng, &mut Vec::new());
        let block_entities = std::mem::take(&mut region.block_entities)
            .iter()
            .map(|entity| TypedBlockEntity::from_compound(entity.saved()).unwrap())
            .collect();
        (region, block_entities, rng, placed)
    }

    fn place_into(
        p: &Placement<'_>,
        region: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        spawns: &mut Vec<GeneratedEntity>,
    ) -> bool {
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume: region,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_template(p, &mut site, spawns)
    }

    fn rule(input: Rule, output: VoxelId, modifier: Option<AppendLoot>) -> CompiledProcessor {
        CompiledProcessor::Rule(vec![compiled_rule(input, output, modifier)])
    }

    fn compiled_rule(input: Rule, output: VoxelId, modifier: Option<AppendLoot>) -> CompiledRule {
        CompiledRule {
            input,
            location: Rule::AlwaysTrue,
            position: None,
            output,
            modifier,
        }
    }

    #[test]
    fn an_empty_palette_places_nothing() {
        let template = FrozenTemplate::empty();
        let chain = vec![];
        let (region, _, _, placed) = place(&placement(&template, &chain, Rotation::None, None));
        assert!(!placed);
        assert!(region.writes.is_empty());
    }

    #[test]
    fn the_clip_bounds_the_writes_with_and_without_a_capped_chain() {
        let template = template();
        let draws = rule(
            Rule::RandomStates {
                states: mask_of([DIRT.0]),
                probability: 1.0,
            },
            STONE,
            None,
        );
        let clip = BoundingBox::from_corners(BlockPos::new(4, 0, 4), BlockPos::new(5, 16, 6));
        let chain = vec![draws.clone()];
        let (region, ..) = place(&placement(&template, &chain, Rotation::None, Some(clip)));
        assert!(region.writes.iter().all(|(pos, _)| clip.is_inside(*pos)));
        assert_eq!(
            region.writes.iter().filter(|(_, s)| *s == STONE).count(),
            6 + 1,
            "six dirt and the pillar inside the clip; the chest column is outside"
        );

        let capped = vec![CompiledProcessor::Capped {
            delegate: Box::new(draws),
            limit: IntProvider::Constant(2),
            world_seed: 0x5EED,
        }];
        let (region, ..) = place(&placement(&template, &capped, Rotation::None, Some(clip)));
        assert!(
            region.writes.iter().all(|(pos, _)| clip.is_inside(*pos)),
            "a capped chain still clips at the write"
        );
    }

    #[test]
    fn gravity_moves_a_block_out_of_the_clip() {
        let template = template();
        let chain = vec![CompiledProcessor::Gravity {
            heightmap: HeightmapName::WorldSurfaceWg,
            offset: -1,
        }];
        let clip = BoundingBox::from_corners(BlockPos::new(0, 0, 0), BlockPos::new(15, 12, 15));
        let mut region = new_region().with_height(|_, _, _, _| 30);
        let mut rng = WorldgenRandom::new(7);
        assert!(place_into(
            &placement(&template, &chain, Rotation::None, Some(clip)),
            &mut region,
            &mut rng,
            &mut Vec::new(),
        ));
        assert!(region.writes.is_empty(), "every block moved to y=29..30");
        assert!(region.block_entities.is_empty());
    }

    #[test]
    fn a_jigsaw_takes_the_result_of_its_final_state() {
        let cases: [(_, &[VoxelId], &[VoxelId]); 4] = [
            (
                Some(FinalState::State(STONE)),
                &[DIRT, STONE],
                &[DIRT, JIGSAW, STONE],
            ),
            (
                Some(FinalState::StructureVoid),
                &[DIRT],
                &[DIRT, JIGSAW, STRUCTURE_VOID],
            ),
            (Some(FinalState::NoState), &[DIRT], &[DIRT, JIGSAW, AIR]),
            (None, &[DIRT, JIGSAW], &[DIRT, JIGSAW]),
        ];
        for (final_state, in_pool_element, in_fixed_type) in cases {
            let jigsaw = with_nbt([1, 1, 1], JIGSAW, "minecraft:jigsaw");
            let bare = final_state.is_none().then_some(jigsaw.0);
            let mut template = template();
            template.palettes[0] = FrozenPalette::new(
                [
                    block([0, 0, 0], AIR),
                    block([1, 0, 0], STRUCTURE_BLOCK),
                    block([2, 1, 2], DIRT),
                ]
                .into_iter()
                .chain(bare),
                final_state.map(|_| saved(jigsaw)),
            );
            let jigsaws: Vec<_> = final_state
                .map(|final_state| JigsawBlock {
                    pos: [1, 1, 1],
                    final_state,
                    ..jigsaws_template()
                })
                .into_iter()
                .collect();
            let ignore = CompiledProcessor::BlockIgnore(mask_of([AIR.0, STRUCTURE_BLOCK.0]));
            let replacement = CompiledProcessor::JigsawReplacement {
                jigsaw: mask_of([JIGSAW.0]),
            };
            for (chain, want) in [
                (vec![replacement, ignore.clone()], in_pool_element),
                (vec![ignore.clone()], in_fixed_type),
            ] {
                let mut p = placement(&template, &chain, Rotation::None, None);
                p.jigsaws = &jigsaws;
                let (region, entities, ..) = place(&p);
                let written: Vec<_> = region.writes.iter().map(|&(_, state)| state).collect();
                assert_eq!(written, want, "{final_state:?}");
                assert!(entities.is_empty(), "{final_state:?} keeps no nbt");
            }
        }
    }

    fn jigsaws_template() -> JigsawBlock {
        JigsawBlock {
            pos: [0, 0, 0],
            front: Direction::North,
            top: Direction::Up,
            joint: mcrs_minecraft_block_entity::Joint::Rollable,
            name: rl!("minecraft:empty").to_buf(),
            pool: rl!("minecraft:empty").to_buf(),
            target: rl!("minecraft:empty").to_buf(),
            placement_priority: 0,
            selection_priority: 0,
            final_state: FinalState::NoState,
        }
    }

    #[test]
    fn a_block_entity_that_is_not_read_is_frozen_and_placed_with_every_key() {
        let compound = |id: &str, entries: &[(&str, NbtTag)]| {
            let mut nbt = NbtCompound::default();
            nbt.insert("id", id.to_owned());
            for (key, tag) in entries {
                nbt.insert(*key, tag.clone());
            }
            nbt
        };
        let table = || NbtTag::from("minecraft:chests/simple_dungeon".to_owned());
        let mut stack = NbtCompound::default();
        stack.insert("id", "minecraft:bread".to_owned());
        let compounds = [
            compound(
                "minecraft:chest",
                &[("Items", NbtTag::Int(3)), ("unmodelled", NbtTag::Int(7))],
            ),
            compound(
                "minecraft:shulker_box",
                &[
                    ("LootTable", table()),
                    ("LootTableSeed", NbtTag::Long(1)),
                    ("unmodelled", NbtTag::Int(7)),
                ],
            ),
            compound(
                "minecraft:chest",
                &[
                    ("LootTable", table()),
                    ("Items", NbtTag::from(vec![NbtTag::Compound(stack)])),
                ],
            ),
        ];
        let template = Template {
            size: [3, 1, 1],
            entities: Vec::new(),
            blocks: (0..)
                .zip(&compounds)
                .map(|(x, nbt)| TemplateBlock {
                    nbt: Some(nbt.clone()),
                    pos: [x, 0, 0],
                    state: 0,
                })
                .collect(),
            palette: Some(vec!["minecraft:stone".parse().unwrap()]),
            palettes: None,
            data_version: VERSION.world_version,
        };
        let (mut frozen, _) = template
            .freeze(&rl!("minecraft:test").to_buf(), corpus())
            .unwrap();
        let block_entities: Vec<_> = frozen.palettes[0]
            .iter()
            .zip([CHEST, SHULKER_BOX, CHEST])
            .filter_map(|((block, entity), state)| {
                Some((FrozenBlock { state, ..block }, entity?.clone()))
            })
            .collect();
        frozen.palettes = vec![FrozenPalette::new([], block_entities)];

        let mut region = new_region();
        let mut rng = WorldgenRandom::new(7);
        place_into(
            &placement(&frozen, &vec![], Rotation::None, None),
            &mut region,
            &mut rng,
            &mut Vec::new(),
        );

        let mut draws = WorldgenRandom::new(7);
        let expected: Vec<NbtCompound> = (4..)
            .zip(compounds)
            .map(|(x, mut nbt)| {
                let seed = draws.next_java_long();
                for (axis, at) in [("x", x), ("y", 5), ("z", 4)] {
                    nbt.insert(axis, at);
                }
                if nbt.get("LootTable").is_some() {
                    nbt.insert("LootTableSeed", seed);
                }
                nbt
            })
            .collect();
        let placed: Vec<NbtCompound> = region
            .block_entities
            .iter()
            .map(|entity| entity.saved().clone())
            .collect();
        assert_eq!(placed, expected);
    }

    #[test]
    fn a_placed_block_entity_keeps_the_keys_that_its_type_does_not_model() {
        let mut components = NbtCompound::default();
        components.insert("unmodelled", 3);
        let (chest, mut nbt) = with_nbt([2, 1, 2], CHEST, "minecraft:chest");
        nbt.insert("LootTable", "minecraft:chests/simple_dungeon".to_owned());
        nbt.insert("unmodelled", 7);
        nbt.insert("components", components.clone());
        let mut template = template();
        template.palettes[0] = FrozenPalette::new([], [saved((chest, nbt))]);

        let mut region = new_region();
        let mut rng = WorldgenRandom::new(7);
        place_into(
            &placement(&template, &vec![], Rotation::None, None),
            &mut region,
            &mut rng,
            &mut Vec::new(),
        );

        let placed = region.block_entities[0].saved();
        assert_eq!(placed.get("unmodelled"), Some(TagRef::Int(7)));
        assert_eq!(placed.get_compound("components"), Some(components.view()));
        assert_eq!(
            placed.get("LootTableSeed"),
            Some(TagRef::Long(WorldgenRandom::new(7).next_java_long()))
        );
        assert_eq!(
            region.block_entities[0].position(),
            Some(BlockPos::new(6, 6, 6))
        );
    }

    fn compound_of(build: impl FnOnce(&mut NbtCompound)) -> NbtCompound {
        let mut nbt = NbtCompound::default();
        build(&mut nbt);
        nbt
    }

    fn table_of(nbt: &mut NbtCompound) {
        nbt.insert("LootTable", "minecraft:chests/simple_dungeon".to_owned());
    }

    fn stacks_of(nbt: &mut NbtCompound) {
        let stack = compound_of(|stack| {
            stack.insert("id", "minecraft:stone".to_owned());
            stack.insert("count", 7);
        });
        nbt.insert("Items", NbtTag::from(vec![NbtTag::Compound(stack)]));
    }

    #[test]
    fn each_compound_of_a_container_takes_its_draw() {
        let table = || compound_of(table_of);
        let seeded = |seed: i64| {
            compound_of(|nbt| {
                nbt.insert("LootTableSeed", seed);
            })
        };
        let drawn: [i64; 21] = {
            let mut stream = WorldgenRandom::new(7);
            std::array::from_fn(|_| stream.next_java_long())
        };
        let at = |draw: usize| Some(drawn[draw]);
        let middles = [
            (CHEST, Some(NbtCompound::default()), None),
            (CHEST, Some(NbtCompound::default()), None),
            (CHEST, None, None),
            (
                CHEST,
                Some(compound_of(|nbt| {
                    nbt.insert("Items", "x".to_owned());
                })),
                None,
            ),
            (
                CHEST,
                Some(compound_of(|nbt| {
                    nbt.insert("LootTable", 1);
                })),
                None,
            ),
            (CHEST, Some(table()), at(10)),
            (
                CHEST,
                Some(compound_of(|nbt| {
                    table_of(nbt);
                    nbt.insert("id", "minecraft:furnace".to_owned());
                })),
                at(12),
            ),
            (
                CHEST,
                Some(compound_of(|nbt| {
                    nbt.insert("LootTableSeed", 5_i64);
                    table_of(nbt);
                })),
                at(14),
            ),
            (CHEST, Some(seeded(5)), Some(5)),
            (
                CHEST,
                Some(compound_of(|nbt| {
                    table_of(nbt);
                    stacks_of(nbt);
                })),
                at(18),
            ),
            (STONE, Some(table()), None),
        ];
        let before_each_middle = [0, 2, 4, 5, 7, 9, 11, 13, 15, 17, 19];
        let mut rows = Vec::new();
        for (middle, draw) in middles.into_iter().zip(before_each_middle) {
            rows.push((CHEST, Some(table()), at(draw)));
            rows.push(middle);
        }
        rows.push((CHEST, Some(table()), at(20)));

        let cells = || (0u16..).zip(&rows);
        let mut template = template();
        template.size = [rows.len() as u16, 1, 1];
        template.palettes = vec![FrozenPalette::new(
            cells()
                .filter(|(_, (_, nbt, _))| nbt.is_none())
                .map(|(x, &(state, ..))| block([x, 0, 0], state)),
            cells().filter_map(|(x, (state, nbt, _))| {
                Some(saved((block([x, 0, 0], *state), nbt.clone()?)))
            }),
        )];

        let mut region = new_region();
        let mut rng = WorldgenRandom::new(7);
        let start = IVec3::new(-8, 5, 4);
        let chain = vec![];
        let mut row = placement(&template, &chain, Rotation::None, None);
        row.position = start;
        row.reference = start;
        place_into(&row, &mut region, &mut rng, &mut Vec::new());
        let seeds: Vec<_> = cells()
            .map(|(x, _)| {
                let pos = BlockPos::from(start + IVec3::new(i32::from(x), 0, 0));
                region
                    .block_entities
                    .iter()
                    .find(|held| held.position() == Some(pos))
                    .and_then(|held| held.saved().get("LootTableSeed"))
            })
            .collect();
        let expected: Vec<_> = rows.iter().map(|row| row.2.map(TagRef::Long)).collect();
        assert_eq!(seeds, expected);
        let mut replay = WorldgenRandom::new(7);
        for _ in drawn {
            replay.next_java_long();
        }
        assert_eq!(rng.next_i64(), replay.next_i64());
    }

    #[test]
    fn the_placed_block_decides_the_block_entity() {
        let appended = || {
            Some(AppendLoot {
                loot_table: "minecraft:chests/end_city_treasure".to_owned(),
            })
        };
        let only = |state: VoxelId| Rule::MatchingStates(mask_of([state.0]));
        let chain = vec![CompiledProcessor::Rule(
            [
                (DIRT, BARREL, appended()),
                (SHULKER_BOX, SHULKER_BOX, appended()),
                (BARREL, FURNACE, None),
                (FURNACE, CHEST, None),
            ]
            .into_iter()
            .map(|(input, output, modifier)| compiled_rule(only(input), output, modifier))
            .collect(),
        )];
        let held = || compound_of(table_of);
        let mut template = template();
        template.size = [4, 2, 1];
        template.palettes = vec![FrozenPalette::new(
            [block([3, 1, 0], DIRT)],
            [
                saved((block([0, 0, 0], BARREL), held())),
                saved((block([1, 0, 0], FURNACE), held())),
                saved((block([2, 0, 0], SHULKER_BOX), compound_of(stacks_of))),
            ],
        )];

        let mut region = new_region();
        place_into(
            &placement(&template, &chain, Rotation::None, None),
            &mut region,
            &mut WorldgenRandom::new(7),
            &mut Vec::new(),
        );

        let mut stream = WorldgenRandom::new(7);
        let [first, second, third] = std::array::from_fn(|_| stream.next_java_long());
        let expected = |kind: BlockEntityType, x: i32, y: i32, table: &str, seed: Option<i64>| {
            let mut nbt = compound_of(|nbt| {
                nbt.insert("LootTable", table.to_owned());
            });
            if let Some(seed) = seed {
                nbt.insert("LootTableSeed", seed);
            }
            let at = BlockPos::new(x, y, 4);
            SavedBlockEntity::read_placed(nbt, kind, at, JigsawFront::default())
                .entity
                .saved()
                .clone()
        };
        let dungeon = "minecraft:chests/simple_dungeon";
        let city = "minecraft:chests/end_city_treasure";
        let placed: Vec<&NbtCompound> = region
            .block_entities
            .iter()
            .map(SavedBlockEntity::saved)
            .collect();
        let mut chest = expected(BlockEntityType::Chest, 5, 5, dungeon, None);
        chest.insert("LootTableSeed", second);
        let expected = [
            expected(BlockEntityType::Barrel, 7, 6, city, Some(first)),
            expected(BlockEntityType::Furnace, 4, 5, dungeon, None),
            chest,
            expected(BlockEntityType::ShulkerBox, 6, 5, city, Some(third)),
        ];
        assert_eq!(placed, expected.iter().collect::<Vec<_>>());
    }

    #[test]
    fn a_container_takes_the_next_long_of_the_stream_only_beside_a_table() {
        let template = template();
        let chain = vec![];
        let (_, entities, mut rng, _) = place(&placement(&template, &chain, Rotation::None, None));
        let mut replay = WorldgenRandom::new(7);
        let seed = replay.next_java_long();
        assert_eq!(rng.next_i64(), replay.next_i64(), "one draw was spent");
        assert_eq!(
            entities,
            vec![TypedBlockEntity::chest(
                BlockPos::new(6, 6, 6),
                "minecraft:chests/simple_dungeon".to_owned(),
                seed
            )]
        );

        let mut bare = template.clone();
        bare.palettes[0] =
            FrozenPalette::new([], [saved(with_nbt([2, 1, 2], CHEST, "minecraft:chest"))]);
        let (_, entities, mut rng, _) = place(&placement(&bare, &chain, Rotation::None, None));
        let mut replay = WorldgenRandom::new(7);
        replay.next_i64();
        assert_eq!(rng.next_i64(), replay.next_i64(), "drawn but not stored");
        let compound = mcrs_minecraft_nbt_serde::to_nbt_compound(&entities[0]).unwrap();
        assert!(compound.get("LootTableSeed").is_none());
        assert!(compound.get("LootTable").is_none());
    }

    #[test]
    fn append_loot_takes_the_next_long_of_the_rule_random_and_names_the_entity() {
        let mut template = template();
        template.palettes[0] = plain([block([1, 1, 1], DIRT)]);
        let loot = || {
            Some(AppendLoot {
                loot_table: "minecraft:archaeology/desert_well".to_owned(),
            })
        };
        let matching = || Rule::MatchingStates(mask_of([DIRT.0]));
        let random = |probability: f32| Rule::RandomStates {
            states: mask_of([DIRT.0]),
            probability,
        };
        let to_sand = |input: Rule| compiled_rule(input, SUSPICIOUS_SAND, loot());
        let cases = [
            ("block_match", vec![to_sand(matching())], 0),
            ("random_block_match", vec![to_sand(random(1.0))], 1),
            (
                "a failed random rule, then block_match",
                vec![to_sand(random(0.0)), to_sand(matching())],
                1,
            ),
        ];
        for (name, rules, draws) in cases {
            let chain = vec![CompiledProcessor::Rule(rules)];
            let (region, entities, ..) = place(&placement(&template, &chain, Rotation::None, None));
            assert_eq!(
                region.writes,
                vec![(BlockPos::new(5, 6, 5), SUSPICIOUS_SAND)]
            );
            let mut replay = LegacyRandom::new(block_pos_seed(IVec3::new(5, 6, 5)));
            for _ in 0..draws {
                replay.next_f32();
            }
            let compound = mcrs_minecraft_nbt_serde::to_nbt_compound(&entities[0]).unwrap();
            assert_eq!(
                compound.get_str("id").as_deref(),
                Some("minecraft:brushable_block")
            );
            assert_eq!(
                compound.get("LootTableSeed"),
                Some(TagRef::Long(replay.next_java_long())),
                "{name}"
            );
            assert_eq!(compound.get("x"), Some(TagRef::Int(5)));
        }
    }

    #[test]
    fn a_loot_table_takes_the_stacks_out_of_a_compound_and_keeps_the_other_keys() {
        let mut bread = NbtCompound::new();
        bread.insert("id", "minecraft:bread".to_owned());
        bread.insert("count", 1);
        let cases = [
            (
                BlockEntityType::Chest,
                "Items",
                NbtTag::List(Vec::new().into()),
            ),
            (
                BlockEntityType::Hopper,
                "Items",
                NbtTag::List(Vec::new().into()),
            ),
            (
                BlockEntityType::ShulkerBox,
                "Items",
                NbtTag::List(Vec::new().into()),
            ),
            (
                BlockEntityType::DecoratedPot,
                "item",
                NbtTag::Compound(bread.clone()),
            ),
            (
                BlockEntityType::BrushableBlock,
                "item",
                NbtTag::Compound(bread),
            ),
        ];
        for (kind, key, stacks) in cases {
            let mut compound = NbtCompound::new();
            compound.insert("unmodelled", 7);
            compound.insert("LootTable", "example:old".to_owned());
            compound.insert("LootTableSeed", 5_i64);
            compound.insert(key, stacks);
            let mut expected = NbtCompound::new();
            expected.insert("unmodelled", 7);
            expected.insert("LootTable", "example:table".to_owned());

            put_loot_table(&mut compound, "example:table".to_owned(), 0);
            assert!(compound.eq_unordered(&expected), "{kind:?}: {compound:?}");

            put_loot_table(&mut compound, "example:table".to_owned(), 9);
            expected.insert("LootTableSeed", 9_i64);
            assert!(compound.eq_unordered(&expected), "{kind:?}: {compound:?}");

            let at = BlockPos::new(0, 0, 0);
            let read = SavedBlockEntity::read_placed(compound, kind, at, JigsawFront::default());
            assert!(read.fault.is_none(), "{kind:?}: {:?}", read.fault);
            let entry = read.entity.modelled().expect("a modelled block entity");
            let sent = entry.client_data(TrialSpawnerPhase::Other, corpus());
            assert_eq!(sent.get("item"), None, "{kind:?}");
        }
    }

    #[test]
    fn capped_replaces_at_most_the_limit_in_shuffled_order() {
        let template = template();
        let delegate = rule(Rule::MatchingStates(mask_of([DIRT.0])), STONE, None);
        let chain = vec![CompiledProcessor::Capped {
            delegate: Box::new(delegate),
            limit: IntProvider::Constant(2),
            world_seed: 0x5EED,
        }];
        let (region, ..) = place(&placement(&template, &chain, Rotation::None, None));
        let stones: Vec<BlockPos> = region
            .writes
            .iter()
            .filter(|(pos, s)| *s == STONE && pos.y == 5)
            .map(|(pos, _)| *pos)
            .collect();
        assert_eq!(stones.len(), 2);

        let mut rng = LegacyRandom::new(0x5EED).fork_at(IVec3::new(4, 5, 4));
        let order = shuffled(
            &(0..template.palettes[0].blocks().len()).collect::<Vec<_>>(),
            &mut rng,
        );
        let expected: Vec<BlockPos> = order
            .into_iter()
            .filter(|i| *i < 9)
            .take(2)
            .map(|i| {
                let b = &template.palettes[0].blocks()[i];
                BlockPos::from(IVec3::from(b.pos.map(i32::from)) + IVec3::new(4, 5, 4))
            })
            .collect();
        let mut sorted_expected = expected.clone();
        let mut sorted = stones.clone();
        sorted.sort_by_key(|p| (p.x, p.z));
        sorted_expected.sort_by_key(|p| (p.x, p.z));
        assert_eq!(sorted, sorted_expected);

        let unlimited = vec![CompiledProcessor::Capped {
            delegate: Box::new(rule(Rule::MatchingStates(mask_of([DIRT.0])), STONE, None)),
            limit: IntProvider::Constant(50),
            world_seed: 0x5EED,
        }];
        let (region, ..) = place(&placement(&template, &unlimited, Rotation::None, None));
        assert_eq!(
            region.writes.iter().filter(|(_, s)| *s == STONE).count(),
            9 + 1,
            "the limit clamps to the block count"
        );
    }

    #[test]
    fn a_fence_written_into_water_takes_it_and_floods_its_neighbour() {
        let fence = dry_fence();
        let template = FrozenTemplate {
            entities: vec![],
            size: [2, 1, 1],
            palettes: vec![plain([block([0, 0, 0], fence), block([1, 0, 0], fence)])],
        };
        let chain = vec![];
        let mut p = placement(&template, &chain, Rotation::None, None);
        p.liquid = LiquidSettings::ApplyWaterlogging;
        let mut region = region_with_water_at(BlockPos::new(4, 5, 4));
        let mut rng = WorldgenRandom::new(1);
        place_into(&p, &mut region, &mut rng, &mut Vec::new());
        let wet = with(fence, &[("waterlogged", "true")]);
        assert_eq!(region.voxel_in_area(BlockPos::new(4, 5, 4)), wet);
        assert_eq!(
            region.voxel_in_area(BlockPos::new(5, 5, 4)),
            wet,
            "flooded from the west"
        );
        assert_eq!(
            region.writes,
            vec![
                (BlockPos::new(4, 5, 4), fence),
                (BlockPos::new(4, 5, 4), wet),
                (BlockPos::new(5, 5, 4), fence),
                (BlockPos::new(5, 5, 4), wet),
            ]
        );

        p.liquid = LiquidSettings::IgnoreWaterlogging;
        let mut region = region_with_water_at(BlockPos::new(4, 5, 4));
        place_into(&p, &mut region, &mut rng, &mut Vec::new());
        assert_eq!(region.voxel_in_area(BlockPos::new(4, 5, 4)), fence);
        assert_eq!(region.voxel_in_area(BlockPos::new(5, 5, 4)), fence);
    }

    #[test]
    fn a_template_water_source_is_locked_and_a_candle_goes_out() {
        let fence = dry_fence();
        let candle = with(CANDLE, &[("lit", "true"), ("waterlogged", "false")]);
        let template = FrozenTemplate {
            entities: vec![],
            size: [4, 1, 1],
            palettes: vec![plain([
                block([0, 0, 0], WATER),
                block([1, 0, 0], fence),
                block([3, 0, 0], candle),
            ])],
        };
        let chain = vec![];
        let mut p = placement(&template, &chain, Rotation::None, None);
        p.liquid = LiquidSettings::ApplyWaterlogging;
        let mut region = region_with_water_at(BlockPos::new(7, 5, 4));
        let mut rng = WorldgenRandom::new(1);
        place_into(&p, &mut region, &mut rng, &mut Vec::new());
        assert_eq!(
            region.voxel_in_area(BlockPos::new(5, 5, 4)),
            fence,
            "the template's own water does not flood the fence"
        );
        assert_eq!(
            region.voxel_in_area(BlockPos::new(7, 5, 4)),
            with(CANDLE, &[("lit", "false"), ("waterlogged", "true")])
        );
    }

    #[test]
    fn a_double_slab_refuses_water() {
        let slab = with(SLAB, &[("type", "double"), ("waterlogged", "false")]);
        let template = FrozenTemplate {
            entities: vec![],
            size: [1, 1, 1],
            palettes: vec![plain([block([0, 0, 0], slab)])],
        };
        let chain = vec![];
        let mut p = placement(&template, &chain, Rotation::None, None);
        p.liquid = LiquidSettings::ApplyWaterlogging;
        let mut region = region_with_water_at(BlockPos::new(4, 5, 4));
        let mut rng = WorldgenRandom::new(1);
        place_into(&p, &mut region, &mut rng, &mut Vec::new());
        assert_eq!(region.voxel_in_area(BlockPos::new(4, 5, 4)), slab);
    }

    #[test]
    fn block_rot_draws_only_for_a_rottable_block() {
        let template = template();
        let integrity = 0.5;
        let chain = vec![CompiledProcessor::BlockRot {
            rottable: Some(mask_of([DIRT.0])),
            integrity,
        }];
        let (region, ..) = place(&placement(&template, &chain, Rotation::None, None));
        let kept_dirt = region.writes.iter().filter(|(_, s)| *s == DIRT).count();
        let expected = (0..9)
            .filter(|i| {
                let pos = IVec3::new(4 + i % 3, 5, 4 + i / 3);
                LegacyRandom::new(block_pos_seed(pos)).next_f32() <= integrity
            })
            .count();
        assert_eq!(kept_dirt, expected);
        assert_eq!(
            region.writes.iter().filter(|(_, s)| *s == STONE).count(),
            1,
            "stone is not rottable and never drawn for"
        );
        assert_eq!(
            region.writes.iter().filter(|(_, s)| *s == CHEST).count(),
            1,
            "a chest is not rottable either"
        );
    }

    #[test]
    fn block_rot_on_the_stream_spends_one_float_per_rottable_block() {
        let template = template();
        let integrity = 0.5;
        let chain = vec![CompiledProcessor::BlockRot {
            rottable: Some(mask_of([DIRT.0])),
            integrity,
        }];
        let mut p = placement(&template, &chain, Rotation::None, None);
        p.random = SettingsRandom::Stream;
        let (region, _, mut rng, _) = place(&p);
        let mut replay = WorldgenRandom::new(7);
        let expected = (0..9).filter(|_| replay.next_f32() <= integrity).count();
        replay.next_i64();
        assert_eq!(
            region.writes.iter().filter(|(_, s)| *s == DIRT).count(),
            expected
        );
        assert_eq!(
            rng.next_i64(),
            replay.next_i64(),
            "nine floats, then the chest seed"
        );
    }

    #[test]
    fn a_mirrored_piece_pivots_before_it_rotates() {
        let template = template();
        let chain = vec![];
        let mut p = placement(&template, &chain, Rotation::Clockwise90, None);
        p.mirror = Mirror::FrontBack;
        p.pivot = IVec3::new(1, 0, 1);
        let (region, ..) = place(&p);
        let expected: Vec<(BlockPos, VoxelId)> = template.palettes[0]
            .blocks()
            .iter()
            .map(|b| {
                let pos = transform(
                    IVec3::from(b.pos.map(i32::from)),
                    Mirror::FrontBack,
                    Rotation::Clockwise90,
                    IVec3::new(1, 0, 1),
                ) + IVec3::new(4, 5, 4);
                (BlockPos::from(pos), b.state)
            })
            .collect();
        assert_eq!(region.writes, expected);
        assert_eq!(
            region.writes[0].0,
            BlockPos::new(6, 5, 4),
            "(0,0,0) mirrors to x=0, then turns about (1,1) onto (2,0)"
        );
    }

    #[test]
    fn protected_blocks_keep_what_the_world_holds() {
        let template = template();
        let chain = vec![CompiledProcessor::ProtectedBlocks(mask_of([STONE.0]))];
        let mut region = new_region();
        region.seed(BlockPos::new(4, 5, 4), STONE);
        let mut rng = WorldgenRandom::new(1);
        place_into(
            &placement(&template, &chain, Rotation::None, None),
            &mut region,
            &mut rng,
            &mut Vec::new(),
        );
        assert_eq!(region.voxel_in_area(BlockPos::new(4, 5, 4)), STONE);
        assert_eq!(region.writes.len(), template.palettes[0].blocks().len() - 1);
    }

    #[test]
    fn a_position_rule_scales_its_chance_with_the_distance() {
        let template = template();
        let position = PosRule {
            linear: LinearPos {
                min_chance: 0.0,
                max_chance: 1.0,
                min_dist: 0,
                max_dist: 4,
            },
            axis: None,
        };
        let chain = vec![CompiledProcessor::Rule(vec![CompiledRule {
            input: Rule::MatchingStates(mask_of([DIRT.0])),
            location: Rule::AlwaysTrue,
            position: Some(position.clone()),
            output: STONE,
            modifier: None,
        }])];
        let (region, ..) = place(&placement(&template, &chain, Rotation::None, None));
        for (pos, state) in region.writes.iter().filter(|(pos, _)| pos.y == 5) {
            let mut rng = LegacyRandom::new(block_pos_seed(**pos));
            let expected = if position.test(**pos, IVec3::new(4, 5, 4), &mut rng) {
                STONE
            } else {
                DIRT
            };
            assert_eq!(*state, expected, "at {pos}");
        }
        let origin = region
            .writes
            .iter()
            .find(|(pos, _)| *pos == BlockPos::new(4, 5, 4));
        assert_eq!(origin.unwrap().1, DIRT, "distance zero has chance zero");
    }

    #[test]
    fn a_template_villager_is_placed_once_by_the_column_that_holds_it() {
        use crate::entity::GeneratedKind;
        use mcrs_minecraft_entity::villager::VillagerData;
        use mcrs_minecraft_worldgen_feature::template::{EntityKind, FrozenEntity};

        let mut template = template();
        template.entities = vec![
            FrozenEntity {
                pos: [2.5, 1.0, 1.5],
                block_pos: [2, 1, 1],
                rotation: [-4.5, 0.0],
                kind: EntityKind::Villager {
                    data: VillagerData::default(),
                },
            },
            FrozenEntity {
                pos: [0.5, 1.0, 0.5],
                block_pos: [0, 1, 0],
                rotation: [0.0, 0.0],
                kind: EntityKind::Camel,
            },
        ];
        let chain = vec![];
        let mut p = placement(&template, &chain, Rotation::Clockwise90, None);
        p.position = IVec3::new(16, 5, 4);
        let columns = [
            BoundingBox::from_corners(BlockPos::new(0, 0, 0), BlockPos::new(15, 12, 15)),
            BoundingBox::from_corners(BlockPos::new(16, 0, 0), BlockPos::new(31, 12, 15)),
        ];
        let mut spawns = Vec::new();
        for clip in columns {
            p.clip = Some(clip);
            let mut region = new_region();
            let mut rng = WorldgenRandom::new(7);
            place_into(&p, &mut region, &mut rng, &mut spawns);
        }
        let [villager] = spawns.as_slice() else {
            panic!("{spawns:?}");
        };
        assert!(matches!(villager.kind, GeneratedKind::Villager { .. }));
        assert_eq!(villager.pos, [15.5, 6.0, 6.5]);
        assert_eq!(villager.rotation, [85.5, 0.0]);
    }
}
