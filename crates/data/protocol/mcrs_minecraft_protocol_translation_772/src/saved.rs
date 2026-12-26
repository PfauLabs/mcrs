use alloc::string::ToString;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{NameTable, NodeId, ShapeError};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_saved, walk_stack};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, NbtRules, ObjectContent, filter_debug_stick, full_key, keeps_member,
    substitute_entry,
};
use mcrs_minecraft_text::parse_hyphenated_uuid;

use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_7);
const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const UUID_INTS: usize = 4;

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_7),
    keys: &KEY_SUBSTITUTES,
    item: Some(hover_item),
    conversions: &[],
    uuid: Some(int_or_hyphenated_uuid),
    atlases: &[],
    objects: ObjectContent::Literal,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
};

fn int_or_hyphenated_uuid(value: Option<&NbtTag>) -> bool {
    match value {
        Some(NbtTag::IntArray(ints)) => ints.len() == UUID_INTS,
        Some(NbtTag::List(ints)) => {
            ints.len() == UUID_INTS && ints.iter().all(|int| matches!(int, NbtTag::Int(_)))
        }
        Some(NbtTag::String(text)) => parse_hyphenated_uuid(text).is_some(),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recovery {
    Lock,
    Hover,
}

pub(crate) struct Walked {
    pub(crate) changed: bool,
    pub(crate) lost: u64,
}

pub(crate) fn debug_stick(hop: Direction, state: &mut NbtTag) -> Walked {
    let mut renamed = false;
    let lost = filter_debug_stick(&KEY_SUBSTITUTES, &BLOCK_RULES, hop, state, |key, _| {
        let full = full_key(key);
        let rename = KEY_RENAMES
            .iter()
            .filter(|row| row.registry == BLOCK)
            .find_map(|row| match hop {
                Direction::Down => (row.substitute == full).then_some(row.key),
                Direction::Up => (row.key == full).then_some(row.substitute),
            });
        if let Some(rename) = rename {
            *key = rename.to_string();
            renamed = true;
        }
    });
    Walked {
        changed: renamed || lost > 0,
        lost,
    }
}

pub(crate) fn walk(
    hovers: &NbtRules,
    hop: Direction,
    to: &Layouts,
    node: NodeId,
    tag: &mut NbtTag,
) -> Result<Walked, ShapeError> {
    let mut sink = Saved::new(hovers, hop, Recovery::Lock);
    walk_saved(to.stacks, node, tag, to, &mut sink)?;
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
}

fn hover_item(hovers: &NbtRules, item: &mut NbtCompound) -> HoverItem {
    let Some(older) = hovers.layouts.map(|pair| pair.older) else {
        return HoverItem::Removed;
    };
    let mut stack = NbtTag::Compound(core::mem::replace(item, NbtCompound::new()));
    let mut sink = Saved::new(hovers, Direction::Down, Recovery::Hover);
    let walked = walk_stack(older.stacks, &mut stack, older, &mut sink);
    if let NbtTag::Compound(walked) = stack {
        *item = walked;
    }
    match walked {
        Ok(()) => HoverItem::Kept(sink.lost),
        Err(_) => HoverItem::Removed,
    }
}

struct Saved<'h> {
    hovers: &'h NbtRules,
    hop: Direction,
    recovery: Recovery,
    changed: bool,
    lost: u64,
}

impl<'h> Saved<'h> {
    fn new(hovers: &'h NbtRules, hop: Direction, recovery: Recovery) -> Self {
        Self {
            hovers,
            hop,
            recovery,
            changed: false,
            lost: 0,
        }
    }

    fn component_of(&self, side: Direction, id: u16) -> Option<DataComponentType> {
        let pair = self.hovers.layouts?;
        let layouts = match side {
            Direction::Down => pair.older,
            Direction::Up => pair.newer,
        };
        layouts.component_type(u32::from(id))
    }

    fn lose(&mut self, count: u64) {
        self.lost = self.lost.saturating_add(count);
    }
}

impl SavedSink for Saved<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        if self.hop == Direction::Down {
            let change = substitute_entry(table, name, &KEY_SUBSTITUTES, OLDER);
            self.changed |= change != EntryChange::Kept;
            return Ok(());
        }
        let NbtTag::String(key) = name else {
            return Ok(());
        };
        let full = full_key(key);
        let registry = table.registry();
        if let Some(row) = KEY_RENAMES
            .iter()
            .find(|row| row.key == full && registry == row.registry)
        {
            *key = row.substitute.to_string();
            self.changed = true;
        }
        Ok(())
    }

    fn keeps(&mut self, table: NameTable, member: &NbtTag) -> bool {
        let kept = self.hop == Direction::Up || keeps_member(self.hovers.layouts, table, member);
        if !kept {
            self.changed = true;
            self.lose(1);
        }
        kept
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        if self.hop == Direction::Up {
            return Ok(());
        }
        let before = text.clone();
        let degraded = self.hovers.tree(text);
        self.lose(degraded);
        self.changed |= *text != before;
        Ok(())
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        let own = self.component_of(Direction::Down, component.0);
        if self.hop == Direction::Down && own == Some(DataComponentType::Profile) {
            let removed = skin_patch(value);
            self.lose(u64::from(removed));
            self.changed |= removed;
        }
        let source = match self.hop {
            Direction::Down => own,
            Direction::Up => self.component_of(Direction::Up, component.0),
        };
        if source == Some(DataComponentType::DebugStickState) {
            let walked = debug_stick(self.hop, value);
            self.lose(walked.lost);
            self.changed |= walked.changed;
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let counted = match (self.recovery, key) {
            (_, Rejected::Value(ComponentType(id)))
                if self.component_of(Direction::Down, id) == Some(DataComponentType::Lock) =>
            {
                true
            }
            (Recovery::Hover, Rejected::Value(_) | Rejected::Unknown) => true,
            (Recovery::Hover, Rejected::Removal) => false,
            (Recovery::Lock, _) | (Recovery::Hover, Rejected::Check(_) | Rejected::Predicate) => {
                return Err(error);
            }
        };
        self.lose(u64::from(counted));
        self.changed = true;
        Ok(())
    }
}

fn skin_patch(profile: &mut NbtTag) -> bool {
    let NbtTag::Compound(profile) = profile else {
        return false;
    };
    let listed = profile.child_tags.len();
    profile
        .child_tags
        .retain(|(key, _)| !SKIN_PATCH.contains(&key.as_str()));
    profile.child_tags.len() != listed
}
