use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::{Bounded, is_default};
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_dimension::{DimensionType, Skybox};
use mcrs_minecraft_dimension_key::registry_keys::DimensionType as DimensionTypeKey;
use mcrs_minecraft_environment_attribute::ModifierMap;
use mcrs_minecraft_environment_key::registry_keys::{Timeline, WorldClock};
use mcrs_minecraft_registries::{IdSet, Named, Refs, Registries, Resolve, Resolved};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_value_provider::{BoundedIntProvider, IntProvider};

const Y_SIZE: i32 = (1 << 12) - 32;
const MAX_Y: i32 = (Y_SIZE >> 1) - 1;
const MIN_Y: i32 = MAX_Y - Y_SIZE + 1;
const MIN_COORDINATE_SCALE: f64 = 1.0e-5_f32 as f64;
const MAX_COORDINATE_SCALE: f64 = 3.0e7;

fn coordinate_scale<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let scale = f64::deserialize(d)?;
    if !(MIN_COORDINATE_SCALE..=MAX_COORDINATE_SCALE).contains(&scale) {
        return Err(D::Error::custom(format!(
            "Value {scale} outside of range [{MIN_COORDINATE_SCALE}:{MAX_COORDINATE_SCALE}]"
        )));
    }
    Ok(scale)
}

macro_rules! bounded_int {
    ($name:ident -> $ty:ty, $min:expr, $max:expr) => {
        fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
            Bounded::<{ $min }, { $max }>::deserialize(d).map(|bounded| bounded.0 as $ty)
        }
    };
}

bounded_int!(min_y -> i32, MIN_Y, MAX_Y);
bounded_int!(height -> u32, 16, Y_SIZE);
bounded_int!(logical_height -> u32, 0, Y_SIZE);
bounded_int!(monster_spawn_block_light_limit -> u32, 0, 15);

fn monster_spawn_light_level<'de, D: Deserializer<'de>>(d: D) -> Result<IntProvider, D::Error> {
    BoundedIntProvider::<0, 15>::deserialize(d).map(|provider| provider.0)
}

#[derive(Debug, Clone, Serialize, Deserialize, Resolve)]
#[serde(
    remote = "Self",
    bound(
        serialize = "M::Set<Block>: Serialize, M::Set<Timeline>: Serialize + Default + PartialEq, \
                     M::Id<WorldClock>: Serialize",
        deserialize = "M::Set<Block>: Deserialize<'de>, M::Set<Timeline>: Deserialize<'de> + Default, \
                       M::Id<WorldClock>: Deserialize<'de>"
    )
)]
pub struct DimensionTypeFile<M: Refs = Resolved> {
    pub has_skylight: bool,
    pub has_ceiling: bool,
    pub has_ender_dragon_fight: bool,
    #[serde(deserialize_with = "coordinate_scale")]
    pub coordinate_scale: f64,
    #[serde(deserialize_with = "min_y")]
    pub min_y: i32,
    #[serde(deserialize_with = "height")]
    pub height: u32,
    #[serde(deserialize_with = "logical_height")]
    pub logical_height: u32,
    pub infiniburn: M::Set<Block>,
    pub ambient_light: f32,
    #[serde(deserialize_with = "monster_spawn_block_light_limit")]
    pub monster_spawn_block_light_limit: u32,
    #[serde(deserialize_with = "monster_spawn_light_level")]
    pub monster_spawn_light_level: IntProvider,
    #[serde(default, skip_serializing_if = "is_default")]
    pub skybox: Skybox,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cardinal_light: CardinalLight,
    #[serde(default, skip_serializing_if = "is_default")]
    pub has_fixed_time: bool,
    #[serde(default, skip_serializing_if = "ModifierMap::is_empty")]
    pub attributes: ModifierMap,
    #[serde(default, skip_serializing_if = "is_default")]
    pub timelines: M::Set<Timeline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_clock: Option<M::Id<WorldClock>>,
}

#[must_use]
pub fn dimension_type_of(
    registries: &Registries,
    id: Id<DimensionTypeKey>,
) -> Option<&DimensionTypeFile> {
    let types = registries.registry::<DimensionTypeFile>()?;
    types.get(Id::checked(id.number(), types.len())?)
}

impl mcrs_minecraft_resource::RegistryValue for DimensionTypeFile {
    type Registry = mcrs_minecraft_dimension_key::registry_keys::DimensionType;
}

impl<'de> Deserialize<'de> for DimensionTypeFile<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let dimension_type = DimensionTypeFile::deserialize(d)?;
        let (min_y, height) = (dimension_type.min_y, dimension_type.height as i32);
        let refused = if min_y + height > MAX_Y + 1 {
            Some(format!(
                "min_y + height cannot be higher than: {}",
                MAX_Y + 1
            ))
        } else if dimension_type.logical_height > dimension_type.height {
            Some("logical_height cannot be higher than height".to_owned())
        } else if height % 16 != 0 {
            Some("height has to be multiple of 16".to_owned())
        } else if min_y % 16 != 0 {
            Some("min_y has to be a multiple of 16".to_owned())
        } else {
            None
        };
        match refused {
            Some(reason) => Err(D::Error::custom(reason)),
            None => Ok(dimension_type),
        }
    }
}

impl Serialize for DimensionTypeFile<Named> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        DimensionTypeFile::serialize(self, s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DimensionTypeEnvironment {
    pub attributes: ModifierMap,
    pub timelines: IdSet<Timeline>,
    pub default_clock: Option<Id<WorldClock>>,
}

impl DimensionTypeFile {
    pub fn split(&self) -> (DimensionType, DimensionTypeEnvironment) {
        let dimension_type = DimensionType {
            has_skylight: self.has_skylight,
            has_ceiling: self.has_ceiling,
            has_ender_dragon_fight: self.has_ender_dragon_fight,
            coordinate_scale: self.coordinate_scale,
            min_y: self.min_y,
            height: self.height,
            logical_height: self.logical_height,
            infiniburn: self.infiniburn.clone(),
            ambient_light: self.ambient_light,
            monster_spawn_block_light_limit: self.monster_spawn_block_light_limit,
            monster_spawn_light_level: self.monster_spawn_light_level.clone(),
            skybox: self.skybox,
            cardinal_light: self.cardinal_light,
            has_fixed_time: self.has_fixed_time,
        };
        let environment = DimensionTypeEnvironment {
            attributes: self.attributes.clone(),
            timelines: self.timelines.clone(),
            default_clock: self.default_clock,
        };
        (dimension_type, environment)
    }

    pub fn join(
        (dimension_type, environment): (&DimensionType, &DimensionTypeEnvironment),
    ) -> Self {
        DimensionTypeFile {
            has_skylight: dimension_type.has_skylight,
            has_ceiling: dimension_type.has_ceiling,
            has_ender_dragon_fight: dimension_type.has_ender_dragon_fight,
            coordinate_scale: dimension_type.coordinate_scale,
            min_y: dimension_type.min_y,
            height: dimension_type.height,
            logical_height: dimension_type.logical_height,
            infiniburn: dimension_type.infiniburn.clone(),
            ambient_light: dimension_type.ambient_light,
            monster_spawn_block_light_limit: dimension_type.monster_spawn_block_light_limit,
            monster_spawn_light_level: dimension_type.monster_spawn_light_level.clone(),
            skybox: dimension_type.skybox,
            cardinal_light: dimension_type.cardinal_light,
            has_fixed_time: dimension_type.has_fixed_time,
            attributes: environment.attributes.clone(),
            timelines: environment.timelines.clone(),
            default_clock: environment.default_clock,
        }
    }
}

impl<M: Refs> DimensionTypeFile<M> {
    pub fn synced(mut self) -> Self {
        self.attributes = self.attributes.filter_syncable();
        self
    }
}

#[derive(Debug, Clone, Resolve)]
pub struct NetworkDimensionType<M: Refs = Resolved>(DimensionTypeFile<M>);

impl Serialize for NetworkDimensionType<Named> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for NetworkDimensionType<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        DimensionTypeFile::<Named>::deserialize(d).map(|file| NetworkDimensionType(file.synced()))
    }
}

impl From<NetworkDimensionType> for DimensionTypeFile {
    fn from(dimension_type: NetworkDimensionType) -> Self {
        dimension_type.0
    }
}

impl From<&DimensionTypeFile> for NetworkDimensionType {
    fn from(file: &DimensionTypeFile) -> Self {
        NetworkDimensionType(file.clone().synced())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_environment_attribute::info;
    use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
    use mcrs_minecraft_worldgen_fixtures::{packs, vanilla_file, vanilla_files};
    use serde_json::Value;

    fn read(name: &str) -> DimensionTypeFile<Named> {
        let path = format!("dimension_type/{name}");
        let bytes = if vanilla_files("dimension_type", ".json").contains(&path) {
            vanilla_file(&path)
        } else {
            packs()
                .into_iter()
                .find_map(|root| std::fs::read(root.join("minecraft").join(&path)).ok())
                .unwrap()
        };
        serde_json::from_slice(&bytes).unwrap()
    }

    #[test]
    fn the_network_dimension_type_is_the_games() {
        let sent = |name: &str| serde_json::to_value(read(name).synced()).unwrap();

        let overworld = sent("overworld.json");
        assert!(overworld.get("skybox").is_none(), "{overworld}");
        assert!(overworld.get("cardinal_light").is_none(), "{overworld}");
        assert_eq!(overworld["infiniburn"], "#minecraft:infiniburn_overworld");
        assert_eq!(overworld["timelines"], "#minecraft:in_overworld");
        assert_eq!(overworld["default_clock"], "minecraft:overworld");
        let attributes = overworld["attributes"].as_object().unwrap();
        assert!(!attributes.is_empty());
        for id in attributes.keys() {
            assert!(
                EnvironmentAttribute::read(id).is_some_and(|attribute| info(attribute).syncable),
                "{id} is not syncable"
            );
        }
        assert!(
            !attributes.contains_key("minecraft:gameplay/bed_rule"),
            "{overworld}"
        );

        let nether = sent("the_nether.json");
        assert_eq!(nether["skybox"], "none");
        assert_eq!(nether["cardinal_light"], "nether");
        assert!(nether.get("default_clock").is_none(), "{nether}");
    }

    #[test]
    fn every_dimension_type_round_trips() {
        let mut count = 0;
        let vanilla = vanilla_files("dimension_type", ".json")
            .into_iter()
            .map(|path| (vanilla_file(&path), path));
        let local = packs()
            .into_iter()
            .filter_map(|root| std::fs::read_dir(root.join("minecraft/dimension_type")).ok())
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .map(|path| (std::fs::read(&path).unwrap(), path.display().to_string()));
        for (bytes, path) in vanilla.chain(local) {
            let raw: Value = serde_json::from_slice(&bytes).unwrap();
            let parsed: DimensionTypeFile<Named> =
                serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));

            let written = mcrs_minecraft_worldgen_fixtures::reencode(&parsed);
            assert_eq!(written, raw, "{path} must round-trip unchanged");
            count += 1;
        }
        assert_eq!(count, 5);
    }
}
