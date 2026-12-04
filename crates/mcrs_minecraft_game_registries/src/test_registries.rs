#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test support reports a failure by panicking"
)]

use std::sync::Arc;

use mcrs_minecraft_datapack::{RootPacks, SelectedStack};
use mcrs_minecraft_registries::{Received, Registries, RegistryAdditions};

use crate::registry_load::load_registries;

pub fn test_packs() -> mcrs_minecraft_datapack::DirectoryPacks {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    mcrs_minecraft_datapack::DirectoryPacks::new(
        assets,
        mcrs_minecraft_fixtures::vanilla_dir().to_owned(),
    )
}

pub fn test_additions() -> RegistryAdditions {
    let mut additions = RegistryAdditions::default();
    additions
        .local_packs
        .extend(mcrs_minecraft_datapack::REPOSITORY_PACKS.map(str::to_owned));
    mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen(&mut additions)
        .unwrap_or_else(|error| panic!("{error}"));
    additions
}

static TEST_REGISTRIES: std::sync::LazyLock<Registries> =
    std::sync::LazyLock::new(|| loaded(test_additions()));

pub fn test_registries() -> &'static Registries {
    &TEST_REGISTRIES
}

pub fn test_registries_with(add: fn(&mut RegistryAdditions)) -> Registries {
    let mut additions = test_additions();
    add(&mut additions);
    loaded(additions)
}

fn loaded(additions: RegistryAdditions) -> Registries {
    load_registries(&test_packs(), additions)
        .map(|(registries, _)| registries)
        .unwrap_or_else(|error| panic!("the registries are unusable:\n{error}"))
}

static TEST_NETWORK: std::sync::LazyLock<mcrs_minecraft_registries::NetworkSnapshot> =
    std::sync::LazyLock::new(|| {
        mcrs_minecraft_registries::NetworkSnapshot::new(&TEST_REGISTRIES)
            .unwrap_or_else(|error| panic!("the registries cannot be sent:\n{error}"))
    });

pub fn test_network() -> &'static mcrs_minecraft_registries::NetworkSnapshot {
    &TEST_NETWORK
}

pub fn sent_by(registries: &Registries, known: bool) -> Received {
    use mcrs_minecraft_protocol::Decode;
    use mcrs_minecraft_protocol::packets::configuration::{
        ClientboundRegistryData, ClientboundUpdateTags,
    };

    let network = mcrs_minecraft_registries::NetworkSnapshot::new(registries)
        .unwrap_or_else(|error| panic!("the registries cannot be sent:\n{error}"));
    let registries = network
        .registry_data(known)
        .map(|body| {
            let packet = ClientboundRegistryData::decode(&mut &body[..])
                .expect("the load encodes registry data it can read");
            let entries = packet
                .entries
                .into_iter()
                .map(|entry| (entry.id.into(), entry.data.map(|data| data.into_owned())))
                .collect();
            (packet.registry.into(), entries)
        })
        .collect();
    let tags = ClientboundUpdateTags::decode(&mut network.tags())
        .expect("the load encodes tags it can read")
        .registries
        .into_iter()
        .map(|registry| {
            let tags = registry
                .tags
                .into_iter()
                .map(|tag| (tag.name.into(), tag.entries.iter().map(|id| id.0).collect()))
                .collect();
            (registry.registry.into(), tags)
        })
        .collect();
    Received { registries, tags }
}

pub fn registries_declaring(
    declarations: Vec<mcrs_minecraft_registries::Declaration>,
) -> Registries {
    let SelectedStack { stack, .. } = RootPacks::vanilla()
        .stack(&[], &[], Vec::new())
        .unwrap_or_else(|conflict| panic!("{conflict}"));
    Registries::load(
        declarations,
        Arc::new(stack),
        mcrs_minecraft_datapack::PackFiles::default(),
    )
    .map(|(registries, _)| registries)
    .unwrap_or_else(|diagnostics| panic!("the declarations do not load:\n{diagnostics}"))
}
