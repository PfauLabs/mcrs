use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome::parameter_list::ParameterLists;
use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_registries::{IdSet, Registries, Tags};
use mcrs_minecraft_resource::{ResourceKey, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Namer;
use mcrs_minecraft_worldgen_feature::compile::FeatureSteps;
use mcrs_minecraft_worldgen_feature::proto::FeatureStepList;
use std::collections::BTreeMap;

const END_BIOMES: [ResourceKey<'static, mcrs_minecraft_worldgen_key::registry_keys::Biome>; 5] = [
    mcrs_minecraft_worldgen_key::biome_keys::THE_END,
    mcrs_minecraft_worldgen_key::biome_keys::END_HIGHLANDS,
    mcrs_minecraft_worldgen_key::biome_keys::END_MIDLANDS,
    mcrs_minecraft_worldgen_key::biome_keys::SMALL_END_ISLANDS,
    mcrs_minecraft_worldgen_key::biome_keys::END_BARRENS,
];

#[derive(Clone)]
pub struct FeatureTables {
    pub features: FeatureSteps,
    pub biome_order: Vec<ResourceLocationBuf>,
    pub climate: BTreeMap<ResourceLocationBuf, BiomeClimate>,
}

pub fn possible_biomes(
    source: &BiomeSource,
    registries: &Registries,
    lists: &ParameterLists,
) -> Option<Vec<ResourceLocationBuf>> {
    let named = |id: &mcrs_minecraft_resource_id::Id<
        mcrs_minecraft_worldgen_key::registry_keys::Biome,
    >| Namer::name(registries, *id).cloned();
    let listed: Vec<ResourceLocationBuf> = match source {
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Biomes(entries)) => entries
            .iter()
            .map(|entry| named(&entry.biome))
            .collect::<Option<_>>()?,
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(list)) => {
            preset_biomes(lists.get(list.index())?.preset.parameter_list())
        }
        BiomeSource::TheEnd => END_BIOMES
            .iter()
            .map(|biome| biome.location().to_buf())
            .collect(),
        BiomeSource::Fixed { biome } => vec![named(biome)?],
        BiomeSource::Beta { land_biomes, .. } => {
            land_biomes.iter().map(named).collect::<Option<_>>()?
        }
    };

    let mut seen = std::collections::HashSet::new();
    Some(
        listed
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect(),
    )
}

pub(crate) fn biome_set(registries: &Registries, names: &[ResourceLocationBuf]) -> FixedBitSet {
    let Some(biomes) = registries.registry::<BiomeFile>() else {
        return FixedBitSet::new();
    };
    let mut set = FixedBitSet::with_capacity(biomes.values().len());
    set.extend(
        names
            .iter()
            .filter_map(|name| Some(biomes.by_name(name)?.index())),
    );
    set
}

fn preset_biomes(
    list: &mcrs_minecraft_biome::climate::ParameterList<ResourceLocation<'static>>,
) -> Vec<ResourceLocationBuf> {
    list.values().map(|biome| biome.to_buf()).collect()
}

pub(crate) fn decoration_steps(
    steps: &[IdSet<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>],
    registries: &Registries,
    tags: &Tags<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>,
) -> Vec<FeatureStepList> {
    steps
        .iter()
        .map(|step| {
            step.ids(tags)
                .filter_map(|id| Some(Holder::Reference(Namer::name(registries, id)?.clone())))
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Buf;
    use mcrs_minecraft_fixtures::fixture;
    use mcrs_minecraft_worldgen_fixtures::dump_string;

    fn dumped_biomes() -> BTreeMap<String, Vec<String>> {
        let mut r = bytes::Bytes::from(fixture("feature_steps").dump(b"MCFSTEP0"));

        let mut sources = BTreeMap::new();
        for _ in 0..r.get_i32_le() {
            let id = dump_string(&mut r);
            let biomes: Vec<String> = (0..r.get_i32_le()).map(|_| dump_string(&mut r)).collect();
            let steps = r.get_i32_le();
            for _ in 0..steps {
                for _ in 0..r.get_i32_le() {
                    dump_string(&mut r);
                }
            }
            for _ in 0..biomes.len() as i32 * steps {
                let skip = r.get_i32_le() as usize;
                r.copy_to_bytes(skip);
            }
            sources.insert(id, biomes);
        }
        assert!(!r.has_remaining(), "trailing bytes in the dump");
        sources
    }

    fn order(source: &BiomeSource) -> Vec<String> {
        possible_biomes(
            source,
            mcrs_minecraft_registry_fixtures::test_registries(),
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_lists(),
        )
        .expect("the fixture registries name every biome of the source")
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect()
    }

    fn preset(name: &str) -> BiomeSource {
        BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(name),
        ))
    }

    #[test]
    fn every_source_answers_the_biomes_the_reference_does_in_its_order() {
        let dumped = dumped_biomes();
        assert_eq!(
            order(&preset("minecraft:overworld")),
            dumped["minecraft:overworld"]
        );
        assert_eq!(
            order(&preset("minecraft:nether")),
            dumped["minecraft:the_nether"]
        );
        assert_eq!(order(&BiomeSource::TheEnd), dumped["minecraft:the_end"]);
    }
}
