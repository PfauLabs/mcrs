use std::sync::OnceLock;

use anyhow::Context as _;

use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::test_registries::{ClientPacks, test_registries};

pub fn registries_over(leading: &[&str]) -> anyhow::Result<Registries> {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use crate::test_registries::{load_received, sent_by};
    use mcrs_minecraft_game_registries::registries::Reports;
    use mcrs_minecraft_registry_receive::Received;

    const REPORTS: Reports<'static> = Reports {
        datapack: include_bytes!(concat!(
            env!("MCRS_WORKSPACE_ROOT"),
            "/assets/mcrs/reports/datapack.json"
        )),
        registries: include_bytes!(concat!(
            env!("MCRS_WORKSPACE_ROOT"),
            "/assets/mcrs/reports/registries.json"
        )),
    };
    static SENT: OnceLock<Received> = OnceLock::new();
    static OVER: OnceLock<Mutex<HashMap<Vec<String>, Registries>>> = OnceLock::new();

    let key: Vec<String> = leading.iter().map(|name| (*name).to_owned()).collect();
    let mut over = OVER
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(registries) = over.get(&key) {
        return Ok(registries.clone());
    }
    let mut received = SENT
        .get_or_init(|| sent_by(test_registries(), ClientPacks::Unknown))
        .clone();
    let biome_key = mcrs_minecraft_worldgen_key::registry_keys::BIOME
        .location()
        .to_buf();
    let (_, entries) = received
        .registries
        .iter_mut()
        .find(|(registry, _)| *registry == biome_key)
        .context("the server sends its biomes")?;
    let stand_in = entries
        .iter()
        .find(|(name, _)| name.as_str() == "minecraft:plains")
        .map(|(_, data)| data.clone())
        .context("the server sends minecraft:plains")?;
    let loaded = entries.len();
    for name in leading {
        if !entries.iter().any(|(entry, _)| entry.as_str() == *name) {
            let name =
                ResourceLocationBuf::read(name).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
            entries.push((name, stand_in.clone()));
        }
    }
    let rank = |name: &ResourceLocationBuf| {
        leading
            .iter()
            .position(|leading| *leading == name.as_str())
            .unwrap_or(leading.len())
    };
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&index| {
        entries
            .get(index)
            .map_or(leading.len(), |(name, _)| rank(name))
    });
    let mut renumbered = vec![0; loaded];
    for (new, &old) in order.iter().enumerate() {
        if let Some(number) = renumbered.get_mut(old) {
            *number = new as i32;
        }
    }
    *entries = order
        .iter()
        .filter_map(|&index| entries.get(index).cloned())
        .collect();
    for (_, biome_tags) in received
        .tags
        .iter_mut()
        .filter(|(registry, _)| *registry == biome_key)
    {
        for (_, members) in biome_tags {
            for member in members {
                *member = *renumbered
                    .get(*member as usize)
                    .context("a biome tag names a loaded biome")?;
            }
        }
    }
    let (loaded, _) = load_received(REPORTS, &received, None)
        .map_err(|error| anyhow::anyhow!("the renumbered biomes do not load: {error}"))?;
    over.insert(key, loaded.clone());
    Ok(loaded)
}

pub fn biome_registry(names: &[&str]) -> anyhow::Result<Registries> {
    let mut names = names.to_vec();
    names.sort_unstable();
    registries_over(&names)
}

pub fn preset_ids() -> std::collections::HashMap<String, u8> {
    let mut ids = std::collections::HashMap::new();
    for biome in mcrs_minecraft_biome::overworld_preset::overworld_parameter_list().values() {
        let next = ids.len() as u8;
        ids.entry(biome.to_string()).or_insert(next);
    }
    ids
}

pub fn registry_numbered_as(
    ids: &std::collections::HashMap<String, u8>,
) -> anyhow::Result<Registries> {
    let mut named: Vec<(&u8, &String)> = ids.iter().map(|(name, id)| (id, name)).collect();
    named.sort();
    let names: Vec<&str> = named.into_iter().map(|(_, name)| name.as_str()).collect();
    registries_over(&names)
}
