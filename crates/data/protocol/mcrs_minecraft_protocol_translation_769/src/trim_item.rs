use mcrs_minecraft_protocol_layout::Layouts;

const DEFAULT_INGREDIENT: &str = "minecraft:iron_ingot";
const DEFAULT_TEMPLATE: &str = "coast";
const TEMPLATE: &str = "_armor_trim_smithing_template";
const INGREDIENTS: [(&str, &str); 11] = [
    ("amethyst", "minecraft:amethyst_shard"),
    ("copper", "minecraft:copper_ingot"),
    ("diamond", "minecraft:diamond"),
    ("emerald", "minecraft:emerald"),
    ("gold", "minecraft:gold_ingot"),
    ("iron", "minecraft:iron_ingot"),
    ("lapis", "minecraft:lapis_lazuli"),
    ("netherite", "minecraft:netherite_ingot"),
    ("quartz", "minecraft:quartz"),
    ("redstone", "minecraft:redstone"),
    ("resin", "minecraft:resin_brick"),
];

fn path(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, path)| path)
}

pub(crate) fn ingredient(older: &Layouts, asset: &str) -> Option<u32> {
    let item = INGREDIENTS
        .iter()
        .find(|(material, _)| *material == path(asset))
        .map_or(DEFAULT_INGREDIENT, |(_, item)| *item);
    older.items?.id_of(item)
}

pub(crate) fn template(older: &Layouts, asset: &str) -> Option<u32> {
    let named = |pattern: &str| {
        let at = older.items?.names().iter().position(|item| {
            path(item)
                .strip_suffix(TEMPLATE)
                .is_some_and(|known| known == pattern)
        });
        u32::try_from(at?).ok()
    };
    named(path(asset)).or_else(|| named(DEFAULT_TEMPLATE))
}
