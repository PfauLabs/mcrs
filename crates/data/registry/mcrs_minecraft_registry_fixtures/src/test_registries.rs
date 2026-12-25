#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test support reports a failure by panicking"
)]

use mcrs_minecraft_datapack::{
    KnownPack, PackFiles, PackSource, RootPacks, SelectedStack, read_vanilla,
};
use mcrs_minecraft_fixtures::workspace_root;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::{
    ClientPacks, Diagnostics, Namer, Origin, Registries, RegistriesBuilder, Resolve,
};
use mcrs_minecraft_registry_load::{
    ErrorChain, RegistryAdditions, RegistryLoadError, load, load_stacked,
};
use mcrs_minecraft_registry_receive::{Received, receive};
use mcrs_minecraft_resource::{Registered, RegistryValue, ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_resource_id::{Id, ResolveError};
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use mcrs_minecraft_game_registries::registries::Reports;
use mcrs_minecraft_game_registries::registries::declarations;

pub fn load_registries(
    source: &dyn PackSource,
    additions: RegistryAdditions,
) -> Result<(Registries, Diagnostics), RegistryLoadError> {
    let loaded = load_stacked(source, additions)?;
    Ok((loaded.registries, loaded.diagnostics))
}

pub fn load_received(
    reports: Reports<'_>,
    received: &Received,
    vanilla: Option<&dyn PackSource>,
) -> Result<(Registries, Diagnostics), RegistryLoadError> {
    let declarations =
        declarations(reports, Vec::new()).map_err(RegistryLoadError::Declarations)?;
    let builder = RegistriesBuilder::new(declarations).map_err(RegistryLoadError::Load)?;
    let read = vanilla.map(|source| move |path: &str| read_vanilla(source, path));
    receive(builder, received, read).map_err(RegistryLoadError::Load)
}

pub fn test_packs() -> mcrs_minecraft_datapack::DirectoryPacks {
    mcrs_minecraft_datapack::DirectoryPacks::new(
        assets().expect("the working directory lies inside the workspace"),
        mcrs_minecraft_client_jar::vanilla_dir()
            .expect("the vanilla data pack is installed")
            .to_owned(),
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

struct TestLoaded {
    registries: Registries,
    known_packs: Vec<KnownPack>,
}

static TEST_LOADED: std::sync::LazyLock<TestLoaded> = std::sync::LazyLock::new(|| {
    let loaded = load_stacked(&test_packs(), test_additions())
        .unwrap_or_else(|error| panic!("the registries are unusable:\n{error}"));
    TestLoaded {
        known_packs: loaded.stack.known_packs().cloned().collect(),
        registries: loaded.registries,
    }
});

pub fn test_registries() -> &'static Registries {
    &TEST_LOADED.registries
}

pub fn test_known_packs() -> &'static [KnownPack] {
    &TEST_LOADED.known_packs
}

pub fn test_registries_with(add: fn(&mut RegistryAdditions)) -> Registries {
    let mut additions = test_additions();
    add(&mut additions);
    loaded(additions)
}

fn loaded(additions: RegistryAdditions) -> Registries {
    load_registries(&test_packs(), additions).map_or_else(
        |error| panic!("the registries are unusable:\n{}", ErrorChain(&error)),
        |(registries, _)| registries,
    )
}

static TEST_NETWORK: std::sync::LazyLock<mcrs_minecraft_registries::NetworkSnapshot> =
    std::sync::LazyLock::new(|| {
        mcrs_minecraft_registries::NetworkSnapshot::new(&TEST_LOADED.registries)
            .unwrap_or_else(|error| panic!("the registries cannot be sent:\n{error}"))
    });

pub fn test_network() -> &'static mcrs_minecraft_registries::NetworkSnapshot {
    &TEST_NETWORK
}

pub fn sent_by(registries: &Registries, packs: ClientPacks) -> Received {
    use mcrs_minecraft_protocol::Decode;
    use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};

    let network = mcrs_minecraft_registries::NetworkSnapshot::new(registries)
        .unwrap_or_else(|error| panic!("the registries cannot be sent:\n{error}"));
    let registries = network
        .registry_data(packs)
        .map(|(_, body)| {
            let packet = ClientboundRegistryData::decode(&mut &body[..])
                .expect("the load encodes registry data it can read");
            let entries = packet
                .entries
                .into_iter()
                .map(|entry| {
                    (
                        entry.id.into(),
                        entry.data.map(std::borrow::Cow::into_owned),
                    )
                })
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
    let builder = RegistriesBuilder::new(declarations)
        .unwrap_or_else(|diagnostics| panic!("the declarations are refused:\n{diagnostics}"));
    load(builder, &stack, PackFiles::default()).map_or_else(
        |diagnostics| panic!("the declarations do not load:\n{diagnostics}"),
        |(registries, _)| registries,
    )
}

pub fn assets() -> Option<PathBuf> {
    workspace_root().map(|root| root.join("assets"))
}

#[derive(Debug)]
pub enum ReadNamedError {
    Parse(serde_json::Error),
    Resolve(ResolveError),
}

impl std::fmt::Display for ReadNamedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(error) => error.fmt(f),
            Self::Resolve(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ReadNamedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(error) => Some(error),
            Self::Resolve(error) => Some(error),
        }
    }
}

pub fn read_named<T: Resolve>(set: &Registries, json: &str) -> Result<T, ReadNamedError>
where
    T::Named: DeserializeOwned,
{
    let named = serde_json::from_str::<T::Named>(json).map_err(ReadNamedError::Parse)?;
    T::resolve(named, set).map_err(ReadNamedError::Resolve)
}

#[derive(Deserialize)]
pub struct Flags {
    pub elements: bool,
    pub stable: bool,
}

#[derive(Deserialize)]
pub struct DatapackReport {
    pub registries: BTreeMap<String, Flags>,
}

pub fn datapack_report() -> DatapackReport {
    let path = assets()
        .expect("the working directory lies inside the workspace")
        .join("mcrs/reports/datapack.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stability {
    Stable,
    Unstable,
}

pub fn declared_registries(stability: Stability) -> BTreeSet<String> {
    datapack_report()
        .registries
        .into_iter()
        .filter(|(_, flags)| flags.elements && flags.stable == (stability == Stability::Stable))
        .map(|(registry, _)| registry)
        .collect()
}

pub fn every_registry() -> BTreeSet<String> {
    let path = assets()
        .expect("the working directory lies inside the workspace")
        .join("mcrs/reports/registries.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let report: BTreeMap<String, IgnoredAny> =
        serde_json::from_str(&text).expect("the registry report parses");
    report
        .into_keys()
        .chain(declared_registries(Stability::Unstable))
        .chain(declared_registries(Stability::Stable))
        .collect()
}

pub fn loaded_names(set: &Registries, registry: &str) -> Vec<String> {
    set.names_of(&ResourceLocationBuf::read(registry).expect("the registry name is a location"))
        .unwrap_or_else(|| panic!("{registry} is not a loaded registry"))
        .iter()
        .map(ToString::to_string)
        .collect()
}

pub fn tag_members<R: Registered>(set: &Registries, tag: &str) -> Vec<String> {
    let tags = set
        .tags::<R>()
        .unwrap_or_else(|| panic!("the load builds the tags of {}", std::any::type_name::<R>()));
    let id = tags
        .id(&TagKeyBuf::from_location(
            ResourceLocationBuf::read(tag).expect("the tag name is a location"),
        ))
        .unwrap_or_else(|| panic!("{tag} is a loaded tag of {}", std::any::type_name::<R>()));
    tags.members(id)
        .map(|member| {
            set.name(member)
                .expect("a tag member is a loaded entry")
                .as_str()
                .to_owned()
        })
        .collect()
}

pub fn from_pack<V: RegistryValue + 'static>(
    set: &Registries,
    pack: &str,
) -> Vec<ResourceLocationBuf> {
    let registry = set
        .registry::<V>()
        .unwrap_or_else(|| panic!("{} is not loaded", std::any::type_name::<V>()));
    registry
        .iter()
        .filter(|(id, _, _)| set.origin(*id).map(Origin::id) == Some(pack))
        .map(|(_, name, _)| name.clone())
        .collect()
}

pub fn key_of<V: RegistryValue>() -> ResourceLocationBuf {
    <V::Registry as Registered>::REGISTRY.location().into()
}

pub fn registry_id<R>(registry: &str, name: &str) -> Id<R> {
    let location = |text: &str| ResourceLocationBuf::read(text).expect("a resource location");
    let number = test_registries()
        .id_of(&location(registry), &location(name))
        .unwrap_or_else(|| panic!("{registry} has no {name}"));
    Id::checked(number, usize::MAX).expect("a registry id")
}

pub fn sorted(tag: NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(mut compound) => {
            compound.child_tags = compound
                .child_tags
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();
            compound.child_tags.sort_by(|a, b| a.0.cmp(&b.0));
            NbtTag::Compound(compound)
        }
        NbtTag::List(list) => NbtTag::List(list.into_iter().map(sorted).collect()),
        other => other,
    }
}
