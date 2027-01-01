use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::{IntArray, LongArray, Tag, TagRef};

use crate::selected_tag::SelectedTag;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Root(Compound),
    Name(String),
    NamePattern { name: String, pattern: Compound },
    All,
    Index(i32),
    ElementPattern(Compound),
}

impl Node {
    pub(crate) const fn is_index(&self) -> bool {
        matches!(self, Node::All | Node::Index(_) | Node::ElementPattern(_))
    }

    pub(crate) const fn created_pattern(&self) -> Option<&Compound> {
        match self {
            Node::NamePattern { pattern, .. } | Node::ElementPattern(pattern) => Some(pattern),
            _ => None,
        }
    }

    pub(crate) fn select<'t>(&self, tag: TagRef<'t>, mut on_selected: impl FnMut(SelectedTag<'t>)) {
        match (self, tag) {
            (Node::Root(pattern), _) => {
                if is_matching_compound(pattern, tag) {
                    on_selected(SelectedTag::Tag(tag));
                }
            }
            (Node::Name(name), TagRef::Compound(compound)) => {
                if let Some(value) = compound.get(name) {
                    on_selected(SelectedTag::Tag(value));
                }
            }
            (Node::NamePattern { name, pattern }, TagRef::Compound(compound)) => {
                if let Some(value) = compound.get(name)
                    && is_matching_compound(pattern, value)
                {
                    on_selected(SelectedTag::Tag(value));
                }
            }
            (Node::All, TagRef::List(list)) => {
                for element in list.iter() {
                    on_selected(SelectedTag::Tag(element));
                }
            }
            (Node::All, _) => {
                for index in 0..array_len(tag) {
                    if let Some(element) = array_element(tag, index) {
                        on_selected(SelectedTag::Element(element));
                    }
                }
            }
            (Node::Index(index), TagRef::List(list)) => {
                if let Some(element) = resolve(*index, list.len()).and_then(|at| list.get(at)) {
                    on_selected(SelectedTag::Tag(element));
                }
            }
            (Node::Index(index), _) => {
                if let Some(element) =
                    resolve(*index, array_len(tag)).and_then(|at| array_element(tag, at))
                {
                    on_selected(SelectedTag::Element(element));
                }
            }
            (Node::ElementPattern(pattern), TagRef::List(list)) => {
                for element in list.iter() {
                    if is_matching_compound(pattern, element) {
                        on_selected(SelectedTag::Tag(element));
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn select_mut<'t>(&self, tag: &'t mut Tag, out: &mut Vec<&'t mut Tag>) {
        match (self, tag) {
            (Node::Root(pattern), tag) => {
                if is_matching_compound(pattern, tag.view()) {
                    out.push(tag);
                }
            }
            (Node::Name(name), Tag::Compound(compound)) => out.extend(compound.get_mut(name)),
            (Node::NamePattern { name, pattern }, Tag::Compound(compound)) => {
                let value = compound.get_mut(name);
                out.extend(value.filter(|value| is_matching_compound(pattern, value.view())));
            }
            (Node::All, Tag::List(list)) => out.extend(list.items_mut()),
            (Node::Index(index), Tag::List(list)) => {
                let length = list.len();
                out.extend(resolve(*index, length).and_then(|at| list.get_mut(at)));
            }
            (Node::ElementPattern(pattern), Tag::List(list)) => {
                let elements = list.items_mut().iter_mut();
                out.extend(
                    elements.filter(|element| is_matching_compound(pattern, element.view())),
                );
            }
            _ => {}
        }
    }

    pub(crate) fn get_or_create<'t>(
        &self,
        tag: &'t mut Tag,
        new_tag: impl FnOnce() -> Tag,
        out: &mut Vec<&'t mut Tag>,
    ) -> bool {
        match (self, tag) {
            (Node::Root(_), tag) | (Node::Index(_), tag @ Tag::List(_)) => {
                self.select_mut(tag, out);
            }
            (Node::Name(name), Tag::Compound(compound)) => {
                if !compound.contains_key(name) {
                    compound.insert(name, new_tag());
                }
                out.extend(compound.get_mut(name));
            }
            (Node::NamePattern { name, pattern }, Tag::Compound(compound)) => {
                if !compound.contains_key(name) {
                    compound.insert(name, Tag::Compound(pattern.clone()));
                }
                if let Some(value) = compound.get_mut(name)
                    && is_matching_compound(pattern, value.view())
                {
                    out.push(value);
                }
            }
            (Node::All, Tag::List(list)) => {
                if list.is_empty() {
                    list.items_mut().push(new_tag());
                }
                out.extend(list.items_mut());
            }
            (Node::ElementPattern(pattern), Tag::List(list)) => {
                let found = list
                    .view()
                    .iter()
                    .any(|element| is_matching_compound(pattern, element));
                if !found {
                    list.items_mut().push(Tag::Compound(pattern.clone()));
                }
                for element in list.items_mut() {
                    if is_matching_compound(pattern, element.view()) {
                        out.push(element);
                    }
                }
            }
            (Node::All, tag) => return array_len(tag.view()) > 0,
            (Node::Index(index), tag) => return resolve(*index, array_len(tag.view())).is_some(),
            _ => {}
        }
        false
    }

    pub(crate) fn write(&self, tag: &mut Tag, value: TagRef<'_>) {
        match (self, tag) {
            (Node::Name(name), Tag::Compound(compound)) => {
                compound.insert(name, value.to_tag());
            }
            (Node::NamePattern { name, pattern }, Tag::Compound(compound)) => {
                let target = compound.get_mut(name);
                if let Some(existing) = target
                    && is_matching_compound(pattern, existing.view())
                {
                    *existing = value.to_tag();
                }
            }
            (Node::All | Node::ElementPattern(_), Tag::List(list)) if list.is_empty() => {
                list.items_mut().push(value.to_tag());
            }
            (Node::All, Tag::List(list)) => {
                for element in list.items_mut() {
                    *element = value.to_tag();
                }
            }
            (Node::Index(index), Tag::List(list)) => {
                let length = list.len();
                if let Some(element) = resolve(*index, length).and_then(|at| list.get_mut(at)) {
                    *element = value.to_tag();
                }
            }
            (Node::ElementPattern(pattern), Tag::List(list)) => {
                for element in list.items_mut() {
                    if is_matching_compound(pattern, element.view()) {
                        *element = value.to_tag();
                    }
                }
            }
            (Node::All | Node::Index(_), tag) => self.write_array(tag, value),
            _ => {}
        }
    }

    pub(crate) fn remove(&self, tag: &mut Tag) -> usize {
        match (self, tag) {
            (Node::Name(name), Tag::Compound(compound)) => {
                usize::from(compound.remove(name).is_some())
            }
            (Node::NamePattern { name, pattern }, Tag::Compound(compound)) => {
                let before = compound.len();
                compound.retain(|key, value| {
                    key != name || !is_matching_compound(pattern, value.view())
                });
                before.saturating_sub(compound.len())
            }
            (Node::All | Node::Index(_), Tag::List(list)) => self.cut(list.items_mut()),
            (Node::ElementPattern(pattern), Tag::List(list)) => {
                let elements = list.items_mut();
                let before = elements.len();
                elements.retain(|element| !is_matching_compound(pattern, element.view()));
                before.saturating_sub(elements.len())
            }
            (Node::All | Node::Index(_), Tag::ByteArray(array)) => {
                let mut elements = mem::take(array).into_vec();
                let removed = self.cut(&mut elements);
                *array = elements.into_boxed_slice();
                removed
            }
            (Node::All | Node::Index(_), Tag::IntArray(array)) => {
                let mut elements: Vec<i32> = array.iter().collect();
                let removed = self.cut(&mut elements);
                *array = IntArray::from(elements);
                removed
            }
            (Node::All | Node::Index(_), Tag::LongArray(array)) => {
                let mut elements: Vec<i64> = array.iter().collect();
                let removed = self.cut(&mut elements);
                *array = LongArray::from(elements);
                removed
            }
            _ => 0,
        }
    }

    fn cut<T>(&self, elements: &mut Vec<T>) -> usize {
        match self {
            Node::All => {
                let removed = elements.len();
                elements.clear();
                removed
            }
            Node::Index(index) => {
                let Some(at) = resolve(*index, elements.len()) else {
                    return 0;
                };
                let mut before = 0..at;
                let mut removed = elements.extract_if(.., |_| before.next().is_none());
                usize::from(removed.next().is_some())
            }
            _ => 0,
        }
    }

    fn write_array(&self, tag: &mut Tag, value: TagRef<'_>) {
        let Some(number) = value.as_number() else {
            return;
        };
        let append = matches!(self, Node::All);
        match tag {
            Tag::ByteArray(array) => {
                let [element] = number.floor_to_i8().to_ne_bytes();
                if append && array.is_empty() {
                    *array = Box::from([element]);
                } else {
                    self.fill(array, element);
                }
            }
            Tag::IntArray(array) if append && array.is_empty() => {
                *array = IntArray::from_iter([number.floor_to_i32()]);
            }
            Tag::IntArray(array) => {
                self.fill(array.as_chunks_mut(), number.floor_to_i32().to_be_bytes());
            }
            Tag::LongArray(array) if append && array.is_empty() => {
                *array = LongArray::from_iter([number.floor_to_i64()]);
            }
            Tag::LongArray(array) => {
                self.fill(array.as_chunks_mut(), number.floor_to_i64().to_be_bytes());
            }
            _ => {}
        }
    }

    fn fill<T: Copy>(&self, elements: &mut [T], element: T) {
        match self {
            Node::All => elements.fill(element),
            Node::Index(index) => {
                let length = elements.len();
                if let Some(slot) = resolve(*index, length).and_then(|at| elements.get_mut(at)) {
                    *slot = element;
                }
            }
            _ => {}
        }
    }
}

fn is_matching_compound(pattern: &Compound, tag: TagRef<'_>) -> bool {
    match tag {
        TagRef::Compound(compound) => pattern.matches(compound),
        _ => false,
    }
}

fn resolve(index: i32, length: usize) -> Option<usize> {
    let magnitude = usize::try_from(index.unsigned_abs()).ok()?;
    if index < 0 {
        length.checked_sub(magnitude)
    } else {
        (magnitude < length).then_some(magnitude)
    }
}

fn array_len(tag: TagRef<'_>) -> usize {
    match tag {
        TagRef::ByteArray(array) => array.len(),
        TagRef::IntArray(array) => array.len(),
        TagRef::LongArray(array) => array.len(),
        _ => 0,
    }
}

fn array_element(tag: TagRef<'_>, index: usize) -> Option<Tag> {
    match tag {
        TagRef::ByteArray(array) => array
            .get(index)
            .map(|byte| Tag::Byte(i8::from_ne_bytes([*byte]))),
        TagRef::IntArray(array) => array.get(index).map(Tag::Int),
        TagRef::LongArray(array) => array.get(index).map(Tag::Long),
        _ => None,
    }
}
