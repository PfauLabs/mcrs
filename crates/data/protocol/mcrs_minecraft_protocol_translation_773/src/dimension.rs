use alloc::string::ToString;

use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_dimension::{Effects773, Skybox, natural_773, vanilla_flags_773};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::cloud_height_773;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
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
    let layers = Layers {
        dimension: root.get_compound(ATTRIBUTES),
        biome: None,
    };
    let skybox = match root.get_string(SKYBOX) {
        Some(name) => Skybox::from_name(name).ok_or(TranslateError::Unsupported)?,
        None => Skybox::Overworld,
    };
    let cardinal_light = match root.get_string(CARDINAL_LIGHT) {
        Some(name) => CardinalLight::from_name(name).ok_or(TranslateError::Unsupported)?,
        None => CardinalLight::Default,
    };
    let fixed_time = root
        .get_byte(HAS_FIXED_TIME)
        .is_some_and(|fixed| fixed != 0);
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
        map.child_tags
            .iter()
            .filter(|(attribute, _)| !read(attribute))
            .count()
    });
    root.child_tags
        .retain(|(name, _)| !REMOVED_FIELDS.contains(&name.as_str()));
    if fixed_time {
        root.put_long("fixed_time", effects.fixed_time());
    }
    root.put_bool("ultrawarm", ultrawarm);
    root.put_bool("natural", natural_773(skybox));
    root.put_bool("bed_works", bed_works);
    root.put_bool("respawn_anchor_works", respawn_anchor_works);
    root.put_bool("piglin_safe", piglin_safe);
    root.put_bool("has_raids", has_raids);
    root.put_string("effects", effects.location().to_string());
    if skybox == Skybox::Overworld {
        root.put_int("cloud_height", cloud_height);
    }
    Ok(u64::try_from(pruned).unwrap_or(u64::MAX))
}

fn read(attribute: &str) -> bool {
    EnvironmentAttribute::read(attribute).is_some_and(|attribute| {
        READ.contains(&attribute) || crate::biome::READ.contains(&attribute)
    })
}
