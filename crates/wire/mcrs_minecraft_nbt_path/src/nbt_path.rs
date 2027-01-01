use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::{MAX_DEPTH, Tag, TagRef};

use crate::error::NbtPathError;
use crate::node::Node;
use crate::selected_tag::SelectedTag;
use core::fmt;

const DEPTH_LIMIT: usize = MAX_DEPTH as usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NbtPath {
    nodes: Vec<Node>,
    ends: Vec<usize>,
}

impl NbtPath {
    pub(crate) const fn new(nodes: Vec<Node>, ends: Vec<usize>) -> NbtPath {
        NbtPath { nodes, ends }
    }

    pub fn parse_text(text: &str) -> Result<NbtPath, NbtPathError> {
        if text.is_empty() {
            return Ok(NbtPath::new(Vec::new(), Vec::new()));
        }
        text.strip_suffix('.').unwrap_or(text).parse()
    }

    pub fn try_select<'t>(
        &self,
        root: impl Into<TagRef<'t>>,
        out: &mut Vec<SelectedTag<'t>>,
    ) -> Result<(), NothingFound> {
        let Some((last, middle)) = self.nodes.split_last() else {
            out.push(SelectedTag::Tag(root.into()));
            return Ok(());
        };
        let mut current: Vec<TagRef<'t>> = Vec::new();
        current.push(root.into());
        let mut next: Vec<TagRef<'t>> = Vec::new();
        for (node, &end) in middle.iter().zip(&self.ends) {
            for tag in current.drain(..) {
                node.select(tag, |selected| {
                    if let SelectedTag::Tag(selected) = selected {
                        next.push(selected);
                    }
                });
            }
            if next.is_empty() {
                return Err(NothingFound { end });
            }
            mem::swap(&mut current, &mut next);
        }
        let before = out.len();
        for tag in current {
            last.select(tag, |selected| out.push(selected));
        }
        if out.len() == before {
            let end = self.ends.last().copied().unwrap_or_default();
            return Err(NothingFound { end });
        }
        Ok(())
    }

    pub fn get_or_create<'t, 'n>(
        &self,
        root: &'t mut Tag,
        new_tag: impl Into<TagRef<'n>>,
        out: &mut Vec<&'t mut Tag>,
    ) -> Result<(), NbtPathOperationError> {
        if self.nodes.is_empty() {
            return Err(NbtPathOperationError::NoTag);
        }
        let new_tag = new_tag.into();
        let too_deep = DEPTH_LIMIT
            .checked_sub(self.nodes.len())
            .is_none_or(|room| more_containers_than(new_tag, room))
            || has_too_deep_pattern(&self.nodes);
        if too_deep {
            return Err(NbtPathOperationError::TooDeep);
        }
        get_or_create(&self.nodes, SliceEnd::AtLastNode, root, new_tag, out)
    }

    pub fn set<'v>(
        &self,
        root: &mut Tag,
        value: impl Into<TagRef<'v>>,
    ) -> Result<(), NbtPathOperationError> {
        let value = value.into();
        let Some((last, middle)) = self.nodes.split_last() else {
            return Err(NbtPathOperationError::NoTag);
        };
        if level_at_least(value, DEPTH_LIMIT.saturating_sub(self.nodes.len()))
            || has_too_deep_pattern(middle)
        {
            return Err(NbtPathOperationError::TooDeep);
        }
        let mut parents: Vec<&mut Tag> = Vec::new();
        if middle.is_empty() {
            parents.push(root);
        } else {
            let new_tag = new_tag_before(last);
            get_or_create(
                middle,
                SliceEnd::BeforeLastNode,
                root,
                new_tag.view(),
                &mut parents,
            )?;
        }
        for parent in parents {
            last.write(parent, value);
        }
        Ok(())
    }

    pub fn remove(&self, root: &mut Tag) -> usize {
        let Some((last, middle)) = self.nodes.split_last() else {
            return 0;
        };
        let mut current: Vec<&mut Tag> = Vec::new();
        current.push(root);
        let mut next: Vec<&mut Tag> = Vec::new();
        for node in middle {
            for tag in current.drain(..) {
                node.select_mut(tag, &mut next);
            }
            mem::swap(&mut current, &mut next);
        }
        current
            .into_iter()
            .fold(0, |removed, tag| removed.saturating_add(last.remove(tag)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SliceEnd {
    AtLastNode,
    BeforeLastNode,
}

fn get_or_create<'t>(
    nodes: &[Node],
    end: SliceEnd,
    root: &'t mut Tag,
    new_tag: TagRef<'_>,
    out: &mut Vec<&'t mut Tag>,
) -> Result<(), NbtPathOperationError> {
    let mut current: Vec<&'t mut Tag> = Vec::new();
    current.push(root);
    let mut next: Vec<&'t mut Tag> = Vec::new();
    let mut nodes = nodes.iter().peekable();
    while let Some(node) = nodes.next() {
        let following = nodes.peek().copied();
        let before_last_node = following.is_some() || end == SliceEnd::BeforeLastNode;
        let target = if following.is_some() {
            &mut next
        } else {
            &mut *out
        };
        let before = target.len();
        let mut gave_element = false;
        for tag in current.drain(..) {
            let create = || following.map_or_else(|| new_tag.to_tag(), new_tag_before);
            gave_element |= node.get_or_create(tag, create, target);
        }
        if before_last_node && !gave_element && target.len() == before {
            return Err(NbtPathOperationError::NoTag);
        }
        mem::swap(&mut current, &mut next);
    }
    Ok(())
}

fn new_tag_before(node: &Node) -> Tag {
    if node.is_index() {
        Tag::List(Vec::new().into())
    } else {
        Tag::Compound(Compound::new())
    }
}

fn has_too_deep_pattern(nodes: &[Node]) -> bool {
    nodes.iter().enumerate().any(|(above, node)| {
        node.created_pattern()
            .is_some_and(|pattern| above.saturating_add(pattern.levels() as usize) >= DEPTH_LIMIT)
    })
}

fn more_containers_than(tag: TagRef<'_>, room: usize) -> bool {
    match tag {
        TagRef::List(list) => room.checked_sub(1).is_none_or(|inner| {
            list.iter()
                .any(|element| more_containers_than(element, inner))
        }),
        TagRef::Compound(compound) => room.checked_sub(1).is_none_or(|inner| {
            compound
                .iter()
                .any(|(_, value)| more_containers_than(value, inner))
        }),
        _ => false,
    }
}

fn level_at_least(tag: TagRef<'_>, level: usize) -> bool {
    let Some(inner) = level.checked_sub(1) else {
        return true;
    };
    match tag {
        TagRef::List(list) => list.iter().any(|element| level_at_least(element, inner)),
        TagRef::Compound(compound) => compound
            .iter()
            .any(|(_, value)| level_at_least(value, inner)),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NothingFound {
    pub end: usize,
}

impl fmt::Display for NothingFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the path node that ends at {} selects nothing", self.end)
    }
}

impl core::error::Error for NothingFound {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NbtPathOperationError {
    NoTag,
    TooDeep,
}

impl fmt::Display for NbtPathOperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NbtPathOperationError::NoTag => "a path node finds no tag",
            NbtPathOperationError::TooDeep => "the path and the value make a tag that is too deep",
        })
    }
}

impl core::error::Error for NbtPathOperationError {}
