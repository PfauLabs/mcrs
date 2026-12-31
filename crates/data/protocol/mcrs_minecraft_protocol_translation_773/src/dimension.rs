use alloc::string::ToString;

use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_dimension::{Effects773, Skybox, natural_773, vanilla_flags_773};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::cloud_height_773;
use mcrs_minecraft_protocol::nbt::{NbtTag, TagRef};
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::climate::{ATTRIBUTES, Layers, SKYBOX};

const HAS_FIXED_TIME: &str = "has_fixed_time";
const CARDINAL_LIGHT: &str = "cardinal_light";
const TIMELINES: &str = "timelines";
const REMOVED_FIELDS: [&str; 5] = [
    HAS_FIXED_TIME,
    SKYBOX,
    CARDINAL_LIGHT,
    ATTRIBUTES,
    TIMELINES,
];

pub(crate) const READ: [EnvironmentAttribute; 6] = [
    EnvironmentAttribute::GameplayWaterEvaporates,
    EnvironmentAttribute::GameplayBedRule,
    EnvironmentAttribute::GameplayRespawnAnchorWorks,
    EnvironmentAttribute::GameplayPiglinsZombify,
    EnvironmentAttribute::GameplayCanStartRaid,
    EnvironmentAttribute::VisualCloudHeight,
];

pub(crate) fn down(key: &str, body: &mut NbtTag) -> Result<u64, TranslateError> {
    let NbtTag::Compound(root) = body else {
        return Ok(0);
    };
    let attributes = root.remove(ATTRIBUTES);
    let layers = Layers {
        dimension: attributes.as_ref().and_then(|tag| tag.view().as_compound()),
        biome: None,
    };
    let skybox = match root.get_str(SKYBOX) {
        Some(name) => Skybox::from_name(&name).ok_or(TranslateError::Unsupported)?,
        None => Skybox::Overworld,
    };
    let cardinal_light = match root.get_str(CARDINAL_LIGHT) {
        Some(name) => CardinalLight::from_name(&name).ok_or(TranslateError::Unsupported)?,
        None => CardinalLight::Default,
    };
    let fixed_time = matches!(root.get(HAS_FIXED_TIME), Some(TagRef::Byte(fixed)) if fixed != 0);
    let effects = Effects773::of(skybox, cardinal_light);
    let vanilla = vanilla_flags_773(key);
    let bed_rule = layers.bed_rule()?;
    let bed_works = match (
        layers.listed(EnvironmentAttribute::GameplayBedRule),
        vanilla,
    ) {
        (false, Some(row)) => row.bed_works,
        _ => !bed_rule.is_some_and(|rule| rule.explodes),
    };
    let respawn_anchor = layers.boolean(EnvironmentAttribute::GameplayRespawnAnchorWorks)?;
    let respawn_anchor_works = match (
        layers.listed(EnvironmentAttribute::GameplayRespawnAnchorWorks),
        vanilla,
    ) {
        (false, Some(row)) => row.respawn_anchor_works,
        _ => respawn_anchor,
    };
    let can_start_raid = layers.boolean(EnvironmentAttribute::GameplayCanStartRaid)?;
    let has_raids = match (
        layers.listed(EnvironmentAttribute::GameplayCanStartRaid),
        vanilla,
    ) {
        (false, Some(row)) => row.has_raids,
        _ => can_start_raid,
    };
    let ultrawarm = layers.boolean(EnvironmentAttribute::GameplayWaterEvaporates)?;
    let piglin_safe = !layers.boolean(EnvironmentAttribute::GameplayPiglinsZombify)?;
    let cloud_height = cloud_height_773(layers.float(EnvironmentAttribute::VisualCloudHeight)?);
    let pruned = layers.dimension.map_or(0, |map| {
        map.iter()
            .filter(|(attribute, _)| !read(&attribute.as_str()))
            .count()
    });
    root.retain(|name, _| !REMOVED_FIELDS.contains(&name));
    if fixed_time {
        root.insert("fixed_time", effects.fixed_time());
    }
    root.insert("ultrawarm", ultrawarm);
    root.insert("natural", natural_773(skybox));
    root.insert("bed_works", bed_works);
    root.insert("respawn_anchor_works", respawn_anchor_works);
    root.insert("piglin_safe", piglin_safe);
    root.insert("has_raids", has_raids);
    root.insert("effects", effects.location().to_string());
    if skybox == Skybox::Overworld {
        root.insert("cloud_height", cloud_height);
    }
    Ok(u64::try_from(pruned).unwrap_or(u64::MAX))
}

fn read(attribute: &str) -> bool {
    EnvironmentAttribute::read(attribute).is_some_and(|attribute| {
        READ.contains(&attribute) || crate::biome::READ.contains(&attribute)
    })
}
