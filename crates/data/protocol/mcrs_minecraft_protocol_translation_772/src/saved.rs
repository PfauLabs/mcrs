use alloc::string::ToString;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, SHAPES_772, SHAPES_773, Shape, ShapeError, ShapeTable,
};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_saved, walk_stack};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, Hovers, ObjectContent, full_key, retain_counted, substitute_entry,
};
use mcrs_minecraft_text::parse_hyphenated_uuid;

use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema, names_772, names_773};

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_7);
const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const UUID_INTS: usize = 4;

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_7),
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: int_or_hyphenated_uuid,
    atlases: &[],
    objects: ObjectContent::Literal,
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

fn names(hop: Direction) -> KeyNames {
    match hop {
        Direction::Down => KeyNames(names_772),
        Direction::Up => KeyNames(names_773),
    }
}

pub(crate) struct Tables {
    pub(crate) input: ShapeTable<'static>,
    pub(crate) output: ShapeTable<'static>,
}

pub(crate) fn tables(hop: Direction) -> Tables {
    match hop {
        Direction::Down => Tables {
            input: SHAPES_773,
            output: SHAPES_772,
        },
        Direction::Up => Tables {
            input: SHAPES_772,
            output: SHAPES_773,
        },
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

pub(crate) fn debug_stick_node(hovers: &Hovers, hop: Direction, node: NodeId) -> bool {
    let input = tables(hop).input;
    let Some(pair) = hovers.layouts else {
        return false;
    };
    let source = match hop {
        Direction::Down => pair.newer,
        Direction::Up => pair.older,
    };
    let Some(component) = source.component_id(DataComponentType::DebugStickState) else {
        return false;
    };
    let root = input.component_root(ComponentType(component));
    matches!(root.and_then(|root| input.node(root)), Some(Shape::SavedNbt(inner)) if *inner == node)
}

pub(crate) fn debug_stick(hop: Direction, state: &mut NbtTag) -> Walked {
    let NbtTag::Compound(state) = state else {
        return Walked {
            changed: false,
            lost: 0,
        };
    };
    let mut renamed = false;
    let lost = retain_counted(&mut state.child_tags, |(key, _)| {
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
            return true;
        }
        hop == Direction::Up
            || !KEY_SUBSTITUTES
                .iter()
                .any(|row| row.registry == BLOCK && row.key == full)
    });
    Walked {
        changed: renamed || lost > 0,
        lost,
    }
}

pub(crate) fn walk(
    hovers: &Hovers,
    hop: Direction,
    node: NodeId,
    tag: &mut NbtTag,
) -> Result<Walked, ShapeError> {
    let mut sink = Saved::new(hovers, hop, Recovery::Lock);
    walk_saved(tables(hop).output, node, tag, &names(hop), &mut sink)?;
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
}

fn hover_item(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    let mut stack = NbtTag::Compound(core::mem::replace(item, NbtCompound::new()));
    let mut sink = Saved::new(hovers, Direction::Down, Recovery::Hover);
    let walked = walk_stack(SHAPES_772, &mut stack, &names(Direction::Down), &mut sink);
    if let NbtTag::Compound(walked) = stack {
        *item = walked;
    }
    match walked {
        Ok(()) => HoverItem::Kept(sink.lost),
        Err(_) => HoverItem::Removed,
    }
}

struct Saved<'h> {
    hovers: &'h Hovers,
    hop: Direction,
    recovery: Recovery,
    changed: bool,
    lost: u64,
}

impl<'h> Saved<'h> {
    fn new(hovers: &'h Hovers, hop: Direction, recovery: Recovery) -> Self {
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
            (Recovery::Lock, _) | (Recovery::Hover, Rejected::Check(_)) => return Err(error),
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
