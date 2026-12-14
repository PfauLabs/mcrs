use mcrs_minecraft_block::definition::FluidState;
use mcrs_minecraft_block_predicate::state_properties::{StatePropertiesPredicate, ValueMatcher};
use mcrs_minecraft_registries::{Named, Ref};
use rustc_hash::FxHashMap as HashMap;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::block_schema::{PlacementCondition, PlacementRule};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::block_tag_keys;
use mcrs_minecraft_block_key::fluid_tag_keys;
use mcrs_minecraft_block_predicate::provider::{
    BlockStateProvider, DirectBlockStateProvider, TypedBlockStateProvider,
};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_noise::normal as normal_noise;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_voxel_shape::{FACE_MASK_FULL, VoxelShape};
use mcrs_minecraft_worldgen_feature::compile::{
    FeatureCompileError, StateQuery, compile_predicate,
};
use mcrs_minecraft_worldgen_feature::placer::{StateMask, WorldStates};
use mcrs_minecraft_worldgen_feature::tree::{
    RootPlacer as ProtoRootPlacer, TreeConfig, TreeDecorator as ProtoDecorator,
    TrunkPlacer as ProtoTrunk,
};
use mcrs_minecraft_worldgen_template_place::block_mask;
use mcrs_minecraft_worldgen_tree_place::decorator::CompiledTreeDecorator;
use mcrs_minecraft_worldgen_tree_place::foliage::Foliage;
use mcrs_minecraft_worldgen_tree_place::provider::{
    SharedNoise, StateProvider, int_property_table, rotation_table,
};
use mcrs_minecraft_worldgen_tree_place::root::{AboveRootPlacement, MangroveRoots};
use mcrs_minecraft_worldgen_tree_place::survive::{SurviveFamily, SurviveRule, family_of};
use mcrs_minecraft_worldgen_tree_place::tree::CompiledTree;
use mcrs_minecraft_worldgen_tree_place::tree_tables::{LeafDistances, TreePalette, TreeTables};
use mcrs_minecraft_worldgen_tree_place::trunk::{TreeStates, Trunk};
use mcrs_voxel::BlockStateId;

use crate::resolver::{
    FaceSupport, Resolver, empty_mask, face_support, missing, set, state_of, union_masks,
    voxel_state, with_property,
};

type Compiled<T> = Result<T, FeatureCompileError>;

pub fn build_tree_tables(resolver: &Resolver<'_>, world: &WorldStates) -> Compiled<TreeTables> {
    let blocks = resolver.blocks();
    let air = block_mask(resolver, &[Block::Air])?;
    let logs = resolver.tag_mask(block_tag_keys::LOGS)?;
    let leaves = resolver.tag_mask(block_tag_keys::LEAVES)?;
    let replaceable_by_trees = resolver.tag_mask(block_tag_keys::REPLACEABLE_BY_TREES)?;

    let states = TreeStates {
        valid_tree_pos: union_masks(&[&air, &replaceable_by_trees]),
        logs: logs.clone(),
        air_or_leaves: union_masks(&[&air, &leaves]),
        persistent: boolean_mask(blocks, "persistent", true),
        axis: property_table(blocks, "axis", ["x", "y", "z"]),
        waterlogged: property_table(blocks, "waterlogged", ["false", "true"]),
    };

    let vine_side = std::array::from_fn(|index| {
        state_of(
            blocks,
            Block::Vine.id(),
            &[(Direction::HORIZONTAL[index].name(), "true")],
        )
        .unwrap_or_default()
    });
    let state = |block: Block, properties: &[(&str, &str)]| {
        missing(
            state_of(blocks, block.id(), properties),
            block.as_static_str(),
        )
    };
    let palette = TreePalette {
        vines: block_mask(resolver, &[Block::Vine])?,
        shelf_mushrooms: block_mask(resolver, &[Block::ShelfMushroom])?,
        vine_side,
        bee_nest: state(Block::BeeNest, &[("facing", "south")])?,
        cocoa: aged_facings(blocks, Block::Cocoa.id()),
        shelf_mushroom: aged_facings(blocks, Block::ShelfMushroom.id()),
        pale_hanging_moss: [
            state(Block::PaleHangingMoss, &[("tip", "false")])?,
            state(Block::PaleHangingMoss, &[("tip", "true")])?,
        ],
        creaking_heart: state(Block::CreakingHeart, &[])?,
    };

    Ok(TreeTables {
        states,
        palette,
        leaf_distance: leaf_distances(blocks, resolver)?,
        survive: survive_rules(resolver, world)?,
    })
}

fn aged_facings<const AGES: usize>(
    blocks: &BlockDefinitions,
    block: Id<Block>,
) -> [[VoxelId; 4]; AGES] {
    std::array::from_fn(|age| {
        std::array::from_fn(|facing| {
            state_of(
                blocks,
                block,
                &[
                    ("age", &age.to_string()),
                    ("facing", Direction::HORIZONTAL[facing].name()),
                ],
            )
            .unwrap_or_default()
        })
    })
}

fn boolean_mask(blocks: &BlockDefinitions, property: &str, wanted: bool) -> StateMask {
    let mut mask = empty_mask(blocks);
    for (state, value) in with_property(blocks, property) {
        if *value == PropertyValue::Bool(wanted) {
            mask.insert(state.0 as usize);
        }
    }
    Arc::new(mask)
}

fn property_rows<'a, const N: usize>(
    blocks: &'a BlockDefinitions,
    property: &'a str,
    values: [&'a str; N],
) -> impl Iterator<Item = (VoxelId, &'a PropertyValue, [VoxelId; N])> + 'a {
    with_property(blocks, property).filter_map(move |(state, value)| {
        let id = voxel_state(blocks, state)?;
        let entry = blocks.owner(id)?;
        Some((
            state,
            value,
            values.map(|wanted| {
                entry
                    .with_text(id, property, wanted)
                    .map_or(state, |set| VoxelId::from(set.number()))
            }),
        ))
    })
}

fn property_table<const N: usize>(
    blocks: &BlockDefinitions,
    property: &str,
    values: [&str; N],
) -> HashMap<u16, [VoxelId; N]> {
    property_rows(blocks, property, values)
        .map(|(state, _, row)| (state.0, row))
        .collect()
}

fn leaf_distances(blocks: &BlockDefinitions, resolver: &Resolver<'_>) -> Compiled<LeafDistances> {
    let mut table = LeafDistances::default();
    let distances = ["1", "2", "3", "4", "5", "6", "7"];
    for (state, value, row) in property_rows(blocks, "distance", distances) {
        if let PropertyValue::Int(distance) = value {
            table.insert(state, *distance as u8, row);
        }
    }
    for state in resolver
        .tag_mask(block_tag_keys::PREVENTS_NEARBY_LEAF_DECAY)?
        .ones()
    {
        let state = VoxelId(state as u16);
        table.insert(state, 0, [state; 7]);
    }
    Ok(table)
}

pub(crate) fn survive_rules(
    resolver: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<HashMap<Id<Block>, SurviveRule>> {
    let blocks = resolver.blocks();
    let mut rules = HashMap::default();
    let faces = face_support(blocks);
    let not_air = {
        let mut mask = empty_mask(blocks);
        mask.insert_range(..blocks.state_count());
        mask.difference_with(&world.air_states);
        mask
    };
    for entry in blocks.blocks() {
        let Some(block) = blocks.block_index(entry.default_state_id) else {
            continue;
        };
        if family_of(entry.identifier.as_str()).is_none()
            && let Some(conditions) = short_form(blocks, entry.default_state_id)
        {
            let rule =
                placement_rule(resolver, conditions).map_err(|e| e.within(&entry.identifier))?;
            rules.insert(block, rule);
            continue;
        }
        let Some(family) = family_of(entry.identifier.as_str()) else {
            continue;
        };
        let rule = match rule_of(resolver, world, entry, family, &faces, &not_air) {
            Ok(rule) => rule,
            Err(error) if error.is_unsupported() => {
                tracing::warn!(block = entry.identifier.as_str(), %error, "no canSurvive rule");
                continue;
            }
            Err(error) => return Err(error.within(&entry.identifier)),
        };
        rules.insert(block, rule);
    }
    Ok(rules)
}

pub(crate) fn short_form(
    blocks: &BlockDefinitions,
    state: BlockStateId,
) -> Option<&[PlacementCondition]> {
    match &blocks.placement_filter(state)?.rule {
        PlacementRule::Conditions(conditions) => Some(conditions),
        PlacementRule::Predicate(_) => None,
    }
}

fn placement_rule(
    resolver: &Resolver<'_>,
    conditions: &[PlacementCondition],
) -> Compiled<SurviveRule> {
    let unsupported = |what: &str| {
        FeatureCompileError::Unsupported(format!("minecraft:placement_filter: {what}"))
    };
    let [condition] = conditions else {
        return Err(unsupported("exactly one condition is read"));
    };
    let offset_y = match condition.allowed_faces.as_slice() {
        [Direction::Up] => -1,
        [Direction::Down] => 1,
        _ => return Err(unsupported("allowed_faces must be [\"up\"] or [\"down\"]")),
    };
    let mut supports = empty_mask(resolver.blocks());
    for entry in &condition.block_filter {
        let query = if entry.tag {
            StateQuery::BlockTag(&entry.id)
        } else {
            StateQuery::Block(&entry.id)
        };
        supports.union_with(resolver.mask(query)?.as_ref());
    }
    Ok(SurviveRule::SupportedBy { offset_y, supports })
}

fn rule_of(
    resolver: &Resolver<'_>,
    world: &WorldStates,
    entry: &BlockEntry,
    family: SurviveFamily,
    faces: &FaceSupport,
    not_air: &FixedBitSet,
) -> Compiled<SurviveRule> {
    let tag = |key| resolver.tag_mask(key).map(|mask| mask.as_ref().clone());
    let below = |supports: FixedBitSet| SurviveRule::SupportedBy {
        offset_y: -1,
        supports,
    };
    Ok(match family {
        SurviveFamily::Mushroom => {
            let mut supports = tag(block_tag_keys::OVERRIDES_MUSHROOM_LIGHT_REQUIREMENT)?;
            supports.union_with(&faces.center_up);
            below(supports)
        }
        SurviveFamily::SnowLayer => {
            let snow = resolver.block_of(Block::Snow.id())?;
            let mut supports = faces.sturdy_up.clone();
            supports.union_with(&tag(block_tag_keys::SUPPORT_OVERRIDE_SNOW_LAYER)?);
            supports.insert(usize::from(
                set(snow, snow.default_state_id, "layers", "8")?.number(),
            ));
            supports.difference_with(&tag(block_tag_keys::CANNOT_SUPPORT_SNOW_LAYER)?);
            below(supports)
        }
        SurviveFamily::OnFacingFace => on_facing_face(resolver.blocks(), entry)?,
        SurviveFamily::OnAnythingBelow => below(not_air.clone()),
        SurviveFamily::OnSturdyFaceBelow => below(faces.sturdy_up.clone()),
        SurviveFamily::SeaPickle => below(faces.any_up.clone()),
        SurviveFamily::Seagrass => {
            let mut supports = faces.sturdy_up.clone();
            supports.difference_with(&tag(block_tag_keys::CANNOT_SUPPORT_SEAGRASS)?);
            below(supports)
        }
        SurviveFamily::TallSeagrass => {
            let mut supports = faces.sturdy_up.clone();
            supports.difference_with(&tag(block_tag_keys::CANNOT_SUPPORT_SEAGRASS)?);
            let full = fluid_state_is(FluidState::LEVEL, &FluidState::FULL.to_string());
            let mut not_full_water = not_air.clone();
            not_full_water.union_with(&world.air_states);
            let full_water = resolver.fluid_tag_mask(fluid_tag_keys::WATER, &full)?;
            not_full_water.difference_with(&full_water);
            SurviveRule::SupportedByUnless {
                offset_y: -1,
                supports,
                blocked: not_full_water,
            }
        }
        SurviveFamily::SmallDripleaf => SurviveRule::SmallDripleaf {
            supports: tag(block_tag_keys::SUPPORTS_SMALL_DRIPLEAF)?,
            wet_supports: tag(block_tag_keys::SUPPORTS_VEGETATION)?,
            water: world.water_source.as_ref().clone(),
        },
        SurviveFamily::SporeBlossom => {
            let mut supports = faces.center_down.clone();
            supports.difference_with(&tag(block_tag_keys::UNSTABLE_BOTTOM_CENTER)?);
            SurviveRule::SupportedByUnless {
                offset_y: 1,
                supports,
                blocked: world.water_fluid.as_ref().clone(),
            }
        }
        SurviveFamily::LilyPad => {
            let mut supports = tag(block_tag_keys::SUPPORTS_LILY_PAD)?;
            let sources = fluid_state_is(FluidState::SOURCE, "true");
            let fluids = resolver.fluid_tag_mask(fluid_tag_keys::SUPPORTS_LILY_PAD, &sources)?;
            supports.union_with(&fluids);
            SurviveRule::SupportedByUnless {
                offset_y: -1,
                supports,
                blocked: world.any_fluid.as_ref().clone(),
            }
        }
        SurviveFamily::SugarCane => SurviveRule::SugarCane {
            sugar_cane: block_mask(resolver, &[Block::SugarCane])?.as_ref().clone(),
            supports: tag(block_tag_keys::SUPPORTS_SUGAR_CANE)?,
            adjacent: {
                let mut adjacent = tag(block_tag_keys::SUPPORTS_SUGAR_CANE_ADJACENTLY)?;
                let fluids = resolver.fluid_tag_mask(
                    fluid_tag_keys::SUPPORTS_SUGAR_CANE_ADJACENTLY,
                    &StatePropertiesPredicate::ANY,
                )?;
                adjacent.union_with(&fluids);
                adjacent
            },
        },
        SurviveFamily::Cactus => {
            let mut blocked = world.sturdy_up.as_ref().clone();
            blocked.union_with(&world.lava_fluid);
            let mut supports = tag(block_tag_keys::SUPPORTS_CACTUS)?;
            let cactus = block_mask(resolver, &[Block::Cactus])?;
            supports.union_with(&cactus);
            SurviveRule::Cactus {
                supports,
                blocked,
                liquid: {
                    let mut liquid = world.water_fluid.as_ref().clone();
                    liquid.union_with(&world.lava_fluid);
                    liquid
                },
            }
        }
    })
}

fn on_facing_face(blocks: &BlockDefinitions, entry: &BlockEntry) -> Compiled<SurviveRule> {
    let facing = (0..entry.state_count)
        .filter_map(|offset| entry.state_at(offset))
        .map(|state| {
            match entry.value_of(state, "facing") {
                Some(PropertyValue::Str(name)) => Direction::ALL
                    .into_iter()
                    .find(|direction| direction.name() == name.as_ref()),
                _ => None,
            }
            .ok_or_else(|| {
                FeatureCompileError::Unsupported(format!(
                    "{}: a state without a facing",
                    entry.identifier
                ))
            })
        })
        .collect::<Compiled<Vec<_>>>()?;
    let mut sturdy: [FixedBitSet; 6] = std::array::from_fn(|_| empty_mask(blocks));
    let mut answers: HashMap<u32, [bool; 6]> = HashMap::default();
    for state in blocks.states() {
        let shape = blocks.state(state).collision_shape;
        let answer = *answers.entry(shape.0).or_insert_with(|| {
            let voxels = VoxelShape::from_boxes(blocks.shape(shape));
            Direction::ALL.map(|direction| *voxels.face_mask(direction) == FACE_MASK_FULL)
        });
        for direction in Direction::ALL {
            if answer.get(direction as usize).copied().unwrap_or(false)
                && let Some(mask) = sturdy.get_mut(direction as usize)
            {
                mask.insert(state.index());
            }
        }
    }
    Ok(SurviveRule::OnFacingFace {
        base: entry.base_state_id.number(),
        facing,
        sturdy,
    })
}

pub fn compile_tree(
    config: &TreeConfig,
    tables: &Arc<TreeTables>,
    r: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<CompiledTree> {
    let decorators = config
        .decorators
        .iter()
        .map(|decorator| compile_decorator(decorator, r, world))
        .collect::<Compiled<Vec<_>>>()?;
    Ok(CompiledTree {
        trunk_provider: compile_provider(&config.trunk_provider, r, world)?,
        foliage_provider: compile_provider(&config.foliage_provider, r, world)?,
        below_trunk_provider: compile_provider(&config.below_trunk_provider, r, world)?,
        trunk: compile_trunk(&config.trunk_placer, r)?,
        foliage: Foliage(config.foliage_placer.clone()),
        roots: config
            .root_placer
            .as_ref()
            .map(|placer| compile_root_placer(placer, r, world))
            .transpose()?,
        minimum_size: config.minimum_size.clone(),
        decorators,
        ignore_vines: config.ignore_vines,
        tables: tables.clone(),
    })
}

pub(super) fn compile_provider(
    provider: &BlockStateProvider<Named>,
    r: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<StateProvider> {
    let direct: &DirectBlockStateProvider<Named> = match provider {
        Ref::Id(key) => r.block_state_provider(key.location())?,
        Ref::Inline(direct) => direct,
    };
    let typed: &TypedBlockStateProvider<Named> = match direct {
        DirectBlockStateProvider::State(state) => {
            return Ok(StateProvider::Simple(r.resolve(state)?));
        }
        DirectBlockStateProvider::Typed(typed) => typed,
    };
    compile_typed_provider(typed, r, world)
}

fn compile_typed_provider(
    typed: &TypedBlockStateProvider<Named>,
    r: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<StateProvider> {
    Ok(match typed {
        TypedBlockStateProvider::Simple { state } => StateProvider::Simple(r.resolve(state)?),
        TypedBlockStateProvider::Weighted { entries } => StateProvider::Weighted(
            entries
                .0
                .iter()
                .map(|entry| Ok((r.resolve(&entry.data)?, entry.weight.0)))
                .collect::<Compiled<Vec<_>>>()?,
        ),
        TypedBlockStateProvider::RuleBased { fallback, rules } => StateProvider::RuleBased {
            fallback: fallback
                .as_ref()
                .map(|provider| compile_provider(provider, r, world).map(Box::new))
                .transpose()?,
            rules: rules
                .iter()
                .map(|rule| {
                    Ok((
                        compile_predicate(&rule.if_true, r)?,
                        compile_provider(&rule.then, r, world)?,
                    ))
                })
                .collect::<Compiled<Vec<_>>>()?,
        },
        TypedBlockStateProvider::RandomizedInt {
            source,
            property,
            values,
        } => StateProvider::RandomizedInt {
            source: Box::new(compile_provider(source, r, world)?),
            property: Arc::new(int_property_table(&world.layouts, property)),
            values: values.clone(),
        },
        TypedBlockStateProvider::Rotated { state, direction } => StateProvider::Rotated {
            source: Box::new(compile_provider(state, r, world)?),
            direction: *direction,
            rotations: Arc::new(rotation_table(&world.layouts)),
        },
        TypedBlockStateProvider::RandomBlock { blocks } => {
            let defaults = r
                .block_set_defaults(blocks)
                .ok_or_else(|| FeatureCompileError::UnknownBlockSet(format!("{blocks:?}")))?;
            StateProvider::RandomBlock(defaults)
        }
        TypedBlockStateProvider::CopyProperties { source } => {
            StateProvider::CopyProperties(Box::new(compile_provider(source, r, world)?))
        }
        TypedBlockStateProvider::Noise {
            seed,
            noise,
            scale,
            states,
        } => StateProvider::Noise {
            noise: sampler(*seed, noise),
            scale: scale.0,
            states: block_states_of(&states.0, r)?,
        },
        TypedBlockStateProvider::NoiseThreshold {
            seed,
            noise,
            scale,
            threshold,
            high_chance,
            default_state,
            low_states,
            high_states,
        } => StateProvider::NoiseThreshold {
            noise: sampler(*seed, noise),
            scale: scale.0,
            threshold: threshold.0 as f32,
            high_chance: high_chance.0 as f32,
            default_state: r.resolve(default_state)?,
            low_states: block_states_of(&low_states.0, r)?,
            high_states: block_states_of(&high_states.0, r)?,
        },
        TypedBlockStateProvider::DualNoise {
            variety,
            slow_noise,
            slow_scale,
            seed,
            noise,
            scale,
            states,
        } => StateProvider::DualNoise {
            slow_noise: sampler(*seed, slow_noise),
            slow_scale: slow_scale.0,
            variety_min: variety.min_inclusive(),
            variety_max: variety.max_inclusive(),
            noise: sampler(*seed, noise),
            scale: scale.0,
            states: block_states_of(&states.0, r)?,
        },
    })
}

fn compile_root_placer(
    placer: &ProtoRootPlacer,
    r: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<MangroveRoots> {
    let ProtoRootPlacer::Mangrove {
        trunk_offset_y,
        root_provider,
        above_root_placement,
        mangrove_root_placement,
    } = placer;
    Ok(MangroveRoots {
        trunk_offset_y: trunk_offset_y.clone(),
        root_provider: compile_provider(root_provider, r, world)?,
        above_root_placement: above_root_placement
            .as_ref()
            .map(|above| {
                Ok(AboveRootPlacement {
                    provider: compile_provider(&above.above_root_provider, r, world)?,
                    chance: above.above_root_placement_chance.0 as f32,
                })
            })
            .transpose()?,
        can_grow_through: r.mask(StateQuery::Blocks(
            &mangrove_root_placement.can_grow_through,
        ))?,
        muddy_roots_in: r.mask(StateQuery::Blocks(&mangrove_root_placement.muddy_roots_in))?,
        muddy_roots_provider: compile_provider(
            &mangrove_root_placement.muddy_roots_provider,
            r,
            world,
        )?,
        max_root_width: mangrove_root_placement.max_root_width.0,
        max_root_length: mangrove_root_placement.max_root_length.0,
        random_skew_chance: mangrove_root_placement.random_skew_chance.0 as f32,
    })
}

fn block_states_of(
    states: &[mcrs_minecraft_block_predicate::block_state::BlockState],
    r: &Resolver<'_>,
) -> Compiled<Vec<VoxelId>> {
    states.iter().map(|state| r.resolve(state)).collect()
}

fn sampler(seed: i64, noise: &mcrs_minecraft_noise::proto::NoiseParam) -> SharedNoise {
    let mut random = LegacyRandom::new(seed as u64);
    Arc::new(normal_noise::create(noise, &mut random))
}

fn compile_trunk(trunk: &ProtoTrunk, r: &Resolver<'_>) -> Compiled<Trunk> {
    let grow_through = match trunk {
        ProtoTrunk::UpwardsBranching {
            can_grow_through, ..
        } => Some(r.mask(StateQuery::Blocks(can_grow_through))?),
        _ => None,
    };
    Ok(Trunk {
        placer: trunk.clone(),
        grow_through,
    })
}

pub(super) fn compile_decorator(
    decorator: &ProtoDecorator,
    r: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<CompiledTreeDecorator> {
    Ok(CompiledTreeDecorator(decorator.map_provider(
        |provider| compile_provider(provider, r, world),
    )?))
}

fn fluid_state_is(property: &str, value: &str) -> StatePropertiesPredicate {
    StatePropertiesPredicate(vec![(
        property.to_owned(),
        ValueMatcher::Exact(value.to_owned()),
    )])
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_registry_fixtures::biome_registry;
    use mcrs_minecraft_registry_fixtures::blocks;
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_worldgen_feature::proto::Feature;
    use mcrs_minecraft_worldgen_fixtures::registry;
    use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::block_state_of;
    use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
    use std::collections::{BTreeMap, BTreeSet};
    #[test]
    fn a_survival_rule_reads_the_water_condition_its_block_names() {
        use mcrs_minecraft_block_key::block_keys::Block;
        use mcrs_voxel::BlockPos;

        let registries = biome_registry(&["minecraft:plains"]).unwrap();
        let providers = std::collections::BTreeMap::new();
        let resolver = crate::resolver::Resolver::new(&blocks().0, &registries, 0, &[], &providers)
            .expect("the corpus resolves");
        let resolver = &resolver;
        let rules = crate::trees::survive_rules(
            resolver,
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
        )
        .expect("the survival rules compile");
        let water = |level: &str| {
            resolver
                .resolve(&block_state_of("water", &[("level", level)]))
                .expect("a corpus block state")
        };
        let air = resolver
            .resolve(&block_state_of("air", &[]))
            .expect("a corpus block state");
        let stone = resolver
            .resolve(&block_state_of("stone", &[]))
            .expect("a corpus block state");
        let dirt = resolver
            .resolve(&block_state_of("dirt", &[]))
            .expect("a corpus block state");
        let sand = resolver
            .resolve(&block_state_of("sand", &[]))
            .expect("a corpus block state");
        for (block, below, at, above, survives) in [
            (Block::LilyPad, water("0"), air, air, true),
            (Block::LilyPad, water("1"), air, air, false),
            (Block::SporeBlossom, air, air, stone, true),
            (Block::SporeBlossom, air, water("1"), stone, false),
            (Block::SmallDripleaf, dirt, water("0"), air, true),
            (Block::SmallDripleaf, dirt, water("1"), air, false),
            (Block::TallSeagrass, sand, water("8"), water("0"), true),
            (Block::TallSeagrass, sand, water("5"), water("0"), false),
        ] {
            let rule = rules
                .get(&block.id())
                .expect("the block has a survival rule");
            let origin = BlockPos::new(0, 64, 0);
            let survived = rule.test(air, origin, |pos| match pos.y - origin.y {
                -1 if pos.x == 0 && pos.z == 0 => below,
                0 if pos.x == 0 && pos.z == 0 => at,
                1 if pos.x == 0 && pos.z == 0 => above,
                _ => air,
            });
            assert_eq!(
                survived, survives,
                "{block:?} over {below:?} in {at:?} under {above:?}"
            );
        }
    }

    fn id(name: &str) -> ResourceLocationBuf {
        ResourceLocationBuf::read(name).unwrap()
    }

    #[test]
    fn the_noise_state_providers_resolve_to_a_sampler() {
        use mcrs_minecraft_block_predicate::provider::{
            DirectBlockStateProvider, TypedBlockStateProvider,
        };
        use mcrs_minecraft_registries::Ref;
        use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;

        let features: BTreeMap<ResourceLocationBuf, Feature> = registry("feature");
        let resolve = |name: &str| {
            let Some(Feature::SimpleBlock { to_place, .. }) = features.get(&id(name)) else {
                panic!("{name} is a simple_block");
            };
            to_place.clone()
        };
        for (name, matches) in [
            ("minecraft:flower_flower_forest", 0),
            ("minecraft:flower_plain", 1),
            ("minecraft:flower_meadow", 2),
        ] {
            let proto = resolve(name);
            let Ref::Id(provider) = &proto else {
                panic!("{name} carries {proto:?}");
            };
            let shape = match corpus_features()
                .block_state_providers
                .get(provider.location())
            {
                Some(DirectBlockStateProvider::Typed(TypedBlockStateProvider::Noise {
                    ..
                })) => 0,
                Some(DirectBlockStateProvider::Typed(
                    TypedBlockStateProvider::NoiseThreshold { .. },
                )) => 1,
                Some(DirectBlockStateProvider::Typed(TypedBlockStateProvider::DualNoise {
                    ..
                })) => 2,
                other => panic!("{name} names {}, which is {other:?}", provider.location()),
            };
            assert_eq!(shape, matches, "{name}");

            let registries = biome_registry(&["minecraft:badlands"]).unwrap();
            let compiled = crate::trees::compile_provider(
                &proto,
                &crate::resolver::Resolver::new(
                    &blocks().0,
                    &registries,
                    0,
                    &[],
                    &corpus_features().block_state_providers,
                )
                .expect("the corpus resolves"),
                mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
            )
            .unwrap_or_else(|error| panic!("{name}'s provider does not resolve: {error}"));
            assert!(
                matches!(
                    compiled,
                    StateProvider::Noise { .. }
                        | StateProvider::NoiseThreshold { .. }
                        | StateProvider::DualNoise { .. }
                ),
                "{name} compiled to {compiled:?}"
            );
        }
    }

    fn nested_simple_blocks(value: &serde_json::Value) -> Vec<&serde_json::Value> {
        let mut out = Vec::new();
        match value {
            serde_json::Value::Object(map) => {
                if map.get("type").and_then(|kind| kind.as_str()) == Some("minecraft:simple_block")
                {
                    out.push(value);
                }
                out.extend(map.values().flat_map(nested_simple_blocks));
            }
            serde_json::Value::Array(items) => {
                out.extend(items.iter().flat_map(nested_simple_blocks));
            }
            _ => {}
        }
        out
    }

    fn simple_block_states(to_place: &serde_json::Value, out: &mut BTreeSet<String>) {
        match to_place {
            serde_json::Value::String(name) => {
                if blocks().0.block(name).is_some() {
                    out.insert(name.clone());
                } else if let Ok(provider) = ResourceLocationBuf::read(name)
                    && let Some(provider) =
                        registry::<serde_json::Value>("block_state_provider").get(&provider)
                {
                    simple_block_states(provider, out);
                }
            }
            serde_json::Value::Object(map) => match map.get("Name").or_else(|| map.get("id")) {
                Some(serde_json::Value::String(name)) => {
                    out.insert(name.clone());
                }
                _ => {
                    for value in map.values() {
                        simple_block_states(value, out);
                    }
                }
            },
            serde_json::Value::Array(items) => {
                for item in items {
                    simple_block_states(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn every_simple_block_state_is_decided() {
        use mcrs_minecraft_worldgen_tree_place::survive::family_of;

        let mut by_default = BTreeSet::new();
        for (_, value) in registry::<serde_json::Value>("feature") {
            let mut states = BTreeSet::new();
            for simple_block in nested_simple_blocks(&value) {
                simple_block_states(&simple_block["to_place"], &mut states);
            }
            for state in states {
                let entry = blocks().0.block(&state);
                let by_definition = entry.is_some_and(|block| {
                    crate::trees::short_form(&blocks().0, block.default_state_id).is_some()
                });
                let every_state = entry.is_some_and(|block| {
                    (0..block.state_count)
                        .filter_map(|offset| block.state_at(offset))
                        .all(|id| crate::trees::short_form(&blocks().0, id).is_some())
                });
                match (by_definition, family_of(&state)) {
                    (true, Some(_)) if every_state => panic!("{state} is decided twice"),
                    (false, None) => {
                        by_default.insert(state);
                    }
                    _ => {}
                }
            }
        }
        let overrides_nothing = [
            "minecraft:basalt",
            "minecraft:brain_coral_block",
            "minecraft:bubble_coral_block",
            "minecraft:fire_coral_block",
            "minecraft:horn_coral_block",
            "minecraft:melon",
            "minecraft:potent_sulfur",
            "minecraft:pumpkin",
            "minecraft:sculk_catalyst",
            "minecraft:sculk_shrieker",
            "minecraft:tube_coral_block",
            "minecraft:tuff",
        ];
        assert_eq!(
            by_default,
            overrides_nothing.map(str::to_owned).into(),
            "a block outside every family survives anywhere, which only the blocks that override nothing do"
        );
    }
}
