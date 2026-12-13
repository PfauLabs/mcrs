use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_builtin as builtin;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub fn built_template_pools() -> BTreeMap<ResourceLocationBuf, Vec<u8>> {
    built_json("template_pool")
}

pub fn built_biomes() -> BTreeMap<ResourceLocationBuf, Vec<u8>> {
    encoded(builtin::biomes().unwrap_or_else(|error| panic!("{error}")))
}

fn encoded<T: serde::Serialize>(
    entries: BTreeMap<ResourceLocationBuf, T>,
) -> BTreeMap<ResourceLocationBuf, Vec<u8>> {
    entries
        .into_iter()
        .map(|(id, value)| {
            let json =
                serde_json::to_vec(&value).unwrap_or_else(|e| panic!("{id} does not encode: {e}"));
            (id, json)
        })
        .collect()
}

pub(crate) fn built_json(folder: &str) -> BTreeMap<ResourceLocationBuf, Vec<u8>> {
    type Json = LazyLock<BTreeMap<ResourceLocationBuf, Vec<u8>>>;
    static NOISES: Json = LazyLock::new(|| encoded(builtin::noises()));
    static DENSITY_FUNCTIONS: Json = LazyLock::new(|| {
        encoded(builtin::density_functions().unwrap_or_else(|error| panic!("{error}")))
    });
    static NOISE_SETTINGS: Json = LazyLock::new(|| encoded(builtin::noise_settings()));
    static TEMPLATE_POOLS: Json = LazyLock::new(|| {
        encoded(builtin::template_pools().unwrap_or_else(|error| panic!("{error}")))
    });
    match folder {
        "biome" => built_biomes(),
        "noise" => NOISES.clone(),
        "density_function" => DENSITY_FUNCTIONS.clone(),
        "noise_settings" => NOISE_SETTINGS.clone(),
        "template_pool" => TEMPLATE_POOLS.clone(),
        _ => BTreeMap::new(),
    }
}
