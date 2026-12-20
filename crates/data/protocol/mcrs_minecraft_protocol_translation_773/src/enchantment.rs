use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

use crate::data::SOURCE_ONLY_COMPONENTS;
use crate::data::SOURCE_ONLY_TYPES;
use mcrs_minecraft_protocol_translation_rules::same_key;

const EFFECTS: &str = "effects";
const TYPE: &str = "type";

pub(crate) fn down(body: &mut NbtTag) -> u64 {
    let Some(NbtTag::Compound(effects)) = (match body {
        NbtTag::Compound(root) => root
            .child_tags
            .iter_mut()
            .find(|(name, _)| name == EFFECTS)
            .map(|(_, effects)| effects),
        _ => None,
    }) else {
        return 0;
    };
    let mut removed = 0u64;
    effects.child_tags.retain_mut(|(component, value)| {
        let source_only = SOURCE_ONLY_COMPONENTS
            .iter()
            .any(|known| same_key(known, component));
        if source_only || (!matches!(value, NbtTag::List(_)) && has_source_only(value)) {
            removed = removed.saturating_add(1);
            return false;
        }
        if let NbtTag::List(parts) = value {
            parts.retain(|part| {
                let kept = !has_source_only(part);
                if !kept {
                    removed = removed.saturating_add(1);
                }
                kept
            });
        }
        true
    });
    removed
}

fn has_source_only(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(name, child)| {
            let typed = name == TYPE
                && matches!(child, NbtTag::String(kind)
                    if SOURCE_ONLY_TYPES.iter().any(|known| same_key(known, kind)));
            typed || has_source_only(child)
        }),
        NbtTag::List(list) => list.iter().any(has_source_only),
        _ => false,
    }
}
