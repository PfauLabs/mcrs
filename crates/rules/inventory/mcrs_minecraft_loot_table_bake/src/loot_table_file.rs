use mcrs_minecraft_dispatch::{BufferedFields, BufferedValue};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::slot_source_type_keys::SlotSourceType;
use mcrs_minecraft_loot_condition_bake::{
    ConditionFile, FloatProviderFile, IntProviderFile, KeyedFile, SetFile,
};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Deserializer};

use crate::element_file::ElementFile;
use crate::list_operation::{self, ListOperation, StandaloneList};
use crate::modifier_parts::{
    AttributeFile, BonusFormula, ColorFile, ContentsComponent, ContextTarget, CopyOperationFile,
    CopySource, EntityTarget, FireworkShape, Generation, KeyedFlags, LimitFile, NameTarget,
    NbtSourceFile, StewEffectFile,
};
use crate::shaped_value::{
    BookTitleFile, CustomDataFile, ExplosionFile, WritablePageFile, WrittenPageFile,
};

#[derive(Debug, Clone, Deserialize)]
pub struct LootTableFile {
    #[serde(rename = "type", default = "generic")]
    pub key_set: ContextKeySet,
    #[serde(default)]
    pub pools: Vec<PoolFile>,
    pub modifier: Option<ModifierFile>,
    pub random_sequence: Option<ResourceLocationBuf>,
}

impl mcrs_minecraft_resource::RegistryValue for LootTableFile {
    type Registry = mcrs_minecraft_loot::registry_keys::LootTable;
}

mcrs_minecraft_registries::resolve_as_is!(LootTableFile);

impl mcrs_minecraft_resource::RegistryValue for ModifierFile {
    type Registry = mcrs_minecraft_loot::registry_keys::NamedItemModifier;
}

mcrs_minecraft_registries::resolve_as_is!(ModifierFile);

#[derive(Debug, Clone, Deserialize)]
pub struct PoolFile {
    pub condition: Option<ConditionFile>,
    pub modifier: Option<ModifierFile>,
    pub rolls: IntProviderFile,
    pub bonus_rolls: Option<FloatProviderFile>,
    #[serde(default)]
    pub entries: Vec<EntryFile>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(remote = "Self")]
pub struct EntryFile {
    pub condition: Option<ConditionFile>,
    pub modifier: Option<ModifierFile>,
    #[serde(default = "one")]
    pub weight: i32,
    #[serde(default)]
    pub quality: i32,
    #[serde(flatten)]
    pub kind: EntryKind,
}

impl<'de> Deserialize<'de> for EntryFile {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::deserialize(BufferedFields::deserialize(d)?.into_deserializer())
    }
}

fn generic() -> ContextKeySet {
    ContextKeySet::Generic
}

fn one() -> i32 {
    1
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum EntryKind {
    #[serde(rename = "minecraft:item", alias = "item")]
    Item { name: ResourceLocationBuf },
    #[serde(rename = "minecraft:tag", alias = "tag")]
    Tag {
        items: SetFile<ResourceLocationBuf>,
        #[serde(default)]
        expand: bool,
    },
    #[serde(rename = "minecraft:loot_table", alias = "loot_table")]
    LootTable {
        value: SetFile<ElementFile<LootTableFile>>,
        #[serde(default)]
        expand: bool,
    },
    #[serde(rename = "minecraft:dynamic", alias = "dynamic")]
    Dynamic { name: ResourceLocationBuf },
    #[serde(rename = "minecraft:empty", alias = "empty")]
    Empty,
    #[serde(rename = "minecraft:slots", alias = "slots")]
    Slots { slot_source: SlotSourceFile },
    #[serde(rename = "minecraft:alternatives", alias = "alternatives")]
    Alternatives {
        #[serde(default)]
        children: Vec<EntryFile>,
    },
    #[serde(rename = "minecraft:sequence", alias = "sequence")]
    Sequence {
        #[serde(default)]
        children: Vec<EntryFile>,
    },
    #[serde(rename = "minecraft:group", alias = "group")]
    Group {
        #[serde(default)]
        children: Vec<EntryFile>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SlotSourceFile {
    Key(ResourceLocationBuf),
    Group(Vec<SlotSourceFile>),
    Typed {
        #[serde(rename = "type")]
        kind: SlotSourceType,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct ModifierFile(pub SetFile<ElementFile<ModifierObject>>);

#[derive(Debug, Clone, Deserialize)]
#[serde(remote = "Self")]
pub struct ModifierObject {
    pub condition: Option<ConditionFile>,
    #[serde(flatten)]
    pub kind: ModifierKind,
}

impl<'de> Deserialize<'de> for ModifierObject {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::deserialize(BufferedFields::deserialize(d)?.into_deserializer())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum ModifierKind {
    #[serde(rename = "minecraft:set_count", alias = "set_count")]
    SetCount {
        count: IntProviderFile,
        #[serde(default)]
        add: bool,
    },
    #[serde(rename = "minecraft:set_item", alias = "set_item")]
    SetItem { item: ResourceLocationBuf },
    #[serde(
        rename = "minecraft:enchant_with_levels",
        alias = "enchant_with_levels"
    )]
    EnchantWithLevels {
        levels: IntProviderFile,
        options: Option<SetFile<ResourceLocationBuf>>,
        #[serde(default)]
        include_additional_cost_component: bool,
    },
    #[serde(rename = "minecraft:enchant_randomly", alias = "enchant_randomly")]
    EnchantRandomly {
        options: Option<SetFile<ResourceLocationBuf>>,
        #[serde(default = "yes")]
        only_compatible: bool,
        #[serde(default)]
        include_additional_cost_component: bool,
    },
    #[serde(rename = "minecraft:set_enchantments", alias = "set_enchantments")]
    SetEnchantments {
        #[serde(default)]
        enchantments: KeyedFile<ResourceLocationBuf, IntProviderFile>,
        #[serde(default)]
        add: bool,
    },
    #[serde(rename = "minecraft:set_custom_data", alias = "set_custom_data")]
    SetCustomData { tag: CustomDataFile },
    #[serde(rename = "minecraft:set_components", alias = "set_components")]
    SetComponents { components: NbtCompound },
    #[serde(rename = "minecraft:furnace_smelt", alias = "furnace_smelt")]
    FurnaceSmelt {
        #[serde(default = "yes")]
        use_input_count: bool,
    },
    #[serde(
        rename = "minecraft:enchanted_count_increase",
        alias = "enchanted_count_increase"
    )]
    EnchantedCountIncrease {
        enchantment: ResourceLocationBuf,
        count: FloatProviderFile,
        #[serde(default)]
        limit: i32,
    },
    #[serde(rename = "minecraft:set_damage", alias = "set_damage")]
    SetDamage {
        damage: FloatProviderFile,
        #[serde(default)]
        add: bool,
    },
    #[serde(rename = "minecraft:set_attributes", alias = "set_attributes")]
    SetAttributes {
        modifiers: Vec<AttributeFile>,
        #[serde(default = "yes")]
        replace: bool,
    },
    #[serde(rename = "minecraft:set_name", alias = "set_name")]
    SetName {
        name: Option<Text<Named>>,
        entity: Option<EntityTarget>,
        #[serde(default)]
        target: NameTarget,
    },
    #[serde(rename = "minecraft:exploration_map", alias = "exploration_map")]
    ExplorationMap {
        destination: SetFile<ResourceLocationBuf>,
        decoration: Option<ResourceLocationBuf>,
        #[serde(default = "two")]
        zoom: u8,
        #[serde(default = "fifty")]
        search_radius: i32,
        #[serde(default = "yes")]
        skip_existing_chunks: bool,
    },
    #[serde(rename = "minecraft:set_stew_effect", alias = "set_stew_effect")]
    SetStewEffect {
        #[serde(default)]
        effects: Vec<StewEffectFile>,
    },
    #[serde(rename = "minecraft:copy_name", alias = "copy_name")]
    CopyName { source: ContextTarget },
    #[serde(rename = "minecraft:set_contents", alias = "set_contents")]
    SetContents {
        component: ContentsComponent,
        entries: Vec<EntryFile>,
    },
    #[serde(rename = "minecraft:modify_contents", alias = "modify_contents")]
    ModifyContents {
        component: ContentsComponent,
        modifier: Box<ModifierFile>,
    },
    #[serde(rename = "minecraft:filtered", alias = "filtered")]
    Filtered {
        item_filter: BufferedValue,
        on_pass: Option<Box<ModifierFile>>,
        on_fail: Option<Box<ModifierFile>>,
    },
    #[serde(rename = "minecraft:limit_count", alias = "limit_count")]
    LimitCount { limit: LimitFile },
    #[serde(rename = "minecraft:apply_bonus", alias = "apply_bonus")]
    ApplyBonus {
        enchantment: ResourceLocationBuf,
        #[serde(flatten)]
        formula: BonusFormula,
    },
    #[serde(rename = "minecraft:set_loot_table", alias = "set_loot_table")]
    SetLootTable {
        loot_table_id: ResourceLocationBuf,
        #[serde(default)]
        seed: i64,
    },
    #[serde(rename = "minecraft:explosion_decay", alias = "explosion_decay")]
    ExplosionDecay,
    #[serde(rename = "minecraft:discard", alias = "discard")]
    Discard,
    #[serde(rename = "minecraft:set_lore", alias = "set_lore")]
    SetLore {
        #[serde(deserialize_with = "list_operation::at_most::<_, _, 256>")]
        lore: Vec<Text<Named>>,
        entity: Option<EntityTarget>,
        #[serde(flatten)]
        operation: ListOperation,
    },
    #[serde(rename = "minecraft:fill_player_head", alias = "fill_player_head")]
    FillPlayerHead { entity: EntityTarget },
    #[serde(rename = "minecraft:copy_custom_data", alias = "copy_custom_data")]
    CopyCustomData {
        source: NbtSourceFile,
        ops: Vec<CopyOperationFile>,
    },
    #[serde(rename = "minecraft:copy_state", alias = "copy_state")]
    CopyState {
        block: ResourceLocationBuf,
        properties: Vec<String>,
    },
    #[serde(rename = "minecraft:set_banner_pattern", alias = "set_banner_pattern")]
    SetBannerPattern { patterns: NbtTag, append: bool },
    #[serde(rename = "minecraft:set_potion", alias = "set_potion")]
    SetPotion { id: ResourceLocationBuf },
    #[serde(rename = "minecraft:set_random_dyes", alias = "set_random_dyes")]
    SetRandomDyes { number_of_dyes: IntProviderFile },
    #[serde(rename = "minecraft:set_random_potion", alias = "set_random_potion")]
    SetRandomPotion {
        options: Option<SetFile<ResourceLocationBuf>>,
    },
    #[serde(rename = "minecraft:set_instrument", alias = "set_instrument")]
    SetInstrument {
        options: SetFile<ResourceLocationBuf>,
    },
    #[serde(rename = "minecraft:sequence", alias = "sequence")]
    Sequence { functions: ModifierFile },
    #[serde(rename = "minecraft:copy_components", alias = "copy_components")]
    CopyComponents {
        source: CopySource,
        include: Option<Vec<ResourceLocationBuf>>,
        exclude: Option<Vec<ResourceLocationBuf>>,
    },
    #[serde(rename = "minecraft:set_fireworks", alias = "set_fireworks")]
    SetFireworks {
        flight_duration: Option<u8>,
        explosions: Option<StandaloneList<ExplosionFile, 256>>,
    },
    #[serde(
        rename = "minecraft:set_firework_explosion",
        alias = "set_firework_explosion"
    )]
    SetFireworkExplosion {
        shape: Option<FireworkShape>,
        colors: Option<Vec<i32>>,
        fade_colors: Option<Vec<i32>>,
        trail: Option<bool>,
        twinkle: Option<bool>,
    },
    #[serde(rename = "minecraft:set_book_cover", alias = "set_book_cover")]
    SetBookCover {
        title: Option<BookTitleFile>,
        author: Option<String>,
        generation: Option<Generation>,
    },
    #[serde(
        rename = "minecraft:set_written_book_pages",
        alias = "set_written_book_pages"
    )]
    SetWrittenBookPages {
        pages: Vec<WrittenPageFile>,
        #[serde(flatten)]
        operation: ListOperation,
    },
    #[serde(
        rename = "minecraft:set_writable_book_pages",
        alias = "set_writable_book_pages"
    )]
    SetWritableBookPages {
        #[serde(deserialize_with = "list_operation::at_most::<_, _, 100>")]
        pages: Vec<WritablePageFile>,
        #[serde(flatten)]
        operation: ListOperation,
    },
    #[serde(rename = "minecraft:toggle_tooltips", alias = "toggle_tooltips")]
    ToggleTooltips { toggles: KeyedFlags },
    #[serde(
        rename = "minecraft:set_ominous_bottle_amplifier",
        alias = "set_ominous_bottle_amplifier"
    )]
    SetOminousBottleAmplifier { amplifier: IntProviderFile },
    #[serde(
        rename = "minecraft:set_custom_model_data",
        alias = "set_custom_model_data"
    )]
    SetCustomModelData {
        floats: Option<StandaloneList<FloatProviderFile>>,
        flags: Option<StandaloneList<bool>>,
        strings: Option<StandaloneList<String>>,
        colors: Option<StandaloneList<ColorFile>>,
    },
}

fn yes() -> bool {
    true
}

fn two() -> u8 {
    2
}

fn fifty() -> i32 {
    50
}
