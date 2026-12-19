use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

const EFFECTS: &str = "effects";
const ENTITY: &str = "entity";
const SOURCE_ONLY_TARGETS: [&str; 2] = ["target_entity", "interacting_entity"];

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
    effects.child_tags.retain_mut(|(_, value)| {
        if let NbtTag::List(parts) = value {
            parts.retain(|part| {
                let kept = !has_source_only(part);
                if !kept {
                    removed = removed.saturating_add(1);
                }
                kept
            });
            return true;
        }
        if has_source_only(value) {
            removed = removed.saturating_add(1);
            return false;
        }
        true
    });
    removed
}

fn has_source_only(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(name, child)| {
            let target = name == ENTITY
                && matches!(child, NbtTag::String(target)
                    if SOURCE_ONLY_TARGETS.contains(&target.as_str()));
            target || has_source_only(child)
        }),
        NbtTag::List(list) => list.iter().any(has_source_only),
        _ => false,
    }
}
