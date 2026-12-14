use crate::beta_ores::{BetaOreBlockIds, apply_beta_ores_in};
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_core::{Direction, Mirror, Rotation};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_value_provider::pick_weighted_by;
use mcrs_minecraft_worldgen_feature::placer::{
    DeniedAccesses, Modifier, PlacerScratch, WorldGenVolume, WorldStates, place,
};
use mcrs_minecraft_worldgen_feature::template::{
    FrozenTemplate, bounding_box, zero_position_with_transform,
};
use mcrs_minecraft_worldgen_feature_place::blob::{
    CompiledBlockBlob, CompiledDelta, CompiledReplaceBlobs, place_block_blob, place_delta,
    place_replace_blobs,
};
use mcrs_minecraft_worldgen_feature_place::block_pile::{CompiledBlockPile, place_block_pile};
use mcrs_minecraft_worldgen_feature_place::end::{
    CompiledEndGateway, CompiledEndIsland, CompiledEndPlatform, CompiledEndPodium,
    CompiledEndSpikes, CompiledVoidStartPlatform, place_end_gateway, place_end_island,
    place_end_platform, place_end_podium, place_end_spike, place_void_start_platform,
};
use mcrs_minecraft_worldgen_feature_place::fill_layer::{CompiledFillLayer, place_fill_layer};
use mcrs_minecraft_worldgen_feature_place::geode::{CompiledGeode, place_geode};
use mcrs_minecraft_worldgen_feature_place::iceberg::{CompiledIceberg, place_iceberg};
use mcrs_minecraft_worldgen_feature_place::lake::{CompiledLake, place_lake};
use mcrs_minecraft_worldgen_feature_place::projected_patchy_square::{
    CompiledProjectedPatchySquare, place_projected_random_patchy_square,
};
use mcrs_minecraft_worldgen_feature_place::room::{
    CompiledBonusChest, CompiledMonsterRoom, place_bonus_chest, place_monster_room,
};
use mcrs_minecraft_worldgen_feature_place::root_system::{CompiledRootSystem, place_root_system};
use mcrs_minecraft_worldgen_feature_place::single_block_pillar::{
    CompiledSingleBlockPillar, place_single_block_pillar,
};
use mcrs_minecraft_worldgen_feature_place::spike::{CompiledSpike, place_spike};
use mcrs_minecraft_worldgen_feature_place::stepped_column::{
    CompiledSteppedColumnCluster, place_stepped_column_cluster,
};
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_template_place::GeneratedEntity;
use mcrs_minecraft_worldgen_template_place::{
    CompiledChain, EntitySpawning, Placement, SettingsRandom, place_template,
};
use mcrs_minecraft_worldgen_tree_place::decorator::TreeSink;
use mcrs_minecraft_worldgen_tree_place::tree::{CompiledTree, place_tree};
use mcrs_minecraft_worldgen_underground_place::crevasse::{CompiledCrevasse, place_crevasse};
use mcrs_minecraft_worldgen_underground_place::neighbor_spread::{
    CompiledNeighborSpread, place_random_neighbor_spread,
};
use mcrs_minecraft_worldgen_underground_place::ore_modern::{
    CompiledOre, OreScratch, place_modern_ore,
};
use mcrs_minecraft_worldgen_underground_place::speleothem::{
    CompiledLargeSpeleothem, CompiledSpeleothemCluster, place_large_speleothem,
    place_speleothem_cluster,
};
use mcrs_minecraft_worldgen_underground_place::speleothem_single::{
    CompiledSpeleothem, place_speleothem,
};
use mcrs_minecraft_worldgen_underground_place::spring::{CompiledSpring, place_spring};
use mcrs_minecraft_worldgen_underground_place::terrain_skin::{
    CompiledBlueIce, CompiledDisk, CompiledFreezeTopLayer, CompiledUnderwaterMagma, place_blue_ice,
    place_disk, place_freeze_top_layer, place_underwater_magma,
};
use mcrs_minecraft_worldgen_vegetation_place::bamboo::{CompiledBamboo, place_bamboo};
use mcrs_minecraft_worldgen_vegetation_place::block_column::{
    CompiledBlockColumn, place_block_column,
};
use mcrs_minecraft_worldgen_vegetation_place::chorus_plant::{
    CompiledChorusPlant, place_chorus_plant,
};
use mcrs_minecraft_worldgen_vegetation_place::coral::{place_coral_claw, place_coral_tree};
use mcrs_minecraft_worldgen_vegetation_place::fallen_tree::{
    CompiledFallenTree, place_fallen_tree,
};
use mcrs_minecraft_worldgen_vegetation_place::huge_fungus::{
    CompiledHugeFungus, place_huge_fungus,
};
use mcrs_minecraft_worldgen_vegetation_place::huge_mushroom::{
    CompiledHugeMushroom, place_huge_mushroom,
};
use mcrs_minecraft_worldgen_vegetation_place::multiface_growth::{
    CompiledMultifaceGrowth, place_multiface_growth,
};
use mcrs_minecraft_worldgen_vegetation_place::patch::{
    CompiledVegetationPatch, place_vegetation_patch,
};
use mcrs_minecraft_worldgen_vegetation_place::sculk_patch::{
    CompiledSculkPatch, place_sculk_patch,
};
use mcrs_minecraft_worldgen_vegetation_place::simple_block::{
    CompiledSimpleBlock, place_simple_block,
};
use mcrs_minecraft_worldgen_vegetation_place::vines::place_vines;
use mcrs_voxel::{BlockPos, BoundingBox};

pub enum Generator {
    Ore(CompiledOre),
    Tree(Box<CompiledTree>),
    RandomSelector {
        features: Vec<(f32, Nested)>,
        default: Box<Nested>,
    },
    WeightedRandomSelector(Vec<(i32, Nested)>),
    RandomBooleanSelector {
        feature_true: Box<Nested>,
        feature_false: Box<Nested>,
    },
    FallenTree(Box<CompiledFallenTree>),
    RootSystem {
        config: Box<CompiledRootSystem>,
        feature: Box<Nested>,
    },
    SimpleBlock(Box<CompiledSimpleBlock>),
    BlockColumn(Box<CompiledBlockColumn>),
    BlockPile(CompiledBlockPile),
    MultifaceGrowth(Box<CompiledMultifaceGrowth>),
    Vines([VoxelId; 6]),
    RandomNeighborSpread(Box<CompiledNeighborSpread>),
    Overlay(Vec<Nested>),
    Sequence(Vec<Nested>),
    ScatteredOre(CompiledOre),
    VegetationPatch {
        config: Box<CompiledVegetationPatch>,
        feature: Box<Nested>,
    },
    Disk(Box<CompiledDisk>),
    BlockBlob(CompiledBlockBlob),
    ReplaceBlobs(CompiledReplaceBlobs),
    Delta(Box<CompiledDelta>),
    UnderwaterMagma(CompiledUnderwaterMagma),
    BlueIce(CompiledBlueIce),
    FreezeTopLayer(Box<CompiledFreezeTopLayer>),
    Spring(CompiledSpring),
    MonsterRoom(Box<CompiledMonsterRoom>),
    BonusChest(CompiledBonusChest),
    Lake(Box<CompiledLake>),
    Geode(Box<CompiledGeode>),
    SpeleothemCluster(Box<CompiledSpeleothemCluster>),
    LargeSpeleothem(Box<CompiledLargeSpeleothem>),
    Crevasse(Box<CompiledCrevasse>),
    Bamboo(CompiledBamboo),
    ChorusPlant(Box<CompiledChorusPlant>),
    HugeFungus(Box<CompiledHugeFungus>),
    HugeMushroom(Box<CompiledHugeMushroom>),
    Iceberg(CompiledIceberg),
    Spike(CompiledSpike),
    Speleothem(Box<CompiledSpeleothem>),
    CoralTree(Box<Nested>),
    CoralClaw(Box<Nested>),
    SingleBlockPillar {
        config: Box<CompiledSingleBlockPillar>,
        cap: Option<Box<Nested>>,
    },
    ProjectedPatchySquare(Box<CompiledProjectedPatchySquare>),
    SculkPatch(Box<CompiledSculkPatch>),
    SteppedColumnCluster(Box<CompiledSteppedColumnCluster>),
    NoOp,
    EndPlatform(CompiledEndPlatform),
    VoidStartPlatform(CompiledVoidStartPlatform),
    EndPodium(CompiledEndPodium),
    EndGateway(CompiledEndGateway),
    EndIsland(CompiledEndIsland),
    EndSpikes(Box<CompiledEndSpikes>),
    FillLayer(CompiledFillLayer),
    ReplaceSingleBlock(CompiledOre),
    BetaPopulate(Box<BetaPopulate>),
    Template(Box<CompiledTemplateFeature>),
    Fossil(Box<CompiledFossil>),
}

pub struct CompiledTemplateFeature {
    pub(crate) entries: Vec<(i32, FrozenTemplate, Vec<Rotation>)>,
    pub(crate) chain: CompiledChain,
}

pub struct CompiledFossil {
    pub(crate) pairs: Vec<(FrozenTemplate, FrozenTemplate)>,
    pub(crate) fossil_chain: CompiledChain,
    pub(crate) overlay_chain: CompiledChain,
    pub(crate) max_empty_corners: usize,
}

pub struct BetaPopulate {
    pub(crate) ids: BetaOreBlockIds,
    pub(crate) world_seed: i64,
}

pub struct Nested {
    pub placement: Vec<Modifier>,
    pub generator: Option<Generator>,
}

pub struct StepFeature {
    pub name: String,
    pub nested: Nested,
}

pub struct Run<'a> {
    pub world: &'a WorldStates,
    pub spawns: Vec<GeneratedEntity>,
    pub moss_patch: Option<&'a Generator>,
    pub scratch: RunScratch,
}

#[derive(Default)]
pub struct RunScratch {
    placers: Vec<PlacerScratch>,
    ore: OreScratch,
}

struct TreeRun<'r, 'a, 'c, C> {
    run: &'r mut Run<'a>,
    carries: &'c C,
}

impl<W: WorldGenVolume, C: Fn(u16) -> bool> TreeSink<W> for TreeRun<'_, '_, '_, C> {
    fn moss_patch(&mut self, region: &mut W, rng: &mut WorldgenRandom, at: BlockPos) {
        if let Some(generator) = self.run.moss_patch {
            generator.place(self.run, region, rng, at, self.carries);
        }
    }
}

impl Nested {
    fn places_something(&self) -> bool {
        self.generator
            .as_ref()
            .is_some_and(Generator::places_something)
    }

    pub fn place<W: WorldGenVolume>(
        &self,
        run: &mut Run,
        region: &mut W,
        rng: &mut WorldgenRandom,
        at: BlockPos,
        carries: &impl Fn(u16) -> bool,
    ) -> bool {
        let generator = self.generator.as_ref();
        let mut scratch = run.scratch.placers.pop().unwrap_or_default();
        let placed = place(
            &self.placement,
            region,
            &mut scratch,
            at,
            rng,
            carries,
            |region, rng, pos| {
                generator.is_some_and(|generator| generator.place(run, region, rng, pos, carries))
            },
        );
        run.scratch.placers.push(scratch);
        placed
    }
}

impl Generator {
    pub fn places_something(&self) -> bool {
        let any = |nested: &[Nested]| nested.iter().any(Nested::places_something);
        match self {
            Generator::RandomSelector { features, default } => {
                features.iter().any(|(_, nested)| nested.places_something())
                    || default.places_something()
            }
            Generator::WeightedRandomSelector(features) => {
                features.iter().any(|(_, nested)| nested.places_something())
            }
            Generator::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => feature_true.places_something() || feature_false.places_something(),
            Generator::Overlay(features) | Generator::Sequence(features) => any(features),
            Generator::CoralTree(nested) | Generator::CoralClaw(nested) => {
                nested.places_something()
            }
            Generator::RootSystem { .. }
            | Generator::VegetationPatch { .. }
            | Generator::SingleBlockPillar { .. } => true,
            Generator::NoOp => false,
            _ => true,
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm per generator kind")]
    pub fn place<W: WorldGenVolume>(
        &self,
        run: &mut Run,
        region: &mut W,
        rng: &mut WorldgenRandom,
        at: BlockPos,
        carries: &impl Fn(u16) -> bool,
    ) -> bool {
        match self {
            Generator::Ore(ore) => place_modern_ore(ore, region, rng, at, &mut run.scratch.ore),
            Generator::Tree(tree) => place_tree::<W>(
                tree,
                run.world,
                region,
                rng,
                &mut TreeRun { run, carries },
                at,
            ),
            Generator::RandomSelector { features, default } => {
                for (chance, nested) in features {
                    if rng.next_f32() < *chance {
                        return nested.place(run, region, rng, at, carries);
                    }
                }
                default.place(run, region, rng, at, carries)
            }
            Generator::WeightedRandomSelector(features) => {
                match pick_weighted_by(features, |(weight, _)| *weight, rng) {
                    Some((_, nested)) => nested.place(run, region, rng, at, carries),
                    None => false,
                }
            }
            Generator::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => {
                let nested = if rng.next_bool() {
                    feature_true
                } else {
                    feature_false
                };
                nested.place(run, region, rng, at, carries)
            }
            Generator::FallenTree(tree) => place_fallen_tree(
                tree,
                run.world,
                region,
                rng,
                &mut TreeRun { run, carries },
                at,
            ),
            Generator::RootSystem { config, feature } => {
                place_root_system(config, run.world, region, rng, at, |region, rng, pos| {
                    feature.place(run, region, rng, pos, carries)
                })
            }
            Generator::SimpleBlock(config) => place_simple_block(config, region, rng, at),
            Generator::BlockColumn(config) => place_block_column(config, region, rng, at),
            Generator::BlockPile(config) => place_block_pile(config, region, rng, at),
            Generator::MultifaceGrowth(config) => place_multiface_growth(config, region, rng, at),
            Generator::Vines(vine) => place_vines(vine, region, at),
            Generator::RandomNeighborSpread(config) => {
                place_random_neighbor_spread(config, region, rng, at)
            }
            Generator::Overlay(features) => features.iter().fold(false, |placed, nested| {
                nested.place(run, region, rng, at, carries) | placed
            }),
            Generator::Sequence(features) => features
                .iter()
                .all(|nested| nested.place(run, region, rng, at, carries)),
            Generator::ScatteredOre(ore) => ore.place_scattered(region, rng, at),
            Generator::VegetationPatch { config, feature } => {
                place_vegetation_patch(config, region, rng, at, |region, rng, pos| {
                    feature.place(run, region, rng, pos, carries)
                })
            }
            Generator::Disk(config) => place_disk(config, region, rng, at),
            Generator::BlockBlob(config) => place_block_blob(config, region, rng, at),
            Generator::ReplaceBlobs(config) => place_replace_blobs(config, region, rng, at),
            Generator::Delta(config) => place_delta(config, region, rng, at),
            Generator::UnderwaterMagma(config) => {
                place_underwater_magma(config, run.world, region, rng, at)
            }
            Generator::BlueIce(config) => place_blue_ice(config, run.world, region, rng, at),
            Generator::FreezeTopLayer(config) => {
                place_freeze_top_layer(config, run.world, region, at)
            }
            Generator::Spring(config) => place_spring(config, region, rng, at),
            Generator::MonsterRoom(config) => {
                place_monster_room(config, run.world, region, rng, at)
            }
            Generator::BonusChest(config) => place_bonus_chest(config, run.world, region, rng, at),
            Generator::Lake(config) => place_lake(config, run.world, region, rng, at),
            Generator::Geode(config) => place_geode(config, region, rng, at),
            Generator::SpeleothemCluster(config) => {
                place_speleothem_cluster(config, run.world, region, rng, at)
            }
            Generator::LargeSpeleothem(config) => {
                place_large_speleothem(config, run.world, region, rng, at)
            }
            Generator::Crevasse(config) => place_crevasse(config, region, rng, at),
            Generator::Bamboo(config) => place_bamboo(config, region, rng, at),
            Generator::ChorusPlant(config) => place_chorus_plant(config, region, rng, at),
            Generator::HugeFungus(config) => place_huge_fungus(config, region, rng, at),
            Generator::HugeMushroom(config) => place_huge_mushroom(config, region, rng, at),
            Generator::Iceberg(config) => place_iceberg(config, region, rng, at),
            Generator::Spike(config) => place_spike(config, region, rng, at),
            Generator::Speleothem(config) => place_speleothem(config, region, rng, at),
            Generator::CoralTree(feature) => {
                place_coral_tree(region, rng, at, |region, rng, pos| {
                    feature.place(run, region, rng, pos, carries)
                })
            }
            Generator::CoralClaw(feature) => {
                place_coral_claw(region, rng, at, |region, rng, pos| {
                    feature.place(run, region, rng, pos, carries)
                })
            }
            Generator::SingleBlockPillar { config, cap } => {
                place_single_block_pillar(config, region, rng, at, |region, rng, pos| {
                    cap.as_ref()
                        .is_some_and(|cap| cap.place(run, region, rng, pos, carries))
                })
            }
            Generator::ProjectedPatchySquare(config) => {
                place_projected_random_patchy_square(config, region, rng, at)
            }
            Generator::SculkPatch(config) => place_sculk_patch(config, region, rng, at),
            Generator::SteppedColumnCluster(config) => {
                place_stepped_column_cluster(config, region, rng, at)
            }
            Generator::NoOp => true,
            Generator::EndPlatform(config) => place_end_platform(config, region, at),
            Generator::VoidStartPlatform(config) => place_void_start_platform(config, region, at),
            Generator::EndPodium(config) => place_end_podium(config, region, at),
            Generator::EndGateway(config) => place_end_gateway(config, region, at),
            Generator::EndIsland(config) => place_end_island(config, region, rng, at),
            Generator::EndSpikes(config) => place_end_spike(config, region, rng, at),
            Generator::FillLayer(config) => place_fill_layer(config, region, at),
            Generator::BetaPopulate(populate) => {
                let mut denied = DeniedAccesses::default();
                apply_beta_ores_in(
                    region,
                    &mut denied,
                    at.x >> 4,
                    at.z >> 4,
                    populate.world_seed,
                    &populate.ids,
                );
                region.denied_accesses().merge(denied);
                true
            }
            Generator::ReplaceSingleBlock(config) => config.place_single(region, rng, at),
            Generator::Template(config) => {
                let Some((_, template, rotations)) =
                    pick_weighted_by(&config.entries, |(weight, _, _)| *weight, rng)
                else {
                    return false;
                };
                if rotations.is_empty() {
                    return false;
                }
                let Some(&rotation) =
                    rotations.get(rng.next_i32_bound(rotations.len() as i32) as usize)
                else {
                    return false;
                };
                let half = |axis: usize| i32::from(template.size[axis]) / 2;
                let position = *at
                    + rotation.rotate(Direction::West).normal() * half(0)
                    + rotation.rotate(Direction::North).normal() * half(2);
                if template.palettes.is_empty() {
                    return false;
                }
                let palette = rng.next_i32_bound(template.palettes.len() as i32) as usize;
                place_template(
                    &Placement {
                        template,
                        jigsaws: &[],
                        palette,
                        position,
                        reference: position,
                        rotation,
                        mirror: Mirror::None,
                        pivot: IVec3::ZERO,
                        random: SettingsRandom::Stream,
                        clip: None,
                        chain: &config.chain,
                        liquid: LiquidSettings::ApplyWaterlogging,
                        entities: EntitySpawning::Skip,
                    },
                    region,
                    rng,
                    &mut run.spawns,
                )
            }
            Generator::Fossil(config) => place_fossil(config, region, rng, at, &mut run.spawns),
        }
    }
}

fn place_fossil<W: WorldGenVolume>(
    config: &CompiledFossil,
    region: &mut W,
    rng: &mut WorldgenRandom,
    at: BlockPos,
    spawns: &mut Vec<GeneratedEntity>,
) -> bool {
    let rotation = mcrs_minecraft_worldgen_structure::orient::random_rotation(rng);
    if config.pairs.is_empty() {
        return false;
    }
    let Some((fossil, overlay)) = config
        .pairs
        .get(rng.next_i32_bound(config.pairs.len() as i32) as usize)
    else {
        return false;
    };
    let extent = region.extent();
    let chunk_min = IVec3::new((at.x >> 4) * 16, extent.min_y, (at.z >> 4) * 16);
    let clip = BoundingBox {
        min: (chunk_min - IVec3::new(16, 0, 16)).into(),
        max: (chunk_min + IVec3::new(31, extent.depth - 1, 31)).into(),
    };
    let [size_x, _, size_z] = fossil.size.map(i32::from);
    let (span_x, span_z) = match rotation {
        Rotation::Clockwise90 | Rotation::Counterclockwise90 => (size_z, size_x),
        _ => (size_x, size_z),
    };
    let low = *at - IVec3::new(span_x / 2, 0, span_z / 2);
    let mut lowest_surface = at.y;
    for x in 0..span_x {
        for z in 0..span_z {
            lowest_surface = lowest_surface.min(region.height(
                HeightmapName::OceanFloorWg,
                low.x + x,
                low.z + z,
            ));
        }
    }
    let target_y = (lowest_surface - 15 - rng.next_i32_bound(10)).max(extent.min_y + 10);
    let target =
        zero_position_with_transform(low.with_y(target_y), Mirror::None, rotation, size_x, size_z);
    let empty_corners = PieceBox::new(bounding_box(
        fossil.size,
        target,
        rotation,
        Mirror::None,
        IVec3::ZERO,
    ))
    .corners()
    .into_iter()
    .filter(|&corner| {
        let state = region.get(corner).0 as usize;
        let world = region.world();
        world.air_states.contains(state)
            || world.lava_states.contains(state)
            || world.water_states.contains(state)
    })
    .count();
    if empty_corners > config.max_empty_corners {
        return false;
    }
    for (template, chain) in [
        (fossil, &config.fossil_chain),
        (overlay, &config.overlay_chain),
    ] {
        if template.palettes.is_empty() {
            continue;
        }
        let palette = rng.next_i32_bound(template.palettes.len() as i32) as usize;
        place_template(
            &Placement {
                template,
                jigsaws: &[],
                palette,
                position: target,
                reference: target,
                rotation,
                mirror: Mirror::None,
                pivot: IVec3::ZERO,
                random: SettingsRandom::Stream,
                clip: Some(clip),
                chain,
                liquid: LiquidSettings::ApplyWaterlogging,
                entities: EntitySpawning::Skip,
            },
            region,
            rng,
            spawns,
        );
    }
    true
}

pub fn decoration_seed(world_seed: i64, origin_x: i32, origin_z: i32) -> i64 {
    let mut rng = WorldgenRandom::new(world_seed as u64);
    let a = rng.next_java_long() | 1;
    let b = rng.next_java_long() | 1;
    i64::from(origin_x)
        .wrapping_mul(a)
        .wrapping_add(i64::from(origin_z).wrapping_mul(b))
        ^ world_seed
}
