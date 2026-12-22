use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_item_key::item_keys::ITEM_769;
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::{Frame, HolderId, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    AddedTag, Ctx, Handled, RegistryEntry, registry_data,
};
use mcrs_minecraft_resource::rl;

use crate::state::State;

pub(crate) const INSTRUMENT: &str = "minecraft:instrument";
pub(crate) const CAT_VARIANT: &str = "minecraft:cat_variant";
pub(crate) const FROG_VARIANT: &str = "minecraft:frog_variant";
const HELD_REGISTRIES: [&str; 3] = [INSTRUMENT, CAT_VARIANT, FROG_VARIANT];

pub(crate) const ADDED_TAGS: [AddedTag; 1] = [AddedTag {
    registry: "minecraft:block",
    name: rl!("minecraft:dead_bush_may_place_on"),
    sources: &["minecraft:dry_vegetation_may_place_on"],
}];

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
const DEFAULT_INGREDIENT: &str = "minecraft:iron_ingot";
const DEFAULT_TEMPLATE: &str = "minecraft:coast_armor_trim_smithing_template";
const WOLF_TEXTURES: [(&str, &str); 3] = [
    ("wild", "wild_texture"),
    ("tame", "tame_texture"),
    ("angry", "angry_texture"),
];

pub(crate) fn registry(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    registry_data(c, frame, record_holders, entry)
}

fn record_holders(
    c: &mut Ctx<'_, State>,
    packet: &ClientboundRegistryData<'_>,
) -> Result<(), TranslateError> {
    let Some(registry) = HELD_REGISTRIES
        .into_iter()
        .find(|held| packet.registry == *held)
    else {
        return Ok(());
    };
    let holders = &mut c.session.writer_facts.edit().holder_ids;
    holders.retain(|holder| holder.registry != registry);
    for (id, entry) in (0..).zip(&packet.entries) {
        holders.push(HolderId {
            registry: registry.to_string(),
            key: entry.id.to_string(),
            id,
        });
    }
    Ok(())
}

fn entry(_: &mut Ctx<'_, State>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    let NbtTag::Compound(body) = entry.tag else {
        return Ok(());
    };
    let path = entry.id.path();
    match entry.registry {
        "minecraft:worldgen/biome" => biome(body),
        "minecraft:wolf_variant" => wolf_variant(body),
        "minecraft:trim_material" => {
            let ingredient = INGREDIENTS
                .iter()
                .find(|(material, _)| *material == path)
                .map_or(DEFAULT_INGREDIENT, |(_, item)| item);
            body.put_string("ingredient", ingredient.to_string());
        }
        "minecraft:trim_pattern" => {
            let template = alloc::format!("minecraft:{path}_armor_trim_smithing_template");
            let template = match ITEM_769.id_of(&template).is_some() {
                true => template,
                false => DEFAULT_TEMPLATE.to_string(),
            };
            body.put_string("template_item", template);
        }
        _ => {}
    }
    Ok(())
}

fn biome(body: &mut NbtCompound) {
    if let Some(NbtTag::Compound(effects)) = body
        .child_tags
        .iter_mut()
        .find(|(name, _)| name == "effects")
        .map(|(_, value)| value)
    {
        effects
            .child_tags
            .retain(|(name, _)| name != "dry_foliage_color");
    }
}

fn wolf_variant(body: &mut NbtCompound) {
    let mut out = NbtCompound::new();
    if let Some(assets) = body.get_compound("assets") {
        for (asset, texture) in WOLF_TEXTURES {
            if let Some(value) = assets.get(asset) {
                out.put(texture, value.clone());
            }
        }
    }
    out.put_list("biomes", Vec::new());
    *body = out;
}
