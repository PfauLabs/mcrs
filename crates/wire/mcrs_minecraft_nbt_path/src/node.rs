use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::{IntArray, LongArray, NbtTag, TagRef};

use crate::selected_tag::SelectedTag;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Root(NbtCompound),
    Name(String),
    NamePattern { name: String, pattern: NbtCompound },
    All,
    Index(i32),
    ElementPattern(NbtCompound),
}

impl Node {
    pub(crate) const fn is_index(&self) -> bool {
        matches!(self, Node::All | Node::Index(_) | Node::ElementPattern(_))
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

    pub(crate) fn get_or_create<'t>(
        &self,
        tag: &'t mut NbtTag,
        new_tag: impl FnOnce() -> NbtTag,
        out: &mut Vec<&'t mut NbtTag>,
    ) -> bool {
        match (self, tag) {
            (Node::Root(pattern), tag) => {
                if is_matching_compound(pattern, tag.view()) {
                    out.push(tag);
                }
            }
            (Node::Name(name), NbtTag::Compound(compound)) => {
                out.push(compound.get_or_insert_with(name, new_tag));
            }
            (Node::NamePattern { name, pattern }, NbtTag::Compound(compound)) => {
                let create = || NbtTag::Compound(pattern.clone());
                let value = compound.get_or_insert_with(name, create);
                if is_matching_compound(pattern, value.view()) {
                    out.push(value);
                }
            }
            (Node::All, NbtTag::List(list)) => {
                if list.is_empty() {
                    list.items_mut().push(new_tag());
                }
                out.extend(list.items_mut());
            }
            (Node::Index(index), NbtTag::List(list)) => {
                let length = list.len();
                if let Some(element) = resolve(*index, length).and_then(|at| list.get_mut(at)) {
                    out.push(element);
                }
            }
            (Node::ElementPattern(pattern), NbtTag::List(list)) => {
                let found = list
                    .view()
                    .iter()
                    .any(|element| is_matching_compound(pattern, element));
                if !found {
                    list.items_mut().push(NbtTag::Compound(pattern.clone()));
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

    pub(crate) fn write(&self, tag: &mut NbtTag, value: TagRef<'_>) {
        match (self, tag) {
            (Node::Name(name), NbtTag::Compound(compound)) => {
                compound.insert(name, value.to_tag());
            }
            (Node::NamePattern { name, pattern }, NbtTag::Compound(compound)) => {
                let target = compound.get_mut(name);
                if let Some(existing) = target
                    && is_matching_compound(pattern, existing.view())
                {
                    *existing = value.to_tag();
                }
            }
            (Node::All | Node::ElementPattern(_), NbtTag::List(list)) if list.is_empty() => {
                list.items_mut().push(value.to_tag());
            }
            (Node::All, NbtTag::List(list)) => {
                for element in list.items_mut() {
                    *element = value.to_tag();
                }
            }
            (Node::Index(index), NbtTag::List(list)) => {
                let length = list.len();
                if let Some(element) = resolve(*index, length).and_then(|at| list.get_mut(at)) {
                    *element = value.to_tag();
                }
            }
            (Node::ElementPattern(pattern), NbtTag::List(list)) => {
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

    fn write_array(&self, tag: &mut NbtTag, value: TagRef<'_>) {
        let Some(number) = value.as_number() else {
            return;
        };
        let append = matches!(self, Node::All);
        match tag {
            NbtTag::ByteArray(array) => {
                let [element] = number.floor_to_i8().to_ne_bytes();
                if append && array.is_empty() {
                    *array = Box::from([element]);
                } else {
                    self.fill(array, element);
                }
            }
            NbtTag::IntArray(array) if append && array.is_empty() => {
                *array = IntArray::from_iter([number.floor_to_i32()]);
            }
            NbtTag::IntArray(array) => {
                self.fill(array.as_chunks_mut(), number.floor_to_i32().to_be_bytes());
            }
            NbtTag::LongArray(array) if append && array.is_empty() => {
                *array = LongArray::from_iter([number.floor_to_i64()]);
            }
            NbtTag::LongArray(array) => {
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

fn is_matching_compound(pattern: &NbtCompound, tag: TagRef<'_>) -> bool {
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

fn array_element(tag: TagRef<'_>, index: usize) -> Option<NbtTag> {
    match tag {
        TagRef::ByteArray(array) => array
            .get(index)
            .map(|byte| NbtTag::Byte(i8::from_ne_bytes([*byte]))),
        TagRef::IntArray(array) => array.get(index).map(NbtTag::Int),
        TagRef::LongArray(array) => array.get(index).map(NbtTag::Long),
        _ => None,
    }
}
