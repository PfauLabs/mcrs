use mcrs_minecraft_enchantment::file::EnchantmentFile;
use mcrs_minecraft_item_component::{EnchantmentId, Kind};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_table::{EnchantmentRule, ItemRules};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) fn bake_item_rules(registries: &Registries, items: &ItemTable) -> ItemRules {
    let item_tags = registries.tags::<Item>();
    let enchantments = registries
        .registry::<EnchantmentFile>()
        .into_iter()
        .flat_map(mcrs_minecraft_registries::Registry::iter)
        .filter_map(|(id, _, file)| {
            let mut supported: Vec<Kind> = match &item_tags {
                Some(tags) => file
                    .supported_items
                    .ids(tags)
                    .map(|item| Kind(item.number()))
                    .collect(),
                None => Vec::new(),
            };
            supported.sort_unstable();
            supported.dedup();
            Some(EnchantmentRule {
                id: EnchantmentId(u16::try_from(id.index()).ok()?),
                max_level: file.max_level,
                supported: supported.into_boxed_slice(),
            })
        })
        .collect();
    let kind = |name: &str| {
        let name = ResourceLocation::read(name).ok()?;
        let item = registries.entries::<Item>()?.by_name(name)?;
        Some(Kind(item.number()))
    };
    ItemRules {
        items: *items,
        enchantments,
        book: kind("minecraft:book"),
        enchanted_book: kind("minecraft:enchanted_book"),
    }
}
