use mcrs_minecraft_item_shape::{NameTable, NodeId, ShapeError, Token};
use mcrs_minecraft_item_shape_codec::{SavedPlace, SavedSink, walk_saved};
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};

use crate::source_only::source_only_in;
use crate::stack::StackSplice;
use crate::text::{EntryChange, Hovers, substitute_entry};

#[must_use]
pub fn keeps_member(layouts: Option<LayoutPair>, table: NameTable, member: &NbtTag) -> bool {
    let NbtTag::String(key) = member else {
        return true;
    };
    table != NameTable::Attribute || !source_only_in(layouts, KeyTable::Attribute, key)
}

struct Sets<'h> {
    hovers: &'h Hovers,
    older: Option<Schema>,
    changed: bool,
    lost: u64,
}

impl SavedSink for Sets<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        let change = substitute_entry(table, name, self.hovers.keys, self.older);
        self.changed |= change != EntryChange::Kept;
        Ok(())
    }

    fn keeps(&mut self, table: NameTable, member: &NbtTag) -> bool {
        let kept = keeps_member(self.hovers.layouts, table, member);
        if !kept {
            self.changed = true;
            self.lost = self.lost.saturating_add(1);
        }
        kept
    }
}

pub fn nbt_sets_down<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    hovers: &Hovers,
    node: NodeId,
    nbt: Token<'a>,
) -> Result<(), ShapeError> {
    if core.direction() == Direction::Up {
        return Ok(());
    }
    let remaps = core.remaps();
    let (from, to) = (remaps.from, remaps.to);
    let Some((_, root)) = SavedPlace::of(from.stacks, to.stacks, node) else {
        return Ok(());
    };
    let mut tag = core.saved_tag(nbt)?;
    let mut sets = Sets {
        hovers,
        older: Some(remaps.sound_event.to()),
        changed: false,
        lost: 0,
    };
    if walk_saved(to.stacks, root, &mut tag, to, &mut sets).is_err() {
        return Ok(());
    }
    core.count(sets.lost);
    if sets.changed {
        core.replace(nbt.at, nbt.rest, &tag)?;
    }
    Ok(())
}
