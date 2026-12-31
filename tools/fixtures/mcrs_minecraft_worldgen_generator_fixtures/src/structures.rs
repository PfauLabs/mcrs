use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_fixtures::registry;

use std::collections::{BTreeMap, BTreeSet};

use std::path::Path;
use std::sync::{Arc, LazyLock};

use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{DEFAULT_INFLATE_LIMIT, from_gzip};

use mcrs_minecraft_worldgen_feature::pool::TemplatePool;

use mcrs_minecraft_worldgen_feature::template::{PaletteState, Template};

use mcrs_minecraft_worldgen_fixtures::{vanilla_file, vanilla_files};

use mcrs_minecraft_entity::spawn_condition::SpawnSelector;

use mcrs_minecraft_worldgen_structure::{Structure, StructureSet};

use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;

use mcrs_minecraft_worldgen_generator::structures::{StructureInputs, Templates, VariantInputs};

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::test_registries;

use mcrs_minecraft_worldgen_structure::frozen::FrozenStructures;

fn read_template(bytes: &[u8]) -> Result<Template, mcrs_minecraft_nbt_serde::Error> {
    from_gzip(bytes, DEFAULT_INFLATE_LIMIT, &mut Budget::unlimited())
}

pub(crate) fn template_file(id: &ResourceLocationBuf) -> Option<Template> {
    let bytes = mcrs_minecraft_worldgen_fixtures::template(id)?;
    Some(read_template(&bytes).unwrap_or_else(|e| panic!("{id}: {e}")))
}

pub fn template_files(names: &BTreeSet<ResourceLocationBuf>) -> Templates {
    names
        .iter()
        .filter_map(|id| Some((id.clone(), template_file(id)?)))
        .collect()
}

pub struct Corpus {
    pub sets: BTreeMap<ResourceLocationBuf, StructureSet>,
    pub structures: BTreeMap<ResourceLocationBuf, Structure>,
    pub pools: BTreeMap<ResourceLocationBuf, TemplatePool>,
}

pub fn corpus_registries() -> Corpus {
    Corpus {
        sets: registry("structure_set"),
        structures: registry("structure"),
        pools: registry("template_pool"),
    }
}

fn variant_selectors(
    registry: &str,
) -> BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<mcrs_minecraft_registries::Named>>> {
    #[derive(serde::Deserialize)]
    struct Variant {
        #[serde(default)]
        spawn_conditions: Vec<SpawnSelector<mcrs_minecraft_registries::Named>>,
    }
    vanilla_files(registry, ".json")
        .into_iter()
        .map(|path| {
            let variant: Variant = serde_json::from_slice(&vanilla_file(&path))
                .unwrap_or_else(|e| panic!("{path}: {e}"));
            let name = Path::new(&path)
                .file_stem()
                .expect("a file")
                .to_string_lossy();
            (
                ResourceLocationBuf::minecraft(&name).unwrap(),
                variant.spawn_conditions,
            )
        })
        .collect()
}

pub(crate) fn variant_inputs() -> VariantInputs<'static> {
    static CATS: LazyLock<
        BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<mcrs_minecraft_registries::Named>>>,
    > = LazyLock::new(|| variant_selectors("cat_variant"));
    static CAT_SOUNDS: LazyLock<Vec<ResourceLocationBuf>> =
        LazyLock::new(|| variant_selectors("cat_sound_variant").into_keys().collect());
    static CHICKENS: LazyLock<
        BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<mcrs_minecraft_registries::Named>>>,
    > = LazyLock::new(|| variant_selectors("chicken_variant"));
    static CHICKEN_SOUNDS: LazyLock<Vec<ResourceLocationBuf>> = LazyLock::new(|| {
        variant_selectors("chicken_sound_variant")
            .into_keys()
            .collect()
    });
    static ZOMBIE_NAUTILUSES: LazyLock<
        BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<mcrs_minecraft_registries::Named>>>,
    > = LazyLock::new(|| variant_selectors("zombie_nautilus_variant"));
    VariantInputs {
        cats: Some(&CATS),
        cat_sounds: &CAT_SOUNDS,
        chickens: Some(&CHICKENS),
        chicken_sounds: &CHICKEN_SOUNDS,
        zombie_nautiluses: Some(&ZOMBIE_NAUTILUSES),
    }
}

pub fn frozen_shared() -> &'static Arc<FrozenStructures> {
    static FROZEN: LazyLock<Arc<FrozenStructures>> = LazyLock::new(|| {
        let corpus = corpus_registries();
        let placed = corpus.structures.keys().cloned().collect();
        Arc::new(freeze_placed(&corpus, &placed, &template_files))
    });
    &FROZEN
}

pub fn freeze_placed(
    corpus_registries: &Corpus,
    placed: &BTreeSet<ResourceLocationBuf>,
    templates: &impl Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
) -> FrozenStructures {
    mcrs_minecraft_worldgen_generator::structures::freeze(&StructureInputs {
        sets: &corpus_registries.sets,
        structures: &corpus_registries.structures,
        pools: &corpus_registries.pools,
        placed,
        templates,
        blocks: corpus(),
        registries: test_registries(),
        variants: &variant_inputs(),
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

pub fn parse_state(text: &str) -> PaletteState {
    let (name, properties) = match text.split_once('[') {
        Some((name, rest)) => (
            name,
            Some(
                rest.trim_end_matches(']')
                    .split(',')
                    .filter(|kv| !kv.is_empty())
                    .map(|kv| {
                        let (k, v) = kv.split_once('=').unwrap_or_else(|| panic!("{text}: {kv}"));
                        (k.to_owned(), v.to_owned())
                    })
                    .collect::<BTreeMap<_, _>>(),
            ),
        ),
        None => (text, None),
    };
    PaletteState {
        id: ResourceLocationBuf::read(name).unwrap(),
        properties,
    }
}

pub fn resolve(state: &PaletteState) -> mcrs_minecraft_chunk::VoxelId {
    resolve_palette_state(corpus(), state)
        .unwrap_or_else(|| panic!("{state} does not resolve"))
        .id
}

pub fn freeze(
    id: &str,
) -> (
    Template,
    mcrs_minecraft_worldgen_feature::template::FrozenTemplate,
    mcrs_minecraft_worldgen_feature::template::TemplateManifest,
) {
    let id = ResourceLocationBuf::read(id).unwrap();
    let bytes = mcrs_minecraft_worldgen_fixtures::template(&id)
        .unwrap_or_else(|| panic!("{id}: no such template"));
    let template: Template = read_template(&bytes).unwrap_or_else(|e| panic!("{id}: {e}"));
    let (frozen, manifest) = template
        .freeze(&id, corpus())
        .unwrap_or_else(|e| panic!("{e}"));
    (template, frozen, manifest)
}
