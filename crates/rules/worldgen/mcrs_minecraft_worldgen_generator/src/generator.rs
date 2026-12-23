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
    Modifier, OreBuffers, PlacerBuffers, Site, TreeBuffers, WorldGenVolume, place,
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
use mcrs_minecraft_worldgen_underground_place::ore_modern::{CompiledOre, place_modern_ore};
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

pub(crate) struct StepFeature {
    pub name: String,
    pub nested: Nested,
}

pub struct Run<'a> {
    pub spawns: Vec<GeneratedEntity>,
    pub moss_patch: Option<&'a Generator>,
    pub nested: &'a mut Vec<PlacerBuffers>,
    pub ore: &'a mut OreBuffers,
    pub tree: &'a mut Vec<TreeBuffers>,
}

struct TreeRun<'r, 'a, 'c, C> {
    run: &'r mut Run<'a>,
    carries: &'c C,
}

impl<W: WorldGenVolume, C: Fn(u8) -> bool> TreeSink<W> for TreeRun<'_, '_, '_, C> {
    fn moss_patch(&mut self, site: &mut Site<'_, W>, at: BlockPos) {
        if let Some(generator) = self.run.moss_patch {
            generator.place(self.run, site, at, self.carries);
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
        site: &mut Site<'_, W>,
        at: BlockPos,
        carries: &impl Fn(u8) -> bool,
    ) -> bool {
        let generator = self.generator.as_ref();
        let mut buffers = run.nested.pop().unwrap_or_default();
        let placed = place(
            &self.placement,
            site,
            &mut buffers,
            at,
            carries,
            |site, pos| generator.is_some_and(|generator| generator.place(run, site, pos, carries)),
        );
        run.nested.push(buffers);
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
        site: &mut Site<'_, W>,
        at: BlockPos,
        carries: &impl Fn(u8) -> bool,
    ) -> bool {
        match self {
            Generator::Ore(ore) => place_modern_ore(ore, site, at, run.ore),
            Generator::Tree(tree) => {
                let mut buffers = run.tree.pop().unwrap_or_default();
                let placed =
                    place_tree::<W>(tree, site, &mut TreeRun { run, carries }, &mut buffers, at);
                run.tree.push(buffers);
                placed
            }
            Generator::RandomSelector { features, default } => {
                for (chance, nested) in features {
                    if site.rng.next_f32() < *chance {
                        return nested.place(run, site, at, carries);
                    }
                }
                default.place(run, site, at, carries)
            }
            Generator::WeightedRandomSelector(features) => {
                match pick_weighted_by(features, |(weight, _)| *weight, site.rng) {
                    Some((_, nested)) => nested.place(run, site, at, carries),
                    None => false,
                }
            }
            Generator::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => {
                let nested = if site.rng.next_bool() {
                    feature_true
                } else {
                    feature_false
                };
                nested.place(run, site, at, carries)
            }
            Generator::FallenTree(tree) => {
                let mut buffers = run.tree.pop().unwrap_or_default();
                let placed =
                    place_fallen_tree(tree, site, &mut TreeRun { run, carries }, &mut buffers, at);
                run.tree.push(buffers);
                placed
            }
            Generator::RootSystem { config, feature } => {
                place_root_system(config, site, at, |site, pos| {
                    feature.place(run, site, pos, carries)
                })
            }
            Generator::SimpleBlock(config) => place_simple_block(config, site, at),
            Generator::BlockColumn(config) => place_block_column(config, site, at),
            Generator::BlockPile(config) => place_block_pile(config, site, at),
            Generator::MultifaceGrowth(config) => place_multiface_growth(config, site, at),
            Generator::Vines(vine) => place_vines(vine, site, at),
            Generator::RandomNeighborSpread(config) => {
                place_random_neighbor_spread(config, site, at)
            }
            Generator::Overlay(features) => features.iter().fold(false, |placed, nested| {
                nested.place(run, site, at, carries) | placed
            }),
            Generator::Sequence(features) => features
                .iter()
                .all(|nested| nested.place(run, site, at, carries)),
            Generator::ScatteredOre(ore) => ore.place_scattered(site, at),
            Generator::VegetationPatch { config, feature } => {
                let mut buffers = run.tree.pop().unwrap_or_default();
                let placed = place_vegetation_patch(config, site, &mut buffers, at, |site, pos| {
                    feature.place(run, site, pos, carries)
                });
                run.tree.push(buffers);
                placed
            }
            Generator::Disk(config) => place_disk(config, site, at),
            Generator::BlockBlob(config) => place_block_blob(config, site, at),
            Generator::ReplaceBlobs(config) => place_replace_blobs(config, site, at),
            Generator::Delta(config) => place_delta(config, site, at),
            Generator::UnderwaterMagma(config) => place_underwater_magma(config, site, at),
            Generator::BlueIce(config) => place_blue_ice(config, site, at),
            Generator::FreezeTopLayer(config) => place_freeze_top_layer(config, site, at),
            Generator::Spring(config) => place_spring(config, site, at),
            Generator::MonsterRoom(config) => place_monster_room(config, site, at),
            Generator::BonusChest(config) => place_bonus_chest(config, site, at),
            Generator::Lake(config) => place_lake(config, site, at),
            Generator::Geode(config) => place_geode(config, site, at),
            Generator::SpeleothemCluster(config) => place_speleothem_cluster(config, site, at),
            Generator::LargeSpeleothem(config) => place_large_speleothem(config, site, at),
            Generator::Crevasse(config) => place_crevasse(config, site, at),
            Generator::Bamboo(config) => place_bamboo(config, site, at),
            Generator::ChorusPlant(config) => place_chorus_plant(config, site, at),
            Generator::HugeFungus(config) => place_huge_fungus(config, site, at),
            Generator::HugeMushroom(config) => place_huge_mushroom(config, site, at),
            Generator::Iceberg(config) => place_iceberg(config, site, at),
            Generator::Spike(config) => place_spike(config, site, at),
            Generator::Speleothem(config) => place_speleothem(config, site, at),
            Generator::CoralTree(feature) => {
                place_coral_tree(site, at, |site, pos| feature.place(run, site, pos, carries))
            }
            Generator::CoralClaw(feature) => {
                place_coral_claw(site, at, |site, pos| feature.place(run, site, pos, carries))
            }
            Generator::SingleBlockPillar { config, cap } => {
                place_single_block_pillar(config, site, at, |site, pos| {
                    cap.as_ref()
                        .is_some_and(|cap| cap.place(run, site, pos, carries))
                })
            }
            Generator::ProjectedPatchySquare(config) => {
                place_projected_random_patchy_square(config, site, at)
            }
            Generator::SculkPatch(config) => place_sculk_patch(config, site, at),
            Generator::SteppedColumnCluster(config) => {
                place_stepped_column_cluster(config, site, at)
            }
            Generator::NoOp => true,
            Generator::EndPlatform(config) => place_end_platform(config, site, at),
            Generator::VoidStartPlatform(config) => place_void_start_platform(config, site, at),
            Generator::EndPodium(config) => place_end_podium(config, site, at),
            Generator::EndGateway(config) => place_end_gateway(config, site, at),
            Generator::EndIsland(config) => place_end_island(config, site, at),
            Generator::EndSpikes(config) => place_end_spike(config, site, at),
            Generator::FillLayer(config) => place_fill_layer(config, site, at),
            Generator::BetaPopulate(populate) => {
                apply_beta_ores_in(
                    site,
                    at.x >> 4,
                    at.z >> 4,
                    populate.world_seed,
                    &populate.ids,
                );
                true
            }
            Generator::ReplaceSingleBlock(config) => config.place_single(site, at),
            Generator::Template(config) => {
                let Some((_, template, rotations)) =
                    pick_weighted_by(&config.entries, |(weight, _, _)| *weight, site.rng)
                else {
                    return false;
                };
                if rotations.is_empty() {
                    return false;
                }
                let Some(&rotation) =
                    rotations.get(site.rng.next_i32_bound(rotations.len() as i32) as usize)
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
                let palette = site.rng.next_i32_bound(template.palettes.len() as i32) as usize;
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
                    site,
                    &mut run.spawns,
                )
            }
            Generator::Fossil(config) => place_fossil(config, site, at, &mut run.spawns),
        }
    }
}

fn place_fossil<W: WorldGenVolume>(
    config: &CompiledFossil,
    site: &mut Site<'_, W>,
    at: BlockPos,
    spawns: &mut Vec<GeneratedEntity>,
) -> bool {
    let rotation = mcrs_minecraft_worldgen_structure::orient::random_rotation(site.rng);
    if config.pairs.is_empty() {
        return false;
    }
    let Some((fossil, overlay)) = config
        .pairs
        .get(site.rng.next_i32_bound(config.pairs.len() as i32) as usize)
    else {
        return false;
    };
    let extent = site.volume.extent();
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
            lowest_surface =
                lowest_surface.min(site.height(HeightmapName::OceanFloorWg, low.x + x, low.z + z));
        }
    }
    let target_y = (lowest_surface - 15 - site.rng.next_i32_bound(10)).max(extent.min_y + 10);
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
        let state = site.get(corner).0 as usize;
        site.states.air_states.contains(state)
            || site.states.lava_states.contains(state)
            || site.states.water_states.contains(state)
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
        let palette = site.rng.next_i32_bound(template.palettes.len() as i32) as usize;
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
            site,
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
