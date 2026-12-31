use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::{Frame, HolderId, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Position;
use mcrs_minecraft_protocol_translation_rules::{
    AddedTag, Ctx, Handled, RegistryEntry, registry_data,
};
use mcrs_minecraft_resource::rl;

use crate::body;
use crate::component_form::{INGREDIENT, TEMPLATE_ITEM, ingredient, template};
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

const WOLF_TEXTURES: [(&str, &str); 3] = [
    ("wild", "wild_texture"),
    ("tame", "tame_texture"),
    ("angry", "angry_texture"),
];

pub(crate) fn registry(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.session.registries.read_dimension_types(frame.body)?;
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
    let holders = &mut c.session.registries.writer.edit().own().holder_ids;
    holders.retain(|holder| holder.registry != registry)?;
    let keys: Vec<String> = packet
        .entries
        .iter()
        .map(|entry| entry.id.to_string())
        .collect();
    holders.extend(
        (0..)
            .zip(&keys)
            .map(|(id, key)| HolderId { registry, key, id }),
    )
}

fn entry(c: &mut Ctx<'_, State>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    let NbtTag::Compound(body) = entry.tag else {
        return Ok(());
    };
    let path = entry.id.path();
    match entry.registry {
        "minecraft:worldgen/biome" => biome(body),
        "minecraft:wolf_variant" => wolf_variant(body),
        "minecraft:trim_material" => {
            body.insert(INGREDIENT, ingredient(path));
        }
        "minecraft:trim_pattern" => {
            let item = template(c.hop.down.to, path).ok_or(TranslateError::Internal)?;
            body.insert(TEMPLATE_ITEM, item);
        }
        _ => {}
    }
    c.session
        .count_degraded(body::compound(body, Position::FullKeys));
    Ok(())
}

fn biome(body: &mut NbtCompound) {
    if let Some(NbtTag::Compound(effects)) = body.get_mut("effects") {
        effects
            .child_tags
            .retain(|(name, _)| name != "dry_foliage_color");
    }
}

fn wolf_variant(body: &mut NbtCompound) {
    let mut out = NbtCompound::new();
    if let Some(assets) = body.node_compound("assets") {
        for (asset, texture) in WOLF_TEXTURES {
            if let Some(value) = assets.node(asset) {
                out.insert(texture, value.clone());
            }
        }
    }
    out.insert("biomes", NbtTag::List(Vec::new().into()));
    *body = out;
}
