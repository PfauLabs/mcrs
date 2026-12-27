use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_text::field_name;

const PLACEHOLDER: &str = "#";

#[derive(Default)]
pub(crate) struct Skeleton<'a> {
    detached: Vec<&'a NbtCompound>,
}

impl<'a> Skeleton<'a> {
    pub(crate) fn into_detached(self) -> Vec<&'a NbtCompound> {
        self.detached
    }

    pub(crate) fn compound(&mut self, compound: &'a NbtCompound) -> NbtCompound {
        let is = |key, name| {
            compound
                .get_string(key)
                .is_some_and(|text| text.strip_prefix("minecraft:").unwrap_or(text) == name)
        };
        let click = is(field_name::ACTION, field_name::SHOW_DIALOG)
            || is(field_name::TYPE, field_name::SHOW_DIALOG);
        let hover = is(field_name::ACTION, field_name::SHOW_ITEM);
        let list = is(field_name::TYPE, "dialog_list");
        let child_tags = compound
            .child_tags
            .iter()
            .map(|(key, value)| {
                let value = match key.as_str() {
                    "dialog" if click => self.detach(value),
                    field_name::COMPONENTS if hover => self.detach(value),
                    "dialogs" if list => match value {
                        NbtTag::List(items) => {
                            NbtTag::List(items.iter().map(|item| self.element(item)).collect())
                        }
                        value => self.detach(value),
                    },
                    "body" => self.body(value),
                    "written_book_content" | "minecraft:written_book_content" => value.clone(),
                    _ => self.tag(value),
                };
                (key.clone(), value)
            })
            .collect();
        NbtCompound { child_tags }
    }

    fn tag(&mut self, tag: &'a NbtTag) -> NbtTag {
        match tag {
            NbtTag::Compound(compound) => NbtTag::Compound(self.compound(compound)),
            NbtTag::List(items) => NbtTag::List(items.iter().map(|item| self.tag(item)).collect()),
            other => other.clone(),
        }
    }

    fn element(&mut self, tag: &'a NbtTag) -> NbtTag {
        match tag {
            NbtTag::Compound(wrapper) => match wrapper.child_tags.as_slice() {
                [(key, inner @ NbtTag::Compound(_))] if key.is_empty() => self.element(inner),
                _ => self.detach(tag),
            },
            other => self.tag(other),
        }
    }

    fn body(&mut self, tag: &'a NbtTag) -> NbtTag {
        match tag {
            NbtTag::List(items) => NbtTag::List(items.iter().map(|item| self.body(item)).collect()),
            NbtTag::Compound(body) => {
                let child_tags = body
                    .child_tags
                    .iter()
                    .map(|(key, value)| {
                        let value = match value {
                            NbtTag::Compound(item) if key == "item" => {
                                NbtTag::Compound(self.item(item))
                            }
                            value if key.is_empty() => self.body(value),
                            value => self.tag(value),
                        };
                        (key.clone(), value)
                    })
                    .collect();
                NbtTag::Compound(NbtCompound { child_tags })
            }
            other => other.clone(),
        }
    }

    fn item(&mut self, item: &'a NbtCompound) -> NbtCompound {
        let child_tags = item
            .child_tags
            .iter()
            .map(|(key, value)| {
                let value = match key.as_str() {
                    field_name::COMPONENTS => self.detach(value),
                    _ => self.tag(value),
                };
                (key.clone(), value)
            })
            .collect();
        NbtCompound { child_tags }
    }

    fn detach(&mut self, tag: &'a NbtTag) -> NbtTag {
        let NbtTag::Compound(compound) = tag else {
            return self.tag(tag);
        };
        let Ok(index) = i32::try_from(self.detached.len()) else {
            return self.tag(tag);
        };
        if compound.child_tags.is_empty() {
            return self.tag(tag);
        }
        self.detached.push(compound);
        NbtTag::Compound(NbtCompound {
            child_tags: vec![(PLACEHOLDER.to_owned(), NbtTag::Int(index))],
        })
    }
}

pub(crate) fn resolve<'a>(
    detached: &[&'a NbtCompound],
    compound: &'a NbtCompound,
) -> &'a NbtCompound {
    match compound.child_tags.as_slice() {
        [(key, NbtTag::Int(index))] if key == PLACEHOLDER => usize::try_from(*index)
            .ok()
            .and_then(|index| detached.get(index).copied())
            .unwrap_or(compound),
        _ => compound,
    }
}
