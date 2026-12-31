use mcrs_minecraft_nbt::{NbtCompound, NbtTag};

pub fn sorted(tag: NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(compound) => {
            let mut entries: Vec<_> = compound
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            NbtTag::Compound(NbtCompound::from_iter(entries))
        }
        NbtTag::List(list) => NbtTag::List(list.into_items().into_iter().map(sorted).collect()),
        other => other,
    }
}
