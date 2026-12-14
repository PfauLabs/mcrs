use crate::beta_ores::BetaOreBlockIds;
use crate::generator::{BetaPopulate, CompiledFossil, CompiledTemplateFeature, Generator, Nested};
use crate::resolver::{
    Compiled, Resolver, horizontal_facings, missing, multiface_states, set, union_masks, with_bits,
};
use crate::template_names::check_block_entity_ids;
use crate::trees::{compile_decorator, compile_provider, compile_tree};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Rotation;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_value_provider::IntProvider as IntProviderRef;
use mcrs_minecraft_worldgen_feature::compile::{
    FeatureCompileError, LoadedFeatures, StateQuery, compile_placement, compile_predicate,
    compile_rule, state_named,
};
use mcrs_minecraft_worldgen_feature::placer::{Modifier, Predicate, WorldStates};
use mcrs_minecraft_worldgen_feature::proto::{
    BlockReplacement, Feature, PlacedFeature, ProcessorList, SpeleothemBaseTransformer,
    StructureProcessor, WeightedPlacedFeature, processor_list,
};
use mcrs_minecraft_worldgen_feature::template::FrozenTemplate;
use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;
use mcrs_minecraft_worldgen_feature_place::blob::{
    CompiledBlockBlob, CompiledDelta, CompiledReplaceBlobs,
};
use mcrs_minecraft_worldgen_feature_place::block_pile::CompiledBlockPile;
use mcrs_minecraft_worldgen_feature_place::end::{
    CompiledEndGateway, CompiledEndIsland, CompiledEndPlatform, CompiledEndPodium,
    CompiledEndSpikes, CompiledVoidStartPlatform, seed_spikes,
};
use mcrs_minecraft_worldgen_feature_place::fill_layer::CompiledFillLayer;
use mcrs_minecraft_worldgen_feature_place::geode::{CompiledGeode, GeodeCrystal};
use mcrs_minecraft_worldgen_feature_place::iceberg::CompiledIceberg;
use mcrs_minecraft_worldgen_feature_place::lake::CompiledLake;
use mcrs_minecraft_worldgen_feature_place::projected_patchy_square::CompiledProjectedPatchySquare;
use mcrs_minecraft_worldgen_feature_place::room::{CompiledBonusChest, CompiledMonsterRoom};
use mcrs_minecraft_worldgen_feature_place::root_system::CompiledRootSystem;
use mcrs_minecraft_worldgen_feature_place::single_block_pillar::CompiledSingleBlockPillar;
use mcrs_minecraft_worldgen_feature_place::spike::CompiledSpike;
use mcrs_minecraft_worldgen_feature_place::stepped_column::CompiledSteppedColumnCluster;
use mcrs_minecraft_worldgen_template_place::{ChainKind, block_mask, compile_chain};
use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::tree_tables::TreeTables;
use mcrs_minecraft_worldgen_underground_place::crevasse::CompiledCrevasse;
use mcrs_minecraft_worldgen_underground_place::neighbor_spread::CompiledNeighborSpread;
use mcrs_minecraft_worldgen_underground_place::ore_modern::{CompiledOre, OreReplacement};
use mcrs_minecraft_worldgen_underground_place::speleothem::{
    CompiledLargeSpeleothem, CompiledSpeleothemCluster, PointedStates,
};
use mcrs_minecraft_worldgen_underground_place::speleothem_single::CompiledSpeleothem;
use mcrs_minecraft_worldgen_underground_place::spring::CompiledSpring;
use mcrs_minecraft_worldgen_underground_place::terrain_skin::{
    CompiledBlueIce, CompiledDisk, CompiledFreezeTopLayer, CompiledUnderwaterMagma,
};
use mcrs_minecraft_worldgen_vegetation_place::bamboo::CompiledBamboo;
use mcrs_minecraft_worldgen_vegetation_place::block_column::{ColumnLayer, CompiledBlockColumn};
use mcrs_minecraft_worldgen_vegetation_place::chorus_plant::CompiledChorusPlant;
use mcrs_minecraft_worldgen_vegetation_place::fallen_tree::CompiledFallenTree;
use mcrs_minecraft_worldgen_vegetation_place::huge_fungus::CompiledHugeFungus;
use mcrs_minecraft_worldgen_vegetation_place::huge_mushroom::{CompiledHugeMushroom, MushroomCap};
use mcrs_minecraft_worldgen_vegetation_place::multiface_growth::{
    CompiledMultifaceGrowth, valid_directions,
};
use mcrs_minecraft_worldgen_vegetation_place::patch::{CompiledVegetationPatch, PatchWater};
use mcrs_minecraft_worldgen_vegetation_place::sculk_patch::CompiledSculkPatch;
use mcrs_minecraft_worldgen_vegetation_place::simple_block::CompiledSimpleBlock;
use std::sync::Arc;

#[expect(
    clippy::too_many_lines,
    reason = "compiles each feature type to its generator with one arm per type"
)]
pub(crate) fn compile_generator(
    feature: &Feature,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Generator> {
    Ok(match feature {
        Feature::Ore {
            targets,
            size,
            discard_chance_on_air_exposure,
        }
        | Feature::ScatteredOre {
            targets,
            size,
            discard_chance_on_air_exposure,
        } => {
            let ore = compile_ore(
                targets,
                size.0,
                discard_chance_on_air_exposure.0 as f32,
                resolver,
            )?;
            if matches!(feature, Feature::Ore { .. }) {
                Generator::Ore(ore)
            } else {
                Generator::ScatteredOre(ore)
            }
        }
        Feature::Tree(config) => {
            Generator::Tree(Box::new(compile_tree(config, trees, resolver, world)?))
        }
        Feature::RandomSelector { features, default } => {
            let entries = features
                .iter()
                .map(|entry: &WeightedPlacedFeature| {
                    Ok((
                        entry.chance.0 as f32,
                        compile_nested(&entry.feature, trees, resolver, world, corpus)?,
                    ))
                })
                .collect::<Compiled<Vec<_>>>()?;
            Generator::RandomSelector {
                features: entries,
                default: Box::new(compile_nested(default, trees, resolver, world, corpus)?),
            }
        }
        Feature::SimpleRandomSelector { features } => {
            let entries = corpus
                .placed_set(features)?
                .iter()
                .map(|holder| Ok((1, compile_nested(holder, trees, resolver, world, corpus)?)))
                .collect::<Compiled<Vec<_>>>()?;
            Generator::WeightedRandomSelector(entries)
        }
        Feature::RandomBooleanSelector {
            feature_true,
            feature_false,
        } => Generator::RandomBooleanSelector {
            feature_true: Box::new(compile_nested(
                feature_true,
                trees,
                resolver,
                world,
                corpus,
            )?),
            feature_false: Box::new(compile_nested(
                feature_false,
                trees,
                resolver,
                world,
                corpus,
            )?),
        },
        Feature::FallenTree {
            trunk_provider,
            log_length,
            stump_decorators,
            log_decorators,
        } => Generator::FallenTree(Box::new(CompiledFallenTree {
            trunk_provider: compile_provider(trunk_provider, resolver, world)?,
            log_length: log_length.clone(),
            stump_decorators: stump_decorators
                .iter()
                .map(|d| compile_decorator(d, resolver, world))
                .collect::<Compiled<_>>()?,
            log_decorators: log_decorators
                .iter()
                .map(|d| compile_decorator(d, resolver, world))
                .collect::<Compiled<_>>()?,
            tables: trees.clone(),
        })),
        Feature::RootSystem {
            feature: nested,
            required_vertical_space_for_tree,
            level_test_distance,
            max_level_deviation,
            root_radius,
            root_replaceable,
            root_state_provider,
            root_placement_attempts,
            root_column_max_height,
            hanging_root_radius,
            hanging_roots_vertical_span,
            hanging_root_state_provider,
            hanging_root_placement_attempts,
            allowed_vertical_water_for_tree,
            allowed_tree_position,
        } => {
            let hanging = compile_provider(hanging_root_state_provider, resolver, world)?;
            let hanging_survive = match &hanging {
                StateProvider::Simple(state) => resolver
                    .block_of_state(*state)
                    .and_then(|block| trees.survive.get(&block).cloned()),
                _ => None,
            };
            let config = CompiledRootSystem {
                required_vertical_space_for_tree: required_vertical_space_for_tree.0,
                level_test_distance: level_test_distance.0,
                max_level_deviation: max_level_deviation.0,
                root_radius: root_radius.0,
                root_replaceable: resolver.mask(StateQuery::Blocks(root_replaceable))?,
                root_state_provider: compile_provider(root_state_provider, resolver, world)?,
                root_placement_attempts: root_placement_attempts.0,
                root_column_max_height: root_column_max_height.0,
                hanging_root_radius: hanging_root_radius.0,
                hanging_roots_vertical_span: hanging_roots_vertical_span.0,
                hanging_root_state_provider: hanging,
                hanging_root_placement_attempts: hanging_root_placement_attempts.0,
                allowed_vertical_water_for_tree: allowed_vertical_water_for_tree.0,
                allowed_tree_position: compile_predicate(allowed_tree_position, resolver)?,
                hanging_survive,
            };
            Generator::RootSystem {
                config: Box::new(config),
                feature: Box::new(compile_nested(nested, trees, resolver, world, corpus)?),
            }
        }
        Feature::WeightedRandomSelector { features } => {
            let entries = features
                .iter()
                .filter(|entry| entry.weight.0 > 0)
                .map(|entry| {
                    Ok((
                        entry.weight.0,
                        compile_nested(&entry.data, trees, resolver, world, corpus)?,
                    ))
                })
                .collect::<Compiled<Vec<_>>>()?;
            Generator::WeightedRandomSelector(entries)
        }
        Feature::SimpleBlock {
            to_place,
            schedule_tick,
        } => Generator::SimpleBlock(Box::new(CompiledSimpleBlock {
            to_place: compile_provider(to_place, resolver, world)?,
            tables: resolver.tables.clone(),
            schedule_tick: *schedule_tick,
        })),
        Feature::BlockColumn {
            layers,
            direction,
            allowed_placement,
            prioritize_tip,
        } => Generator::BlockColumn(Box::new(CompiledBlockColumn {
            layers: layers
                .iter()
                .map(|layer| {
                    Ok(ColumnLayer {
                        height: layer.height.clone(),
                        provider: compile_provider(&layer.provider, resolver, world)?,
                    })
                })
                .collect::<Compiled<_>>()?,
            direction: *direction,
            allowed_placement: compile_predicate(allowed_placement, resolver)?,
            prioritize_tip: *prioritize_tip,
        })),
        Feature::BlockPile { state_provider } => Generator::BlockPile(CompiledBlockPile {
            state_provider: compile_provider(state_provider, resolver, world)?,
            dirt_path: block_mask(resolver, &[Block::DirtPath])?,
        }),
        Feature::MultifaceGrowth {
            block,
            can_place_on_floor,
            can_place_on_ceiling,
            can_place_on_wall,
            chance_of_spreading,
            can_be_placed_on,
            ..
        } => Generator::MultifaceGrowth(Box::new(CompiledMultifaceGrowth {
            states: missing(multiface_states(resolver.blocks(), block.as_str()), block)?,
            valid_directions: valid_directions(
                *can_place_on_ceiling,
                *can_place_on_floor,
                *can_place_on_wall,
            ),
            chance_of_spreading: chance_of_spreading.0 as f32,
            can_be_placed_on: resolver.mask(StateQuery::Blocks(can_be_placed_on))?,
        })),
        Feature::Vines => {
            Generator::Vines(missing(resolver.tables.vine, Block::Vine.as_static_str())?)
        }
        Feature::RandomNeighborSpread {
            block,
            accepted_neighbors,
            can_replace,
            attempts,
            xz_offset,
            y_offset,
        } => Generator::RandomNeighborSpread(Box::new(CompiledNeighborSpread {
            block: compile_provider(block, resolver, world)?,
            accepted_neighbors: resolver.mask(StateQuery::Blocks(accepted_neighbors))?,
            can_replace: compile_predicate(can_replace, resolver)?,
            attempts: attempts.0.clone(),
            xz_offset: xz_offset.0.clone(),
            y_offset: y_offset.0.clone(),
        })),
        Feature::Overlay { features } => Generator::Overlay(
            corpus
                .placed_set(features)?
                .iter()
                .map(|holder| compile_nested(holder, trees, resolver, world, corpus))
                .collect::<Compiled<_>>()?,
        ),
        Feature::Sequence { features } => {
            let entries: Vec<Nested> = corpus
                .placed_set(features)?
                .iter()
                .map(|holder| compile_nested(holder, trees, resolver, world, corpus))
                .collect::<Compiled<_>>()?;
            if entries.iter().any(|nested| nested.generator.is_none()) {
                return Err(FeatureCompileError::Unsupported(
                    "a sequence entry this build cannot place".to_owned(),
                ));
            }
            Generator::Sequence(entries)
        }
        Feature::VegetationPatch(config) => {
            compile_vegetation_patch(config, PatchWater::Dry, trees, resolver, world, corpus)?
        }
        Feature::WaterloggedVegetationPatch(config) => compile_vegetation_patch(
            config,
            PatchWater::Waterlogged,
            trees,
            resolver,
            world,
            corpus,
        )?,
        Feature::Disk {
            state_provider,
            target,
            radius,
            half_height,
        } => Generator::Disk(Box::new(CompiledDisk {
            state_provider: compile_provider(state_provider, resolver, world)?,
            target: compile_predicate(target, resolver)?,
            radius: radius.0.clone(),
            half_height: half_height.0,
        })),
        Feature::BlockBlob {
            state,
            can_place_on,
        } => Generator::BlockBlob(CompiledBlockBlob {
            state: resolver.resolve(state)?,
            can_place_on: compile_predicate(can_place_on, resolver)?,
        }),
        Feature::NetherrackReplaceBlobs {
            target,
            state,
            radius,
        } => Generator::ReplaceBlobs(CompiledReplaceBlobs {
            target: resolver.block_mask(&target.name)?,
            state: resolver.resolve(state)?,
            radius: radius.0.clone(),
        }),
        Feature::Delta {
            contents,
            rim,
            size,
            rim_size,
        } => Generator::Delta(Box::new(CompiledDelta {
            contents: resolver.resolve(contents)?,
            contents_block: resolver.block_mask(&contents.name)?,
            rim: resolver.resolve(rim)?,
            size: size.0.clone(),
            rim_size: rim_size.0.clone(),
            cannot_replace: block_mask(resolver, DELTA_CANNOT_REPLACE)?,
        })),
        Feature::UnderwaterMagma {
            floor_search_range,
            placement_radius_around_floor,
            placement_probability_per_valid_position,
        } => Generator::UnderwaterMagma(CompiledUnderwaterMagma {
            floor_search_range: floor_search_range.0,
            placement_radius_around_floor: placement_radius_around_floor.0,
            placement_probability_per_valid_position: placement_probability_per_valid_position.0
                as f32,
            magma: resolver.default_state_of(Block::MagmaBlock.id()),
        }),
        Feature::BlueIce => Generator::BlueIce(CompiledBlueIce {
            blue_ice: resolver.default_state_of(Block::BlueIce.id()),
            packed_ice: resolver.default_state_of(Block::PackedIce.id()),
            ice: resolver.default_state_of(Block::Ice.id()),
        }),
        Feature::FreezeTopLayer => {
            let snow = resolver.block_of(Block::Snow.id())?;
            Generator::FreezeTopLayer(Box::new(CompiledFreezeTopLayer {
                biomes: resolver.climates(),
                ice: resolver.default_state_of(Block::Ice.id()),
                snow: VoxelId::from(snow.default_state_id.number()),
                snow_layers_8: VoxelId::from(
                    set(snow, snow.default_state_id, "layers", "8")?.number(),
                ),
                snow_states: block_mask(resolver, &[Block::Snow])?,
                cannot_support_snow: resolver.tag_mask(
                    mcrs_minecraft_block_key::block_tag_keys::CANNOT_SUPPORT_SNOW_LAYER,
                )?,
                support_override_snow: resolver.tag_mask(
                    mcrs_minecraft_block_key::block_tag_keys::SUPPORT_OVERRIDE_SNOW_LAYER,
                )?,
                tables: resolver.tables.clone(),
            }))
        }
        Feature::Spring {
            state,
            requires_block_below,
            rock_count,
            hole_count,
            valid_blocks,
        } => Generator::Spring(CompiledSpring {
            state: missing(resolver.spring_state(state), state)?,
            requires_block_below: *requires_block_below,
            rock_count: rock_count.0,
            hole_count: hole_count.0,
            valid_blocks: resolver.mask(StateQuery::Blocks(valid_blocks))?,
        }),
        Feature::MonsterRoom => Generator::MonsterRoom(Box::new(CompiledMonsterRoom {
            cobblestone: resolver.default_state_of(Block::Cobblestone.id()),
            mossy_cobblestone: resolver.default_state_of(Block::MossyCobblestone.id()),
            spawner: resolver.default_state_of(Block::Spawner.id()),
            chest_facing: missing(
                horizontal_facings(resolver.blocks(), Block::Chest.id()),
                Block::Chest.as_static_str(),
            )?,
            chest_states: block_mask(resolver, &[Block::Chest])?,
            spawner_states: block_mask(resolver, &[Block::Spawner])?,
            cannot_replace: resolver
                .tag_mask(mcrs_minecraft_block_key::block_tag_keys::FEATURES_CANNOT_REPLACE)?,
        })),
        Feature::BonusChest => Generator::BonusChest(CompiledBonusChest {
            chest: resolver.default_state_of(Block::Chest.id()),
            torch: resolver.default_state_of(Block::Torch.id()),
        }),
        Feature::Lake {
            fluid,
            barrier,
            can_place_feature,
            can_replace_with_air_or_fluid,
            can_replace_with_barrier,
        } => Generator::Lake(Box::new(CompiledLake {
            fluid: compile_provider(fluid, resolver, world)?,
            barrier: compile_provider(barrier, resolver, world)?,
            can_place_feature: compile_predicate(can_place_feature, resolver)?,
            can_replace_with_air_or_fluid: compile_predicate(
                can_replace_with_air_or_fluid,
                resolver,
            )?,
            can_replace_with_barrier: compile_predicate(can_replace_with_barrier, resolver)?,
            ice: resolver.default_state_of(Block::Ice.id()),
            freezing_biomes: resolver.freezing_biomes(),
        })),
        Feature::Geode {
            blocks,
            layers,
            crack,
            use_potential_placements_chance,
            use_alternate_layer0_chance,
            placements_require_layer0_alternate,
            outer_wall_distance,
            distribution_points,
            point_offset,
            min_gen_offset,
            max_gen_offset,
            noise_multiplier,
            invalid_blocks_threshold,
        } => {
            let outer_wall_distance = outer_wall_distance
                .clone()
                .unwrap_or(IntProviderRef::uniform(4, 5));
            Generator::Geode(Box::new(CompiledGeode {
                filling: compile_provider(&blocks.filling_provider, resolver, world)?,
                inner_layer: compile_provider(&blocks.inner_layer_provider, resolver, world)?,
                alternate_inner_layer: compile_provider(
                    &blocks.alternate_inner_layer_provider,
                    resolver,
                    world,
                )?,
                middle_layer: compile_provider(&blocks.middle_layer_provider, resolver, world)?,
                outer_layer: compile_provider(&blocks.outer_layer_provider, resolver, world)?,
                inner_placements: blocks
                    .inner_placements
                    .0
                    .iter()
                    .map(|state| {
                        missing(GeodeCrystal::resolve(state, resolver), state_named(state))
                    })
                    .collect::<Compiled<_>>()?,
                cannot_replace: resolver.mask(StateQuery::Blocks(&blocks.cannot_replace))?,
                invalid_blocks: resolver.mask(StateQuery::Blocks(&blocks.invalid_blocks))?,
                cluster_growable: union_masks(&[&world.air_states, &world.water_source]),
                use_potential_placements_chance: use_potential_placements_chance.0,
                use_alternate_layer0_chance: use_alternate_layer0_chance.0,
                placements_require_layer0_alternate: *placements_require_layer0_alternate,
                outer_wall_distance_max: {
                    let (_, max) = outer_wall_distance.bounds();
                    max
                },
                outer_wall_distance,
                distribution_points: distribution_points
                    .clone()
                    .unwrap_or(IntProviderRef::uniform(3, 4)),
                point_offset: point_offset
                    .clone()
                    .unwrap_or(IntProviderRef::uniform(1, 2)),
                min_gen_offset: min_gen_offset.0,
                max_gen_offset: max_gen_offset.0,
                noise_multiplier: noise_multiplier.0,
                invalid_blocks_threshold: *invalid_blocks_threshold,
                filling_thickness: layers.filling.0,
                inner_layer_thickness: layers.inner_layer.0,
                middle_layer_thickness: layers.middle_layer.0,
                outer_layer_thickness: layers.outer_layer.0,
                base_crack_size: crack.base_crack_size.0,
                generate_crack_chance: crack.generate_crack_chance.0,
                crack_point_offset: crack.crack_point_offset.0,
                noise: Arc::new(mcrs_minecraft_noise::normal::create_parity(
                    -4,
                    &[1.0],
                    &mut LegacyRandom::new(resolver.world_seed as u64),
                )),
            }))
        }
        Feature::SpeleothemCluster {
            base_block,
            pointed_block,
            replaceable_blocks,
            floor_to_ceiling_search_range,
            height,
            radius,
            max_stalagmite_stalactite_height_diff,
            height_deviation,
            speleothem_block_layer_thickness,
            density,
            wetness,
            chance_of_speleothem_at_max_distance_from_center,
            max_distance_from_edge_affecting_chance_of_speleothem,
            max_distance_from_center_affecting_height_bias,
            placement_options,
        } => {
            let base_block_states = resolver.block_mask(&base_block.name)?;
            let replaceable = resolver.mask(StateQuery::Blocks(replaceable_blocks))?;
            Generator::SpeleothemCluster(Box::new(CompiledSpeleothemCluster {
                base_block: resolver.default_state_named(base_block)?,
                base_or_replaceable: union_masks(&[&base_block_states, &replaceable]),
                base_block_states,
                pointed: missing(
                    PointedStates::resolve(pointed_block, resolver),
                    state_named(pointed_block),
                )?,
                pointed_block_states: resolver.block_mask(&pointed_block.name)?,
                replaceable_blocks: replaceable,
                floor_to_ceiling_search_range: floor_to_ceiling_search_range.0,
                height: height.0.clone(),
                radius: radius.0.clone(),
                max_stalagmite_stalactite_height_diff: max_stalagmite_stalactite_height_diff.0,
                height_deviation: height_deviation.0,
                speleothem_block_layer_thickness: speleothem_block_layer_thickness.0.clone(),
                density: *density,
                wetness: *wetness,
                chance_of_speleothem_at_max_distance_from_center:
                    chance_of_speleothem_at_max_distance_from_center.0 as f32,
                max_distance_from_edge_affecting_chance_of_speleothem:
                    max_distance_from_edge_affecting_chance_of_speleothem.0,
                max_distance_from_center_affecting_height_bias:
                    max_distance_from_center_affecting_height_bias.0,
                base_stone_overworld: resolver
                    .tag_mask(mcrs_minecraft_block_key::block_tag_keys::BASE_STONE_OVERWORLD)?,
                placement_mode: placement_options.placement_mode,
                set_attached: placement_options.base_block_transformer
                    == SpeleothemBaseTransformer::SetAttached,
                allow_water_placement: placement_options.allow_water_placement,
            }))
        }
        Feature::LargeSpeleothem {
            base_block,
            replaceable_blocks,
            floor_to_ceiling_search_range,
            column_radius,
            height_scale,
            max_column_radius_to_cave_height_ratio,
            stalactite_bluntness,
            stalagmite_bluntness,
            wind_speed,
            min_radius_for_wind,
            min_bluntness_for_wind,
        } => {
            let replaceable = resolver.mask(StateQuery::Blocks(replaceable_blocks))?;
            let base = resolver.block_mask(&base_block.name)?;
            let (column_radius_min, column_radius_max) = column_radius.bounds();
            Generator::LargeSpeleothem(Box::new(CompiledLargeSpeleothem {
                base: resolver.default_state_named(base_block)?,
                column_edge: union_masks(&[&base, &replaceable, &world.lava_states]),
                floor_to_ceiling_search_range: floor_to_ceiling_search_range.0,
                column_radius_min,
                column_radius_max,
                height_scale: *height_scale,
                max_column_radius_to_cave_height_ratio: max_column_radius_to_cave_height_ratio.0
                    as f32,
                stalactite_bluntness: *stalactite_bluntness,
                stalagmite_bluntness: *stalagmite_bluntness,
                wind_speed: *wind_speed,
                min_radius_for_wind: min_radius_for_wind.0,
                min_bluntness_for_wind: min_bluntness_for_wind.0 as f32,
                base_stone_overworld: resolver
                    .tag_mask(mcrs_minecraft_block_key::block_tag_keys::BASE_STONE_OVERWORLD)?,
            }))
        }
        Feature::Crevasse {
            max_width,
            max_length,
            min_footprint,
            cursor_surface_search_range,
            column_surface_search_range,
            twistiness,
            tapering,
            turn_factor,
            carve_depth,
            fill_depth,
            surface_block,
            fill_block,
            carvable_blocks,
            acceptable_barrier,
        } => Generator::Crevasse(Box::new(CompiledCrevasse {
            max_width: max_width.0,
            max_length: max_length.0,
            min_footprint: usize::try_from(min_footprint.0).unwrap_or_default(),
            cursor_surface_search_range: cursor_surface_search_range.0,
            column_surface_search_range: column_surface_search_range.0,
            twistiness: twistiness.0 as f32,
            tapering: tapering.0 as f32,
            turn_factor: turn_factor.0 as f32,
            carve_depth: carve_depth.0.clone(),
            fill_depth: fill_depth.0.clone(),
            surface_block: compile_provider(surface_block, resolver, world)?,
            fill_block: compile_provider(fill_block, resolver, world)?,
            carvable_blocks: compile_predicate(carvable_blocks, resolver)?,
            acceptable_barrier: compile_predicate(acceptable_barrier, resolver)?,
        })),
        Feature::Bamboo { probability } => {
            let bamboo = resolver.block_of(Block::Bamboo.id())?;
            let stalk = |leaves: &str, stage: &str| -> Compiled<VoxelId> {
                let id = set(bamboo, bamboo.default_state_id, "age", "1")?;
                let id = set(bamboo, id, "leaves", leaves)?;
                let id = set(bamboo, id, "stage", stage)?;
                Ok(VoxelId::from(id.number()))
            };
            Generator::Bamboo(CompiledBamboo {
                probability: probability.0 as f32,
                supports_bamboo: resolver
                    .tag_mask(mcrs_minecraft_block_key::block_tag_keys::SUPPORTS_BAMBOO)?,
                beneath_podzol_replaceable: resolver.tag_mask(
                    mcrs_minecraft_block_key::block_tag_keys::BENEATH_BAMBOO_PODZOL_REPLACEABLE,
                )?,
                podzol: resolver.default_state_of(Block::Podzol.id()),
                trunk: stalk("none", "0")?,
                final_large: stalk("large", "1")?,
                top_large: stalk("large", "0")?,
                top_small: stalk("small", "0")?,
            })
        }
        Feature::ChorusPlant => {
            let plant = resolver.block_of(Block::ChorusPlant.id())?;
            let flower = resolver.block_of(Block::ChorusFlower.id())?;
            let mut plant_by_connections = [VoxelId(0); 64];
            for (bits, slot) in plant_by_connections.iter_mut().enumerate() {
                let faces = ["down", "up", "north", "east", "south", "west"];
                *slot = missing(with_bits(plant, &faces, bits), &plant.identifier)?;
            }
            Generator::ChorusPlant(Box::new(CompiledChorusPlant {
                supports: resolver
                    .tag_mask(mcrs_minecraft_block_key::block_tag_keys::SUPPORTS_CHORUS_PLANT)?,
                plant_or_flower: block_mask(resolver, &[Block::ChorusPlant, Block::ChorusFlower])?,
                plant_by_connections,
                flower_age5: VoxelId::from(
                    set(flower, flower.default_state_id, "age", "5")?.number(),
                ),
            }))
        }
        Feature::HugeFungus {
            valid_base_block,
            stem_state,
            hat_state,
            decor_state,
            replaceable_blocks,
            planted,
        } => {
            let weeping = resolver.block_of(Block::WeepingVines.id())?;
            Generator::HugeFungus(Box::new(CompiledHugeFungus {
                valid_base: resolver.block_mask(&valid_base_block.name)?,
                stem_state: resolver.resolve(stem_state)?,
                hat_block: resolver.block_mask(&hat_state.name)?,
                place_vines: resolver.block_named(hat_state.name.as_str())
                    == Some(Block::NetherWartBlock.id()),
                hat_state: resolver.resolve(hat_state)?,
                decor_state: resolver.resolve(decor_state)?,
                replaceable_blocks: compile_predicate(replaceable_blocks, resolver)?,
                planted: *planted,
                weeping_vines_plant: resolver.default_state_of(Block::WeepingVinesPlant.id()),
                weeping_vines_by_age: [
                    VoxelId::from(set(weeping, weeping.default_state_id, "age", "23")?.number()),
                    VoxelId::from(set(weeping, weeping.default_state_id, "age", "24")?.number()),
                    VoxelId::from(set(weeping, weeping.default_state_id, "age", "25")?.number()),
                ],
            }))
        }
        Feature::HugeBrownMushroom {
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
        }
        | Feature::HugeRedMushroom {
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
        } => Generator::HugeMushroom(Box::new(CompiledHugeMushroom {
            cap: if matches!(feature, Feature::HugeRedMushroom { .. }) {
                MushroomCap::Red
            } else {
                MushroomCap::Brown
            },
            cap_provider: compile_provider(cap_provider, resolver, world)?,
            stem_provider: compile_provider(stem_provider, resolver, world)?,
            foliage_radius: foliage_radius.0,
            can_place_on: compile_predicate(can_place_on, resolver)?,
            leaves: resolver.tag_mask(mcrs_minecraft_block_key::block_tag_keys::LEAVES)?,
            replaceable_by_mushrooms: resolver
                .tag_mask(mcrs_minecraft_block_key::block_tag_keys::REPLACEABLE_BY_MUSHROOMS)?,
            tables: resolver.tables.clone(),
        })),
        Feature::Iceberg { state } => Generator::Iceberg(CompiledIceberg {
            state: resolver.resolve(state)?,
            ice_mask: block_mask(resolver, &[Block::Ice])?,
            snow_block: resolver.default_state_of(Block::SnowBlock.id()),
            snow_block_mask: block_mask(resolver, &[Block::SnowBlock])?,
            snow_layer_mask: block_mask(resolver, &[Block::Snow])?,
            iceberg_mask: block_mask(
                resolver,
                &[Block::PackedIce, Block::SnowBlock, Block::BlueIce],
            )?,
        }),
        Feature::Spike {
            state,
            can_place_on,
            can_replace,
        } => Generator::Spike(CompiledSpike {
            state: resolver.resolve(state)?,
            can_place_on: compile_predicate(can_place_on, resolver)?,
            can_replace: compile_predicate(can_replace, resolver)?,
        }),
        Feature::EndPlatform => Generator::EndPlatform(CompiledEndPlatform {
            obsidian: resolver.default_state_of(Block::Obsidian.id()),
        }),
        Feature::VoidStartPlatform => Generator::VoidStartPlatform(CompiledVoidStartPlatform {
            stone: resolver.default_state_of(Block::Stone.id()),
            cobblestone: resolver.default_state_of(Block::Cobblestone.id()),
        }),
        Feature::EndPodium { active } => Generator::EndPodium(CompiledEndPodium {
            active: *active,
            bedrock: resolver.default_state_of(Block::Bedrock.id()),
            end_stone: resolver.default_state_of(Block::EndStone.id()),
            end_portal: resolver.default_state_of(Block::EndPortal.id()),
            wall_torch: missing(
                horizontal_facings(resolver.blocks(), Block::WallTorch.id()),
                Block::WallTorch.as_static_str(),
            )?,
        }),
        Feature::EndGateway { exit, exact } => Generator::EndGateway(CompiledEndGateway {
            exit: *exit,
            exact: *exact,
            gateway: resolver.default_state_of(Block::EndGateway.id()),
            bedrock: resolver.default_state_of(Block::Bedrock.id()),
        }),
        Feature::EndIsland => Generator::EndIsland(CompiledEndIsland {
            end_stone: resolver.default_state_of(Block::EndStone.id()),
        }),
        Feature::EndSpikes { spikes, .. } => {
            let bars = resolver.block_of(Block::IronBars.id())?;
            let mut iron_bars = [VoxelId(0); 16];
            for (bits, slot) in iron_bars.iter_mut().enumerate() {
                let sides = ["north", "south", "west", "east"];
                *slot = missing(with_bits(bars, &sides, bits), &bars.identifier)?;
            }
            Generator::EndSpikes(Box::new(CompiledEndSpikes {
                spikes: if spikes.is_empty() {
                    seed_spikes(resolver.world_seed)
                } else {
                    spikes.clone()
                },
                obsidian: resolver.default_state_of(Block::Obsidian.id()),
                bedrock: resolver.default_state_of(Block::Bedrock.id()),
                fire: resolver.default_state_of(Block::Fire.id()),
                iron_bars,
            }))
        }
        Feature::Speleothem {
            base_block,
            pointed_block,
            replaceable_blocks,
            chance_of_taller_generation,
            chance_of_directional_spread,
            chance_of_spread_radius2,
            chance_of_spread_radius3,
        } => {
            let base_block_states = resolver.block_mask(&base_block.name)?;
            let replaceable = resolver.mask(StateQuery::Blocks(replaceable_blocks))?;
            Generator::Speleothem(Box::new(CompiledSpeleothem {
                base_block: resolver.default_state_named(base_block)?,
                pointed: missing(
                    PointedStates::resolve(pointed_block, resolver),
                    state_named(pointed_block),
                )?,
                base_or_replaceable: union_masks(&[&base_block_states, &replaceable]),
                replaceable_blocks: replaceable,
                chance_of_taller_generation: chance_of_taller_generation.0 as f32,
                chance_of_directional_spread: chance_of_directional_spread.0 as f32,
                chance_of_spread_radius2: chance_of_spread_radius2.0 as f32,
                chance_of_spread_radius3: chance_of_spread_radius3.0 as f32,
            }))
        }
        Feature::CoralTree { feature } => Generator::CoralTree(Box::new(compile_nested(
            feature, trees, resolver, world, corpus,
        )?)),
        Feature::CoralClaw { feature } => Generator::CoralClaw(Box::new(compile_nested(
            feature, trees, resolver, world, corpus,
        )?)),
        Feature::SingleBlockPillar {
            block,
            can_replace,
            direction,
            chance_to_continue,
            cap_feature,
        } => Generator::SingleBlockPillar {
            config: Box::new(CompiledSingleBlockPillar {
                block: compile_provider(block, resolver, world)?,
                can_replace: can_replace
                    .as_ref()
                    .map_or(Ok(Predicate::True), |p| compile_predicate(p, resolver))?,
                direction: (*direction).into(),
                chance_to_continue: chance_to_continue.0 as f32,
            }),
            cap: cap_feature
                .as_ref()
                .map(|holder| compile_nested(holder, trees, resolver, world, corpus).map(Box::new))
                .transpose()?,
        },
        Feature::ProjectedRandomPatchySquare {
            block,
            project_through,
            size,
            max_projection_height,
        } => Generator::ProjectedPatchySquare(Box::new(CompiledProjectedPatchySquare {
            block: compile_provider(block, resolver, world)?,
            project_through: compile_predicate(project_through, resolver)?,
            size: size.0.clone(),
            max_projection_height: max_projection_height.0,
        })),
        Feature::SteppedColumnCluster {
            block,
            continue_through,
            can_replace,
            cannot_place_on,
            cluster_reach,
            column_count,
            column_reach,
            height,
        } => Generator::SteppedColumnCluster(Box::new(CompiledSteppedColumnCluster {
            block: compile_provider(block, resolver, world)?,
            continue_through: compile_predicate(continue_through, resolver)?,
            can_replace: compile_predicate(can_replace, resolver)?,
            cannot_place_on: resolver.mask(StateQuery::Blocks(cannot_place_on))?,
            cluster_reach: cluster_reach.clone(),
            column_count: column_count.clone(),
            column_reach: column_reach.clone(),
            height: height.clone(),
        })),
        Feature::SculkPatch {
            charge_count,
            amount_per_charge,
            spread_attempts,
            growth_rounds,
            spread_rounds,
        } => Generator::SculkPatch(Box::new(CompiledSculkPatch {
            charge_count: charge_count.0,
            amount_per_charge: amount_per_charge.0,
            spread_attempts: spread_attempts.0,
            growth_rounds: growth_rounds.0,
            spread_rounds: spread_rounds.0,
            vein: missing(
                multiface_states(resolver.blocks(), Block::SculkVein.as_static_str()),
                Block::SculkVein.as_static_str(),
            )?,
            sculk: resolver.default_state_of(Block::Sculk.id()),
            sculk_states: block_mask(resolver, &[Block::Sculk])?,
            blocks_vein: block_mask(
                resolver,
                &[Block::Sculk, Block::SculkCatalyst, Block::MovingPiston],
            )?,
            fire: resolver.tag_mask(mcrs_minecraft_block_key::block_tag_keys::FIRE)?,
            replaceable_world_gen: resolver
                .tag_mask(mcrs_minecraft_block_key::block_tag_keys::SCULK_REPLACEABLE_WORLD_GEN)?,
            substrate: resolver
                .tag_mask(mcrs_minecraft_block_key::block_tag_keys::SCULK_REPLACEABLE)?,
            growth_inhibitors: resolver
                .tag_mask(mcrs_minecraft_block_key::block_tag_keys::SCULK_GROWTH_INHIBITORS)?,
            sensor: resolver.waterlogged_pair(Block::SculkSensor, &[])?,
            shrieker: resolver.waterlogged_pair(Block::SculkShrieker, &[("can_summon", "true")])?,
        })),
        Feature::NoOp => Generator::NoOp,
        Feature::BetaPopulate => Generator::BetaPopulate(Box::new(BetaPopulate {
            ids: BetaOreBlockIds::resolve(resolver.blocks()),
            world_seed: resolver.world_seed,
        })),
        Feature::FillLayer { height, state } => Generator::FillLayer(CompiledFillLayer {
            height: height.0,
            state: resolver.resolve(state)?,
        }),
        Feature::ReplaceSingleBlock { targets } => {
            Generator::ReplaceSingleBlock(CompiledOre::replace_single_block(
                targets
                    .iter()
                    .map(|entry| {
                        Ok(OreReplacement {
                            target: compile_rule(&entry.target, resolver)?,
                            state: resolver.resolve(&entry.state)?,
                        })
                    })
                    .collect::<Compiled<_>>()?,
            ))
        }
        Feature::Fossil {
            fossil_structures,
            overlay_structures,
            fossil_processors,
            overlay_processors,
            max_empty_corners_allowed,
        } => {
            if fossil_structures.0.len() != overlay_structures.0.len() {
                return Err(FeatureCompileError::FossilListLengths);
            }
            let pairs = fossil_structures
                .0
                .iter()
                .zip(&overlay_structures.0)
                .map(|(fossil, overlay)| {
                    Ok((
                        freeze_feature_template(corpus, resolver, fossil)?,
                        freeze_feature_template(corpus, resolver, overlay)?,
                    ))
                })
                .collect::<Compiled<Vec<_>>>()?;
            let chain = |processors| {
                compile_chain(
                    feature_processors(corpus, Some(processors))?,
                    ChainKind::Feature,
                    resolver,
                    resolver.world_seed,
                )
            };
            Generator::Fossil(Box::new(CompiledFossil {
                pairs,
                fossil_chain: chain(fossil_processors)?,
                overlay_chain: chain(overlay_processors)?,
                max_empty_corners: max_empty_corners_allowed.0 as usize,
            }))
        }
        Feature::Template {
            templates,
            processors,
        } => {
            let entries = templates
                .iter()
                .map(|entry| {
                    let frozen = freeze_feature_template(corpus, resolver, &entry.data.id)?;
                    let rotations = entry
                        .data
                        .rotations
                        .as_ref()
                        .map_or_else(|| Rotation::ALL.to_vec(), |rotations| rotations.0.clone());
                    Ok((entry.weight.0, frozen, rotations))
                })
                .collect::<Compiled<Vec<_>>>()?;
            let chain = compile_chain(
                feature_processors(corpus, processors.as_ref())?,
                ChainKind::Feature,
                resolver,
                resolver.world_seed,
            )?;
            Generator::Template(Box::new(CompiledTemplateFeature { entries, chain }))
        }
    })
}

fn freeze_feature_template(
    corpus: &LoadedFeatures,
    resolver: &Resolver<'_>,
    id: &ResourceLocationBuf,
) -> Compiled<FrozenTemplate> {
    let template = corpus
        .templates
        .get(id)
        .ok_or_else(|| FeatureCompileError::UnknownTemplate(id.clone()))?;
    let (frozen, _) = template
        .freeze(id, &|state| resolve_palette_state(resolver.blocks(), state))
        .map_err(FeatureCompileError::Template)?;
    check_block_entity_ids(id, &frozen).map_err(FeatureCompileError::Template)?;
    Ok(frozen)
}

fn feature_processors<'a>(
    corpus: &'a LoadedFeatures,
    processors: Option<&'a Holder<ProcessorList>>,
) -> Compiled<&'a [StructureProcessor]> {
    Ok(match processors {
        Some(Holder::Reference(id)) => corpus
            .processor_lists
            .get(id)
            .map(processor_list)
            .ok_or_else(|| FeatureCompileError::UnknownProcessorList(id.clone()))?,
        Some(Holder::Inline(list)) => processor_list(list),
        None => &[],
    })
}

fn unsupported(what: &str) -> FeatureCompileError {
    FeatureCompileError::Unsupported(what.to_owned())
}

const DELTA_CANNOT_REPLACE: &[Block] = &[
    Block::Bedrock,
    Block::NetherBricks,
    Block::NetherBrickFence,
    Block::NetherBrickStairs,
    Block::NetherWart,
    Block::Chest,
    Block::Spawner,
];

fn compile_vegetation_patch(
    config: &mcrs_minecraft_worldgen_feature::proto::VegetationPatchConfig,
    water: PatchWater,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Generator> {
    let compiled = CompiledVegetationPatch {
        replaceable: resolver.mask(StateQuery::Blocks(&config.replaceable))?,
        ground_state: compile_provider(&config.ground_state, resolver, world)?,
        surface: config.surface,
        depth: config.depth.0.clone(),
        extra_bottom_block_chance: config.extra_bottom_block_chance.0 as f32,
        vertical_range: config.vertical_range.0,
        vegetation_chance: config.vegetation_chance.0 as f32,
        xz_radius: config.xz_radius.clone(),
        extra_edge_column_chance: config.extra_edge_column_chance.0 as f32,
        water,
        tables: resolver.tables.clone(),
    };
    Ok(Generator::VegetationPatch {
        config: Box::new(compiled),
        feature: Box::new(compile_nested(
            &config.vegetation_feature,
            trees,
            resolver,
            world,
            corpus,
        )?),
    })
}

pub(crate) fn compile_nested(
    holder: &Holder<PlacedFeature>,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Nested> {
    let placed = match holder {
        Holder::Inline(placed) => placed.as_ref(),
        Holder::Reference(id) => corpus
            .placed_features
            .get(id)
            .ok_or_else(|| FeatureCompileError::UnknownPlacedFeature(id.clone()))?,
    };
    compile_placed(placed, trees, resolver, world, corpus)
}

pub(crate) fn compile_placed(
    placed: &PlacedFeature,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Nested> {
    let feature = match &placed.feature {
        Holder::Inline(feature) => feature.as_ref(),
        Holder::Reference(id) => corpus
            .features
            .get(id)
            .ok_or_else(|| FeatureCompileError::UnknownFeature(id.clone()))?,
    };
    let placement = compile_placement(&placed.placement, resolver)?;
    unsupported_survive_state(&placement, trees, resolver)?;
    let generator = match compile_generator(feature, trees, resolver, world, corpus) {
        Ok(generator) => Some(generator),
        Err(error) if error.is_unsupported() => {
            tracing::warn!(%error, "a nested feature places nothing");
            None
        }
        Err(error) => return Err(error),
    };
    Ok(Nested {
        placement,
        generator,
    })
}

fn unsupported_survive_state(
    placement: &[Modifier],
    trees: &TreeTables,
    resolver: &Resolver<'_>,
) -> Compiled<()> {
    fn walk(predicate: &Predicate, trees: &TreeTables, resolver: &Resolver<'_>) -> Option<String> {
        match predicate {
            Predicate::WouldSurvive { state, .. } => resolver.without_survive_rule(trees, *state),
            Predicate::VolumeMatch { matches, .. } => walk(matches, trees, resolver),
            Predicate::Not(inner) => walk(inner, trees, resolver),
            Predicate::AnyOf(inner) | Predicate::AllOf(inner) => {
                inner.iter().find_map(|p| walk(p, trees, resolver))
            }
            _ => None,
        }
    }
    let unanswered = placement.iter().find_map(|modifier| match modifier {
        Modifier::BlockPredicateFilter { predicate } => walk(predicate, trees, resolver),
        _ => None,
    });
    match unanswered {
        Some(state) => Err(unsupported(&format!("would_survive {state}"))),
        None => Ok(()),
    }
}

fn compile_ore(
    targets: &[BlockReplacement],
    size: i32,
    discard_chance_on_air_exposure: f32,
    resolver: &Resolver<'_>,
) -> Compiled<CompiledOre> {
    let mut replacements = Vec::with_capacity(targets.len());
    for target in targets {
        let state = resolver.resolve(&target.state)?;
        replacements.push(OreReplacement {
            target: compile_rule(&target.target, resolver)?,
            state,
        });
    }
    Ok(CompiledOre {
        targets: replacements,
        size,
        discard_chance_on_air_exposure,
    })
}
