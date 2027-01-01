use mcrs_minecraft_registry_catalog::Names;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::BTreeMap;

use crate::banner_pattern::BannerPattern;
use crate::block_transformer::BlockTransformer;
use crate::chat_type::ChatType;
use crate::decorated_pot_pattern::DecoratedPotPattern;
use crate::jukebox_song::JukeboxSong;
use crate::sulfur_cube_archetype::SulfurCubeArchetype;
use crate::test_types::{TestEnvironment, TestInstance};
use mcrs_minecraft_biome::parameter_list::MultiNoiseBiomeSourceParameterList;
use mcrs_minecraft_biome_file::{BiomeFile, NetworkBiome};
use mcrs_minecraft_block_predicate::provider::DirectBlockStateProvider;
use mcrs_minecraft_dimension_environment::dimension_type::{
    DimensionTypeFile, NetworkDimensionType,
};
use mcrs_minecraft_dimension_key::registry_keys::DIMENSION;
use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_entity::damage_type::DamageType;
use mcrs_minecraft_entity::variant::{
    CatSoundVariant, CatVariant, ChickenSoundVariant, ChickenVariant, CowSoundVariant, CowVariant,
    FrogVariant, PigSoundVariant, PigVariant, WolfSoundVariant, WolfVariant, ZombieNautilusVariant,
};
use mcrs_minecraft_environment::WorldClock;
use mcrs_minecraft_environment::{NetworkTimeline, Timeline};
use mcrs_minecraft_instrument::InstrumentValue;
use mcrs_minecraft_item::dialog::ResolvedDialog;
use mcrs_minecraft_item::{DispenseBehaviorValue, PaintingVariantValue};
use mcrs_minecraft_registries::{Declaration, DeclarationSources, Stage};
use mcrs_minecraft_sound::BlockSoundSet;
use mcrs_minecraft_trim::{TrimMaterial, TrimPattern};
use mcrs_minecraft_variant_file::variant::{
    CatVariantFile, ChickenVariantFile, CowVariantFile, FrogVariantFile, PigVariantFile,
    WolfVariantFile, ZombieNautilusVariantFile,
};
use mcrs_minecraft_world_preset::dimension::DimensionEntry;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use serde::Deserialize;

use crate::declaration_error::DeclarationError;

macro_rules! spawning_variants {
    ($($file:ident as $value:ident),+ $(,)?) => {
        [$(
            Declaration::data::<$file>()
                .non_empty()
                .synced_via::<$value>()
                .into(),
        )+]
    };
}

fn typed_declarations() -> Vec<Declaration> {
    let mut declarations: Vec<Declaration> = vec![
        Declaration::data::<BiomeFile>()
            .synced_via::<NetworkBiome>()
            .into(),
        Declaration::data::<ChatType>().synced().into(),
        Declaration::data::<TrimPattern>().synced().into(),
        Declaration::data::<TrimMaterial>().synced().into(),
        Declaration::data::<WolfSoundVariant>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<PigSoundVariant>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<CatSoundVariant>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<CowSoundVariant>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<ChickenSoundVariant>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<PaintingVariantValue>()
            .non_empty()
            .synced()
            .into(),
        Declaration::data::<SulfurCubeArchetype>().synced().into(),
        Declaration::data::<DimensionTypeFile>()
            .synced_via::<NetworkDimensionType>()
            .into(),
        Declaration::data::<DamageType>().synced().into(),
        Declaration::data::<BannerPattern>().synced().into(),
        Declaration::data::<EnchantmentFile>().synced().into(),
        Declaration::data::<JukeboxSong>().synced().into(),
        Declaration::data::<InstrumentValue>().synced().into(),
        Declaration::data::<TestEnvironment>().synced().into(),
        Declaration::data::<TestInstance>().synced().into(),
        Declaration::data::<ResolvedDialog>().synced().into(),
        Declaration::data::<WorldClock>().synced().into(),
        Timeline::declaration()
            .synced_via::<NetworkTimeline>()
            .into(),
        Declaration::data::<DecoratedPotPattern>().synced().into(),
        Declaration::data::<BlockTransformer>().synced().into(),
        Declaration::data::<DirectBlockStateProvider>()
            .synced()
            .into(),
        Declaration::data::<BlockSoundSet>().synced().into(),
        Declaration::data::<DispenseBehaviorValue>().synced().into(),
        Declaration::data::<DimensionEntry>().into(),
        Declaration::data::<MultiNoiseBiomeSourceParameterList>().into(),
        Declaration::data::<WorldPreset>().into(),
    ];
    declarations.extend(spawning_variants!(
        WolfVariantFile as WolfVariant,
        PigVariantFile as PigVariant,
        FrogVariantFile as FrogVariant,
        CatVariantFile as CatVariant,
        CowVariantFile as CowVariant,
        ChickenVariantFile as ChickenVariant,
        ZombieNautilusVariantFile as ZombieNautilusVariant,
    ));
    declarations
}

#[derive(Deserialize)]
struct DatapackReport {
    registries: BTreeMap<ResourceLocationBuf, Flags>,
}

#[derive(Deserialize)]
struct Flags {
    elements: bool,
    stable: bool,
}

fn data_registries(
    report: &[u8],
) -> Result<BTreeMap<ResourceLocationBuf, Stage>, DeclarationError> {
    let report: DatapackReport =
        serde_json::from_slice(report).map_err(DeclarationError::Datapack)?;
    Ok(report
        .registries
        .into_iter()
        .filter(|(_, flags)| flags.elements)
        .map(|(key, flags)| {
            let stage = match (flags.stable, key == DIMENSION.location()) {
                (true, _) => Stage::Reloadable,
                (false, true) => Stage::Dimension,
                (false, false) => Stage::World,
            };
            (key, stage)
        })
        .collect())
}

#[derive(Deserialize)]
struct ReportedRegistry<'a> {
    #[serde(borrow, default)]
    entries: BTreeMap<&'a str, ReportedEntry>,
}

#[derive(Deserialize)]
struct ReportedEntry {
    protocol_id: usize,
}

pub fn reported_names(
    report: &[u8],
    registry: ResourceLocation<'_>,
) -> Result<Vec<ResourceLocationBuf>, DeclarationError> {
    let report: BTreeMap<&str, ReportedRegistry<'_>> =
        serde_json::from_slice(report).map_err(DeclarationError::Registries)?;
    names_by_protocol_id(&report, registry)
}

fn names_by_protocol_id(
    report: &BTreeMap<&str, ReportedRegistry<'_>>,
    registry: ResourceLocation<'_>,
) -> Result<Vec<ResourceLocationBuf>, DeclarationError> {
    let reported = report
        .iter()
        .find(|&(&key, _)| registry == key)
        .map(|(_, reported)| reported)
        .ok_or_else(|| DeclarationError::Unreported(registry.to_buf()))?;
    let mut names: Vec<Option<ResourceLocationBuf>> = vec![None; reported.entries.len()];
    for (&name, entry) in &reported.entries {
        let name = ResourceLocationBuf::read(name).map_err(|_| DeclarationError::InvalidName {
            registry: registry.to_buf(),
            name: name.to_owned(),
        })?;
        match names.get_mut(entry.protocol_id) {
            Some(slot @ None) => *slot = Some(name),
            _ => {
                return Err(DeclarationError::ProtocolId {
                    registry: registry.to_buf(),
                    name,
                    protocol_id: entry.protocol_id,
                });
            }
        }
    }
    Ok(names.into_iter().flatten().collect())
}

pub const DATAPACK_REPORT: &str = "mcrs/reports/datapack.json";

pub const REGISTRY_REPORT: &str = "mcrs/reports/registries.json";

#[derive(Clone, Copy)]
pub struct Reports<'a> {
    pub datapack: &'a [u8],
    pub registries: &'a [u8],
}

pub fn declarations(
    reports: Reports<'_>,
    extra: Vec<Declaration>,
) -> Result<Vec<Declaration>, DeclarationError> {
    let reported: BTreeMap<&str, ReportedRegistry<'_>> =
        serde_json::from_slice(reports.registries).map_err(DeclarationError::Registries)?;
    let mut fixed = Vec::new();
    for &(key, names) in mcrs_minecraft_registry_catalog::STATIC_REGISTRIES {
        let names = match names {
            Names::Listed { names, .. } => names.iter().map(|&name| name.into()).collect(),
            Names::Reported => names_by_protocol_id(&reported, key)?,
        };
        fixed.push(Declaration::fixed(key.into(), names));
    }
    for (key, names) in crate::registry_keys::STATIC_REGISTRIES {
        let names = names.iter().map(|&name| name.into()).collect();
        fixed.push(Declaration::fixed((*key).into(), names));
    }
    let stages = data_registries(reports.datapack)?;
    let sources = DeclarationSources {
        typed: typed_declarations(),
        extra,
    };
    Ok(sources.assemble(fixed, stages))
}
