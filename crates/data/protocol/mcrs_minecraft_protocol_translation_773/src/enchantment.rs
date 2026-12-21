use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::KeyTable;
use mcrs_minecraft_protocol_translation_rules::{drop_effects, source_only_in};

use crate::saved::HOVERS;

const TYPE: &str = "type";

pub(crate) fn down(body: &mut NbtTag) -> u64 {
    drop_effects(body, source_only_component, TYPE, source_only_type)
}

fn source_only_component(name: &str) -> bool {
    source_only_in(
        HOVERS.layouts,
        KeyTable::EnchantmentEffectComponentType,
        name,
    )
}

fn source_only_type(name: &str) -> bool {
    source_only_in(HOVERS.layouts, KeyTable::EnchantmentEntityEffectType, name)
        || source_only_in(
            HOVERS.layouts,
            KeyTable::EnchantmentLocationBasedEffectType,
            name,
        )
        || source_only_in(
            HOVERS.layouts,
            KeyTable::EnchantmentLevelBasedValueType,
            name,
        )
        || source_only_in(HOVERS.layouts, KeyTable::EnchantmentValueEffectType, name)
}
