use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_registries::{Named, Ref};
use rustc_hash::FxHashMap as HashMap;
use std::sync::Arc;

use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::block_tag_keys;
use mcrs_minecraft_block_predicate::provider::{
    BlockStateProvider, DirectBlockStateProvider, TypedBlockStateProvider,
};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_noise::normal as normal_noise;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_feature::compile::{
    FeatureCompileError, StateQuery, compile_predicate,
};
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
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
use mcrs_minecraft_worldgen_tree_place::tree::CompiledTree;
use mcrs_minecraft_worldgen_tree_place::tree_tables::{LeafDistances, TreePalette, TreeTables};
use mcrs_minecraft_worldgen_tree_place::trunk::{TreeStates, Trunk};

use crate::resolver::{
    Resolver, empty_mask, missing, state_of, union_masks, voxel_state, with_property,
};

type Compiled<T> = Result<T, FeatureCompileError>;

pub(crate) fn build_tree_tables(resolver: &Resolver<'_>) -> Compiled<TreeTables> {
    let blocks = resolver.blocks();
    let air = block_mask(resolver, &[Block::Air])?;
    let logs = resolver.tag_mask(block_tag_keys::LOGS)?;
    let leaves = resolver.tag_mask(block_tag_keys::LEAVES)?;
    let replaceable_by_trees = resolver.tag_mask(block_tag_keys::REPLACEABLE_BY_TREES)?;

    let states = TreeStates {
        valid_tree_pos: union_masks(&[&air, &replaceable_by_trees]),
        logs: logs.clone(),
        air_or_leaves: union_masks(&[&air, &leaves]),
        persistent: persistent_mask(blocks),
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

fn persistent_mask(blocks: &BlockDefinitions) -> StateMask {
    let mut mask = empty_mask(blocks);
    for (state, value) in with_property(blocks, "persistent") {
        if *value == PropertyValue::Bool(true) {
            mask.insert(state.0 as usize);
        }
    }
    mask.into()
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
        .states()
    {
        let state = VoxelId(state as u16);
        table.insert(state, 0, [state; 7]);
    }
    Ok(table)
}

pub(crate) fn compile_tree(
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

#[cfg(test)]
mod tests {
    use mcrs_minecraft_registry_fixtures::biome_registry;
    use mcrs_minecraft_registry_fixtures::blocks;
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_worldgen_feature::proto::Feature;
    use mcrs_minecraft_worldgen_fixtures::registry;
    use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
    use std::collections::BTreeMap;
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
}
