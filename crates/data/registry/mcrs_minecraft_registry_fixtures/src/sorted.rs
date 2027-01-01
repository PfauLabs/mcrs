use mcrs_minecraft_nbt::{Compound, Tag};

pub fn sorted(tag: Tag) -> Tag {
    match tag {
        Tag::Compound(compound) => {
            let mut entries: Vec<_> = compound
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Tag::Compound(Compound::from_iter(entries))
        }
        Tag::List(list) => Tag::List(list.into_items().into_iter().map(sorted).collect()),
        other => other,
    }
}
