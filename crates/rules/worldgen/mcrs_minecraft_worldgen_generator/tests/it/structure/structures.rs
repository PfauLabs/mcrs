use super::super::fault::Checked;
use super::super::fault::Fault;
use super::super::fault::OrFault;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_generator_fixtures::structures::corpus_registries;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;

use std::collections::BTreeMap;

use std::collections::BTreeSet;

use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};

use mcrs_minecraft_core::VERSION;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

use mcrs_minecraft_resource::rl;

use mcrs_minecraft_worldgen_feature::pool::TemplatePool;

use mcrs_minecraft_worldgen_feature::template::Projection;

use mcrs_minecraft_worldgen_feature::template::{PaletteState, Template};

use mcrs_minecraft_worldgen_feature::template::{ResolvedState, TemplateBlock};

use mcrs_minecraft_structure_piece::piece::OceanTemperature;
use mcrs_minecraft_worldgen_structure::MineshaftType;

use mcrs_minecraft_worldgen_structure::{Structure, StructureSet};

use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;

use mcrs_minecraft_worldgen_generator::structures::live_sets;

use mcrs_minecraft_worldgen_generator::structures::{StructureInputs, VariantInputs, freeze};

use mcrs_minecraft_registry_fixtures::biome_id;

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::test_registries;

use mcrs_minecraft_worldgen_structure::frozen::FrozenStructures;

use mcrs_minecraft_worldgen_structure::frozen::{FrozenElement, StructureKind};

pub(crate) fn frozen() -> &'static FrozenStructures {
    frozen_shared()
}

fn structure(
    name: &str,
) -> Checked<&'static mcrs_minecraft_worldgen_structure::frozen::FrozenStructure> {
    let frozen = frozen();
    let id = ResourceLocationBuf::read(name)?;
    let index = frozen
        .structure_ids
        .get(&id)
        .or_fault(format!("no structure {name}"))?;
    frozen
        .structures
        .get(usize::from(index.0))
        .or_fault(format!("no frozen structure {name}"))
}

#[test]
fn the_corpus_freezes() -> Checked {
    the_cat_variants_freeze_with_the_swamp_hut_in_their_structure_tag()?;
    every_hardcoded_type_freezes_its_own_config()?;
    every_template_a_structure_names_is_loaded_and_the_pools_expand()?;
    each_dimension_source_keeps_the_sets_its_biomes_admit()
}

fn the_cat_variants_freeze_with_the_swamp_hut_in_their_structure_tag() -> Checked {
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_structure::spawn_condition::SpawnContext;

    let frozen = frozen();
    let variants = &frozen.variants;
    assert_eq!(variants.cats.ids.len(), 11);
    assert_eq!(
        variants.cats.ids.first(),
        Some(&rl!("minecraft:all_black").to_buf())
    );
    assert_eq!(
        variants.cat_sounds,
        vec![
            rl!("minecraft:classic").to_buf(),
            rl!("minecraft:royal").to_buf(),
        ]
    );
    let in_hut = SpawnContext {
        structure: Some(
            frozen
                .structure_ids
                .get(&rl!("minecraft:swamp_hut").to_buf())
                .or_fault("the swamp hut")?
                .0,
        ),
        biome: u8::try_from(biome_id(test_registries(), "minecraft:swamp")?.number())?,
        moon_brightness: 1.0,
    };
    let mut rng = WorldgenRandom::new(1);
    for _ in 0..20 {
        assert_eq!(
            variants.cats.pick(&in_hut, &mut rng),
            Some(&rl!("minecraft:all_black").to_buf())
        );
    }
    let elsewhere = SpawnContext {
        structure: Some(
            frozen
                .structure_ids
                .get(&rl!("minecraft:igloo").to_buf())
                .or_fault("the igloo")?
                .0,
        ),
        moon_brightness: 0.0,
        ..in_hut
    };
    let mut picked = BTreeSet::new();
    for _ in 0..200 {
        let cat = variants
            .cats
            .pick(&elsewhere, &mut rng)
            .or_fault("a cat variant")?;
        picked.insert(cat.clone());
    }
    assert_eq!(picked.len(), 10);
    assert!(!picked.contains(&rl!("minecraft:all_black").to_buf()));
    Ok(())
}

fn every_hardcoded_type_freezes_its_own_config() -> Checked {
    let biome = |name: &str| -> Checked<usize> { Ok(biome_id(test_registries(), name)?.index()) };
    let StructureKind::Mineshaft {
        mineshaft_type,
        blocking,
    } = &structure("minecraft:mineshaft_mesa")?.kind
    else {
        return Err(Fault::new("not a mineshaft"));
    };
    assert_eq!(*mineshaft_type, MineshaftType::Mesa);
    assert!(blocking.contains(biome("minecraft:deep_dark")?));
    assert!(!blocking.contains(biome("minecraft:plains")?));

    let StructureKind::OceanMonument { surrounding } = &structure("minecraft:monument")?.kind
    else {
        return Err(Fault::new("not a monument"));
    };
    assert!(surrounding.contains(biome("minecraft:deep_ocean")?));
    assert!(surrounding.contains(biome("minecraft:river")?));
    assert!(!surrounding.contains(biome("minecraft:plains")?));

    let StructureKind::OceanRuin(config) = &structure("minecraft:ocean_ruin_warm")?.kind else {
        return Err(Fault::new("not an ocean ruin"));
    };
    assert_eq!(config.biome_temp, OceanTemperature::Warm);
    assert_eq!(
        (config.large_probability, config.cluster_probability),
        (0.3, 0.9)
    );

    let StructureKind::RuinedPortal {
        setups,
        portals,
        giant_portals,
    } = &structure("minecraft:ruined_portal")?.kind
    else {
        return Err(Fault::new("not a ruined portal"));
    };
    assert_eq!(setups.len(), 2);
    let first_setup = setups.first().or_fault("a ruined portal setup")?;
    assert!(first_setup.can_be_cold && !first_setup.replace_with_blackstone);
    assert_eq!((portals.len(), giant_portals.len()), (10, 3));
    let mut portal_sizes: Vec<[u16; 3]> = Vec::new();
    for id in portals {
        let manifest = frozen()
            .manifests
            .get(id.0 as usize)
            .or_fault("a portal manifest")?;
        portal_sizes.push(manifest.size);
    }
    assert!(portal_sizes.iter().all(|size| *size != [0; 3]));

    let StructureKind::Shipwreck {
        is_beached,
        templates,
    } = &structure("minecraft:shipwreck_beached")?.kind
    else {
        return Err(Fault::new("not a shipwreck"));
    };
    assert!(is_beached);
    assert_eq!(templates.len(), 11);
    let StructureKind::Shipwreck { templates, .. } = &structure("minecraft:shipwreck")?.kind else {
        return Err(Fault::new("not a shipwreck"));
    };
    assert_eq!(templates.len(), 20);
    assert!(matches!(
        structure("minecraft:nether_fossil")?.kind,
        StructureKind::NetherFossil { .. }
    ));
    Ok(())
}

fn every_template_a_structure_names_is_loaded_and_the_pools_expand() -> Checked {
    let frozen = frozen();
    for structure in corpus_registries().structures.values() {
        for path in structure.templates() {
            let id = frozen.template_ids.get(path).or_fault(format!("{path}"))?;
            let template = frozen
                .templates
                .get(id.0 as usize)
                .or_fault(format!("{path}"))?;
            assert_ne!(template.size, [0; 3], "{path}");
        }
    }
    let missing =
        ResourceLocationBuf::read("minecraft:ancient_city/walls/intact_horizontal_wall_stairs_5")?;
    let substitute_id = frozen
        .template_ids
        .get(&missing)
        .or_fault("the substitute template")?;
    let substitute = frozen
        .templates
        .get(substitute_id.0 as usize)
        .or_fault("the substitute template")?;
    assert_eq!(substitute.size, [0; 3]);
    assert!(substitute.palettes.is_empty());
    assert_eq!(
        frozen
            .templates
            .iter()
            .filter(|template| template.size == [0; 3])
            .count(),
        1
    );

    assert_eq!(structure("minecraft:village_plains")?.step_index, 40);
    assert_eq!(structure("minecraft:ancient_city")?.step_index, 0);

    let empty = *frozen
        .pool_ids
        .get(&rl!("minecraft:empty").to_buf())
        .or_fault("the empty pool")?;
    let empty_pool = frozen
        .pools
        .get(usize::from(empty.0))
        .or_fault("the empty pool")?;
    assert_eq!(empty_pool.fallback, empty);
    assert!(empty_pool.expanded.is_empty());
    assert_eq!(empty_pool.max_size, 0);
    let houses_id = frozen
        .pool_ids
        .get(&rl!("minecraft:village/plains/houses").to_buf())
        .or_fault("the houses pool")?;
    let houses = frozen
        .pools
        .get(usize::from(houses_id.0))
        .or_fault("the houses pool")?;
    assert!(
        houses.expanded.len()
            > houses
                .expanded
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
    );
    assert!(houses.max_size > 1);
    Ok(())
}

fn live_set_names(source: &BiomeSource) -> Checked<Vec<String>> {
    let frozen = frozen();
    let mask =
        mcrs_minecraft_worldgen_generator_fixtures::feature_programs::possible_biome_mask(source);
    let names: Checked<Vec<String>> = live_sets(frozen, &mask)?
        .into_iter()
        .map(|(set, _)| {
            let set = frozen.sets.get(usize::from(set.0)).or_fault("a live set")?;
            Ok(set.id.to_string())
        })
        .collect();
    names
}

pub(crate) fn preset(name: &str) -> BiomeSource {
    BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(name),
    ))
}

fn each_dimension_source_keeps_the_sets_its_biomes_admit() -> Checked {
    let every: Vec<String> = frozen().sets.iter().map(|set| set.id.to_string()).collect();
    let overworld: Vec<String> = every
        .iter()
        .filter(|id| {
            !matches!(
                id.as_str(),
                "minecraft:end_cities" | "minecraft:nether_complexes" | "minecraft:nether_fossils"
            )
        })
        .cloned()
        .collect();
    assert_eq!(live_set_names(&preset("minecraft:overworld"))?, overworld);
    assert_eq!(
        live_set_names(&preset("minecraft:nether"))?,
        [
            "minecraft:nether_complexes",
            "minecraft:nether_fossils",
            "minecraft:ruined_portals"
        ]
    );
    assert_eq!(
        live_set_names(&BiomeSource::TheEnd)?,
        ["minecraft:end_cities"]
    );
    Ok(())
}

fn parse<T: serde::de::DeserializeOwned>(
    entries: &[(&str, &str)],
) -> Checked<BTreeMap<ResourceLocationBuf, T>> {
    let mut parsed = BTreeMap::new();
    for (id, json) in entries {
        let value = serde_json::from_str(json).map_err(|e| Fault::new(format!("{id}: {e}")))?;
        parsed.insert(ResourceLocationBuf::read(id)?, value);
    }
    Ok(parsed)
}

fn try_freeze(
    sets: &[(&str, &str)],
    structures: &[(&str, &str)],
    pools: &[(&str, &str)],
) -> Checked<Result<FrozenStructures, String>> {
    try_freeze_with(sets, structures, pools, |_| None, &|_| None)
}

fn try_freeze_with(
    sets: &[(&str, &str)],
    structures: &[(&str, &str)],
    pools: &[(&str, &str)],
    template: impl Fn(&ResourceLocationBuf) -> Option<Template>,
    resolve: &dyn Fn(&PaletteState) -> Option<ResolvedState>,
) -> Checked<Result<FrozenStructures, String>> {
    let sets = parse::<StructureSet>(sets)?;
    let structures = parse::<Structure>(structures)?;
    let pools = parse::<TemplatePool>(pools)?;
    let placed = structures.keys().cloned().collect();
    let templates = |names: &BTreeSet<ResourceLocationBuf>| {
        names
            .iter()
            .filter_map(|id| Some((id.clone(), template(id)?)))
            .collect()
    };
    Ok(freeze(&StructureInputs {
        sets: &sets,
        structures: &structures,
        pools: &pools,
        placed: &placed,
        templates: &templates,
        resolve: &resolve,
        registries: test_registries(),
        variants: &VariantInputs::default(),
    })
    .map_err(|error| error.to_string()))
}

fn check(
    sets: &[(&str, &str)],
    structures: &[(&str, &str)],
    pools: &[(&str, &str)],
) -> Checked<String> {
    try_freeze(sets, structures, pools)?
        .err()
        .or_fault("the check fires")
}

const EMPTY_POOL: &str = r#"{"elements": [], "fallback": "minecraft:empty"}"#;

fn jigsaw(extra: &str) -> String {
    jigsaw_reaching(80, extra)
}

fn jigsaw_from(pool: &str) -> String {
    jigsaw("").replace(
        r#""start_pool": "minecraft:empty""#,
        &format!(r#""start_pool": "{pool}""#),
    )
}

fn jigsaw_reaching(max_distance_from_center: i32, extra: &str) -> String {
    format!(
        r#"{{"type": "minecraft:jigsaw", "biomes": [], "spawn_overrides": {{}}, "step": "surface_structures",
            "start_pool": "minecraft:empty", "size": 1, "start_height": {{"absolute": 0}},
            "use_expansion_hack": false, "max_distance_from_center": {max_distance_from_center} {extra}}}"#
    )
}

fn spread(extra: &str) -> String {
    format!(
        r#"{{"structures": [{{"structure": "minecraft:s", "weight": 1}}],
            "placement": {{"type": "minecraft:random_spread", "salt": 1, "spacing": 10, "separation": 2 {extra}}}}}"#
    )
}

#[test]
fn the_jigsaw_range_plus_its_terrain_margin_stays_within_128() -> Checked {
    let adapted = r#", "terrain_adaptation": "beard_thin""#;
    let at_the_bound = jigsaw_reaching(116, adapted);
    assert!(
        try_freeze(
            &[],
            &[("minecraft:s", &at_the_bound)],
            &[("minecraft:empty", EMPTY_POOL)]
        )?
        .is_ok()
    );
    assert_eq!(
        check(
            &[],
            &[("minecraft:s", &jigsaw_reaching(117, adapted))],
            &[("minecraft:empty", EMPTY_POOL)]
        )?,
        "minecraft:s: max_distance_from_center 117 plus the terrain adaptation margin 12 exceeds 128"
    );
    Ok(())
}

#[test]
fn every_dangling_id_is_named() -> Checked {
    assert_eq!(
        check(
            &[("minecraft:a", &spread(""))],
            &[],
            &[("minecraft:empty", EMPTY_POOL)]
        )?,
        "minecraft:a: names the structure minecraft:s, which is not loaded"
    );
    assert_eq!(
        check(&[], &[("minecraft:s", &jigsaw(""))], &[])?,
        "minecraft:s: names the template pool minecraft:empty, which is not loaded"
    );
    assert_eq!(
        check(
            &[],
            &[("minecraft:s", &jigsaw_from("minecraft:p"))],
            &[("minecraft:p", EMPTY_POOL)]
        )?,
        "minecraft:p: names the template pool minecraft:empty, which is not loaded"
    );
    let alias = r#", "pool_aliases": [{"type": "minecraft:direct", "alias": "minecraft:x", "target": "minecraft:gone"}]"#;
    assert_eq!(
        check(
            &[],
            &[("minecraft:s", &jigsaw(alias))],
            &[("minecraft:empty", EMPTY_POOL)]
        )?,
        "minecraft:s: names the template pool minecraft:gone, which is not loaded"
    );
    let zone = spread(r#", "exclusion_zone": {"other_set": "minecraft:gone", "chunk_count": 1}"#);
    assert_eq!(
        check(
            &[("minecraft:a", &zone)],
            &[("minecraft:s", &jigsaw(""))],
            &[("minecraft:empty", EMPTY_POOL)]
        )?,
        "minecraft:a: names the structure set minecraft:gone, which is not loaded"
    );
    let tagged = jigsaw("").replace(
        r#""biomes": []"#,
        r##""biomes": "#minecraft:has_structure/gone""##,
    );
    let error = check(
        &[],
        &[("minecraft:s", &tagged)],
        &[("minecraft:empty", EMPTY_POOL)],
    )?;
    assert!(
        error.contains("minecraft:has_structure/gone")
            && error.contains("minecraft:worldgen/biome"),
        "{error}"
    );
    let igloo = r#"{"type": "minecraft:igloo", "biomes": [], "spawn_overrides": {}, "step": "surface_structures"}"#;
    assert_eq!(
        check(&[], &[("minecraft:s", igloo)], &[])?,
        "minecraft:s: names the template minecraft:igloo/top, which is not loaded"
    );
    Ok(())
}

#[test]
fn a_pool_naming_no_loaded_template_places_an_empty_one() {
    let pool = r#"{"fallback": "minecraft:p", "elements": [{"weight": 2, "element": {
        "element_type": "minecraft:single_pool_element", "location": "minecraft:gone",
        "processors": "minecraft:empty", "projection": "rigid"}}]}"#;
    let frozen = try_freeze(
        &[],
        &[("minecraft:s", &jigsaw_from("minecraft:p"))],
        &[("minecraft:p", pool)],
    )
    .expect("the pool parses")
    .unwrap();
    assert_eq!(frozen.templates.len(), 1);
    assert_eq!(frozen.pools[0].expanded.len(), 2);
    assert_eq!(frozen.pools[0].max_size, 2);
}

#[test]
fn a_list_imposes_its_projection_on_every_member() {
    let pool = r#"{"fallback": "minecraft:p", "elements": [{"weight": 1, "element": {
        "element_type": "minecraft:list_pool_element", "projection": "terrain_matching", "elements": [{
            "element_type": "minecraft:single_pool_element", "location": "minecraft:gone",
            "processors": "minecraft:empty", "projection": "rigid"}]}}]}"#;
    let frozen = try_freeze(
        &[],
        &[("minecraft:s", &jigsaw_from("minecraft:p"))],
        &[("minecraft:p", pool)],
    )
    .expect("the pool parses")
    .unwrap();
    let FrozenElement::List { elements, .. } =
        &frozen.elements[frozen.pools[0].expanded[0].0 as usize]
    else {
        panic!("the pool holds a list");
    };
    assert!(matches!(
        frozen.elements[elements[0].0 as usize],
        FrozenElement::Single {
            projection: Projection::TerrainMatching,
            ..
        }
    ));
}

fn template_with_a_jigsaw_to(pool: &str) -> Template {
    let mut nbt = NbtCompound::new();
    nbt.put("id", "minecraft:jigsaw");
    nbt.put("pool", pool);
    Template {
        size: [1, 1, 1],
        entities: vec![],
        blocks: vec![TemplateBlock {
            nbt: Some(nbt),
            pos: [0, 0, 0],
            state: 0,
        }],
        palette: Some(vec![PaletteState {
            id: rl!("minecraft:jigsaw").to_buf(),
            properties: Some([("orientation".to_owned(), "north_up".to_owned())].into()),
        }]),
        palettes: None,
        data_version: VERSION.world_version,
    }
}

#[test]
fn a_jigsaw_names_a_loaded_pool_or_an_alias_of_its_structure() -> Checked {
    let pool = r#"{"fallback": "minecraft:empty", "elements": [{"weight": 1, "element": {
        "element_type": "minecraft:single_pool_element", "location": "minecraft:t",
        "processors": "minecraft:empty", "projection": "rigid"}}]}"#;
    let pools = [("minecraft:empty", EMPTY_POOL), ("minecraft:p", pool)];
    let template = |_: &ResourceLocationBuf| Some(template_with_a_jigsaw_to("minecraft:gone"));
    let resolve = |state: &PaletteState| resolve_palette_state(corpus(), state);
    let start = jigsaw("").replace(
        r#""start_pool": "minecraft:empty""#,
        r#""start_pool": "minecraft:p""#,
    );
    assert_eq!(
        try_freeze_with(&[], &[("minecraft:s", &start)], &pools, template, &resolve)?
            .err()
            .expect("the check fires"),
        "minecraft:s: the jigsaw at [0, 0, 0] in minecraft:t names the template pool minecraft:gone, which is neither loaded nor aliased"
    );
    let aliased = jigsaw(
        r#", "pool_aliases": [{"type": "minecraft:direct", "alias": "minecraft:gone", "target": "minecraft:empty"}]"#,
    )
    .replace(r#""start_pool": "minecraft:empty""#, r#""start_pool": "minecraft:p""#);
    assert!(
        try_freeze_with(
            &[],
            &[("minecraft:s", &aliased)],
            &pools,
            template,
            &resolve
        )?
        .is_ok()
    );
    Ok(())
}
