use mcrs_minecraft_registries::{IdSet, Namer, Resolver};
use mcrs_minecraft_resource::{
    Registered, RegistryKey, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, TagKeyBuf,
};
use mcrs_minecraft_resource_id::{Id, TagId};
use serde::Deserialize;
use std::any::TypeId;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::sync::LazyLock;

struct SampleRegistry {
    key: ResourceLocation<'static>,
    names: Vec<ResourceLocationBuf>,
    tags: Vec<(ResourceLocationBuf, Vec<u16>)>,
}

#[derive(Default)]
pub struct SampleRegistries(HashMap<TypeId, SampleRegistry>);

impl SampleRegistries {
    fn with<R: 'static>(
        mut self,
        key: RegistryKey<R>,
        names: Vec<ResourceLocationBuf>,
        tags: &[(&str, &[&str])],
    ) -> Self {
        let number = |member: &str| {
            names
                .iter()
                .position(|name| name.as_str() == format!("minecraft:{member}"))
                .and_then(|at| u16::try_from(at).ok())
                .unwrap_or_else(|| panic!("the sample {key} tags name {member}"))
        };
        let tags = tags
            .iter()
            .map(|(tag, members)| {
                let name = ResourceLocationBuf::minecraft(tag)
                    .unwrap_or_else(|error| panic!("the sample tag {tag}: {error}"));
                (name, members.iter().map(|member| number(member)).collect())
            })
            .collect();
        let registry = SampleRegistry {
            key: key.location(),
            names,
            tags,
        };
        self.0.insert(TypeId::of::<R>(), registry);
        self
    }

    fn registry<R: 'static>(&self) -> Result<&SampleRegistry, String> {
        self.0
            .get(&TypeId::of::<R>())
            .ok_or_else(|| format!("the samples hold no {}", std::any::type_name::<R>()))
    }

    fn registry_in(&self, registry: ResourceLocation<'_>) -> Option<&SampleRegistry> {
        self.0.values().find(|entry| entry.key == registry)
    }
}

impl Resolver for SampleRegistries {
    fn id<R: Registered>(
        &self,
        key: &ResourceKeyBuf<R>,
    ) -> Result<Id<R>, mcrs_minecraft_registries::ResolveError> {
        let registry = self.registry::<R>()?;
        registry
            .names
            .iter()
            .position(|name| name == key.location())
            .and_then(|at| Id::checked(u16::try_from(at).ok()?, registry.names.len()))
            .ok_or_else(|| format!("the samples hold no {}", key.location()).into())
    }

    fn tag<R: Registered>(
        &self,
        tag: &TagKeyBuf<R>,
    ) -> Result<TagId<R>, mcrs_minecraft_registries::ResolveError> {
        let registry = self.registry::<R>()?;
        registry
            .tags
            .iter()
            .position(|(name, _)| name.as_str() == tag.as_str())
            .and_then(|at| TagId::checked(u16::try_from(at).ok()?, registry.tags.len()))
            .ok_or_else(|| format!("the samples hold no tag #{}", tag.location()).into())
    }

    fn number_in(&self, registry: ResourceLocation<'_>, name: ResourceLocation<'_>) -> Option<u16> {
        let at = self
            .registry_in(registry)?
            .names
            .iter()
            .position(|entry| *entry == name)?;
        u16::try_from(at).ok()
    }

    fn tag_number_in(
        &self,
        registry: ResourceLocation<'_>,
        name: ResourceLocation<'_>,
    ) -> Option<u16> {
        let at = self
            .registry_in(registry)?
            .tags
            .iter()
            .position(|(entry, _)| *entry == name)?;
        u16::try_from(at).ok()
    }
}

impl Namer for SampleRegistries {
    fn name<R: Registered>(&self, id: Id<R>) -> Option<&ResourceLocationBuf> {
        self.registry::<R>().ok()?.names.get(id.index())
    }

    fn tag_name<R: Registered>(&self, tag: TagId<R>) -> Option<&ResourceLocationBuf> {
        let (name, _) = self.registry::<R>().ok()?.tags.get(tag.index())?;
        Some(name)
    }

    fn name_in(&self, registry: ResourceLocation<'_>, number: u16) -> Option<ResourceLocation<'_>> {
        self.registry_in(registry)?
            .names
            .get(usize::from(number))
            .map(ResourceLocationBuf::as_location)
    }

    fn tag_name_in(
        &self,
        registry: ResourceLocation<'_>,
        number: u16,
    ) -> Option<ResourceLocation<'_>> {
        let (name, _) = self.registry_in(registry)?.tags.get(usize::from(number))?;
        Some(name.as_location())
    }
}

macro_rules! sample_numbering {
    ($entries:path; $($name:literal),+) => {
        $entries.iter().map(|&name| name.into()).collect::<Vec<ResourceLocationBuf>>()
    };
    (; $($name:literal),+) => {
        vec![$(ResourceLocationBuf::minecraft($name).unwrap()),+]
    };
}

macro_rules! sample_registries_table {
    ($($key:expr => $path:literal $(numbered $entries:path)? [$($name:literal),+] [$(($tag:literal => [$($member:literal),*])),*];)*) => {
        pub const SAMPLE_NAMES: &[(&str, &[&str])] = &[$(($path, &[$($name),+])),*];

        fn build_listed_registries(registries: SampleRegistries) -> SampleRegistries {
            $(
                let tags: &[(&str, &[&str])] = &[$(($tag, &[$($member),*])),*];
                let names = sample_numbering!($($entries)?; $($name),+);
                let registries = registries.with($key, names, tags);
            )*
            registries
        }
    };
}

sample_registries_table! {
    mcrs_minecraft_item_key::registry_keys::ITEM => "item" numbered mcrs_minecraft_item_key::item_keys::Item::ENTRIES ["air", "stone", "diamond_sword", "apple", "bundle", "diamond"]
        [("planks" => ["stone"]), ("swords" => ["diamond_sword"])];
    mcrs_minecraft_mob_effect_key::registry_keys::MOB_EFFECT => "mob_effect" numbered mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect::ENTRIES ["speed", "slowness", "haste"] [];
    mcrs_minecraft_enchantment_key::registry_keys::ENCHANTMENT => "enchantment" ["sharpness", "unbreaking"] [];
    mcrs_minecraft_entity_data_key::registry_keys::DAMAGE_TYPE => "damage_type" ["in_fire", "lava"]
        [("is_fire" => ["in_fire", "lava"]), ("bypasses_shield" => ["lava"])];
    mcrs_minecraft_block_key::registry_keys::BLOCK => "block" ["stone", "dirt"]
        [("mineable/pickaxe" => ["stone"]), ("logs" => ["dirt"])];
    mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE => "entity_type" ["zombie", "pig", "skeleton", "player"]
        [("skeletons" => ["skeleton"])];
    mcrs_minecraft_block_key::registry_keys::BLOCK_ENTITY_TYPE => "block_entity_type" ["chest", "sign"] [];
    mcrs_minecraft_potion::registry_keys::POTION => "potion" numbered mcrs_minecraft_potion::potion_keys::Potion::ENTRIES ["water", "swiftness", "healing"] [];
    mcrs_minecraft_attribute_key::registry_keys::ATTRIBUTE => "attribute"
        numbered mcrs_minecraft_attribute_key::attribute_keys::Attribute::ENTRIES ["armor", "attack_damage"] [];
    mcrs_minecraft_banner_pattern::registry_keys::BANNER_PATTERN => "banner_pattern" ["globe", "creeper"]
        [("pattern_item/globe" => ["globe"])];
    mcrs_minecraft_block_key::registry_keys::BLOCK_TRANSFORMER => "block_transformer" ["axe", "shovel"] [];
    mcrs_minecraft_entity_data_key::registry_keys::VILLAGER_TYPE => "villager_type" ["plains", "desert"] [];
    mcrs_minecraft_entity_data_key::registry_keys::WOLF_VARIANT => "wolf_variant" ["pale", "ashen"] [];
    mcrs_minecraft_entity_data_key::registry_keys::WOLF_SOUND_VARIANT => "wolf_sound_variant" ["classic", "big"] [];
    mcrs_minecraft_entity_data_key::registry_keys::PIG_VARIANT => "pig_variant" ["temperate", "cold"] [];
    mcrs_minecraft_entity_data_key::registry_keys::PIG_SOUND_VARIANT => "pig_sound_variant" ["classic", "mini"] [];
    mcrs_minecraft_entity_data_key::registry_keys::COW_VARIANT => "cow_variant" ["temperate", "warm"] [];
    mcrs_minecraft_entity_data_key::registry_keys::COW_SOUND_VARIANT => "cow_sound_variant" ["classic", "moody"] [];
    mcrs_minecraft_entity_data_key::registry_keys::CHICKEN_VARIANT => "chicken_variant" ["temperate", "cold"] [];
    mcrs_minecraft_entity_data_key::registry_keys::CHICKEN_SOUND_VARIANT => "chicken_sound_variant" ["classic", "picky"] [];
    mcrs_minecraft_entity_data_key::registry_keys::ZOMBIE_NAUTILUS_VARIANT => "zombie_nautilus_variant" ["temperate", "warm"] [];
    mcrs_minecraft_entity_data_key::registry_keys::FROG_VARIANT => "frog_variant" ["temperate", "warm"] [];
    mcrs_minecraft_entity_data_key::registry_keys::CAT_VARIANT => "cat_variant" ["tabby", "jellie"] [];
    mcrs_minecraft_entity_data_key::registry_keys::CAT_SOUND_VARIANT => "cat_sound_variant" ["classic", "royal"] [];
    mcrs_minecraft_decorated_pot_pattern_key::registry_keys::DECORATED_POT_PATTERN => "decorated_pot_pattern" ["angler", "skull"] [];
    mcrs_minecraft_item_component_key::registry_keys::TRIM_MATERIAL => "trim_material" ["amethyst", "gold"] [];
    mcrs_minecraft_item_component_key::registry_keys::TRIM_PATTERN => "trim_pattern" ["coast", "sentry", "vex"] [];
    mcrs_minecraft_item_component_key::registry_keys::INSTRUMENT => "instrument" ["ponder_goat_horn"] [];
    mcrs_minecraft_item_component_key::registry_keys::JUKEBOX_SONG => "jukebox_song" ["pigstep", "cat"] [];
    mcrs_minecraft_item_component_key::registry_keys::PAINTING_VARIANT => "painting_variant" ["kebab"] [];
}

fn build_sample_registries() -> SampleRegistries {
    build_listed_registries(SampleRegistries::default()).with(
        mcrs_minecraft_sound_key::registry_keys::SOUND_EVENT,
        reported_sound_events(),
        &[],
    )
}

#[derive(Deserialize)]
struct RegistryReport {
    #[serde(rename = "minecraft:sound_event")]
    sound_event: ReportedRegistry,
}

#[derive(Deserialize)]
struct ReportedRegistry {
    entries: BTreeMap<ResourceLocationBuf, ReportedEntry>,
}

#[derive(Deserialize)]
struct ReportedEntry {
    protocol_id: u16,
}

fn reported_sound_events() -> Vec<ResourceLocationBuf> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../assets/mcrs/reports/registries.json"
    );
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let report: RegistryReport =
        serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut names: Vec<(u16, ResourceLocationBuf)> = (report.sound_event.entries.into_iter())
        .map(|(name, entry)| (entry.protocol_id, name))
        .collect();
    names.sort();
    names.into_iter().map(|(_, name)| name).collect()
}

pub fn sample_registries() -> &'static SampleRegistries {
    static SET: LazyLock<SampleRegistries> = LazyLock::new(build_sample_registries);
    &SET
}

fn sample_key<R>(path: &str) -> ResourceKeyBuf<R> {
    ResourceKeyBuf::from_location(
        ResourceLocationBuf::minecraft(path)
            .unwrap_or_else(|error| panic!("the sample name {path}: {error}")),
    )
}

pub fn entry<R: Registered>(path: &str) -> Id<R> {
    sample_registries()
        .id(&sample_key(path))
        .unwrap_or_else(|error| panic!("{error}"))
}

pub fn tag_set<R: Registered>(path: &str) -> IdSet<R> {
    sample_registries()
        .tag(&TagKeyBuf::from_location(
            sample_key::<R>(path).location().clone(),
        ))
        .map_or_else(|error| panic!("{error}"), IdSet::Tag)
}

pub fn one_set<R: Registered>(path: &str) -> IdSet<R> {
    list_set(&[path])
}

pub fn list_set<R: Registered>(paths: &[&str]) -> IdSet<R> {
    IdSet::List(paths.iter().map(|path| entry(path)).collect())
}
