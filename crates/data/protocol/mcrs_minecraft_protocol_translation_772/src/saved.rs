use alloc::string::ToString;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, Rejected, SHAPES_772, SHAPES_773, SavedSink, Shape, ShapeError,
    ShapeTable, walk_saved, walk_stack,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, Hovers, ObjectContent, full_key, substitute_entry,
};

use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_protocol_translation_core::registry_ids::{v772 as older, v773 as newer};

const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const UUID_INTS: usize = 4;
const UUID_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
const UUID_SEPARATOR: char = '-';

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid,
    atlases: &[],
    objects: ObjectContent::Literal,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hop {
    Down,
    Up,
}

fn names(hop: Hop) -> KeyNames {
    match hop {
        Hop::Down => KeyNames(older_keys),
        Hop::Up => KeyNames(newer_keys),
    }
}

fn older_keys(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(&older::attribute::KEYS),
        NameTable::BlockEntityType => Some(&older::block_entity_type::KEYS),
        NameTable::ConsumeEffectType => Some(&older::consume_effect_type::KEYS),
        NameTable::DataComponentPredicateType => Some(&older::data_component_predicate_type::KEYS),
        NameTable::DataComponentType => Some(&older::data_component_type::KEYS),
        NameTable::DecoratedPotPattern => Some(&older::decorated_pot_pattern::KEYS),
        NameTable::EntityType => Some(&older::entity_type::KEYS),
        _ => None,
    }
}

fn newer_keys(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(&newer::attribute::KEYS),
        NameTable::BlockEntityType => Some(&newer::block_entity_type::KEYS),
        NameTable::ConsumeEffectType => Some(&newer::consume_effect_type::KEYS),
        NameTable::DataComponentPredicateType => Some(&newer::data_component_predicate_type::KEYS),
        NameTable::DataComponentType => Some(&newer::data_component_type::KEYS),
        NameTable::DecoratedPotPattern => Some(&newer::decorated_pot_pattern::KEYS),
        NameTable::EntityType => Some(&newer::entity_type::KEYS),
        _ => None,
    }
}

pub(crate) struct Tables {
    pub(crate) input: ShapeTable<'static>,
    pub(crate) output: ShapeTable<'static>,
}

pub(crate) fn tables(hop: Hop) -> Tables {
    match hop {
        Hop::Down => Tables {
            input: SHAPES_773,
            output: SHAPES_772,
        },
        Hop::Up => Tables {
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

pub(crate) fn debug_stick_node(hop: Hop, node: NodeId) -> bool {
    let input = tables(hop).input;
    let component = match hop {
        Hop::Down => newer::data_component_type::DEBUG_STICK_STATE,
        Hop::Up => older::data_component_type::DEBUG_STICK_STATE,
    };
    let root = input.component_root(ComponentType(component));
    matches!(root.and_then(|root| input.node(root)), Some(Shape::SavedNbt(inner)) if *inner == node)
}

pub(crate) fn debug_stick(hop: Hop, state: &mut NbtTag) -> Walked {
    let NbtTag::Compound(state) = state else {
        return Walked {
            changed: false,
            lost: 0,
        };
    };
    let listed = state.child_tags.len();
    let mut renamed = false;
    state.child_tags.retain_mut(|(key, _)| {
        let full = full_key(key);
        let rename = KEY_RENAMES
            .iter()
            .filter(|row| row.registry == BLOCK)
            .find_map(|row| match hop {
                Hop::Down => (row.substitute == full).then_some(row.key),
                Hop::Up => (row.key == full).then_some(row.substitute),
            });
        if let Some(rename) = rename {
            *key = rename.to_string();
            renamed = true;
            return true;
        }
        hop == Hop::Up
            || !KEY_SUBSTITUTES
                .iter()
                .any(|row| row.registry == BLOCK && row.key == full)
    });
    let lost = u64::try_from(listed.saturating_sub(state.child_tags.len())).unwrap_or(u64::MAX);
    Walked {
        changed: renamed || lost > 0,
        lost,
    }
}

pub(crate) fn walk(
    hovers: &Hovers,
    hop: Hop,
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
    let mut sink = Saved::new(hovers, Hop::Down, Recovery::Hover);
    let walked = walk_stack(SHAPES_772, &mut stack, &names(Hop::Down), &mut sink);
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
    hop: Hop,
    recovery: Recovery,
    changed: bool,
    lost: u64,
}

impl<'h> Saved<'h> {
    fn new(hovers: &'h Hovers, hop: Hop, recovery: Recovery) -> Self {
        Self {
            hovers,
            hop,
            recovery,
            changed: false,
            lost: 0,
        }
    }

    fn lose(&mut self, count: u64) {
        self.lost = self.lost.saturating_add(count);
    }
}

impl SavedSink for Saved<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        if self.hop == Hop::Down {
            let change = substitute_entry(table, name, &KEY_SUBSTITUTES, &SOURCE_ONLY_SOUNDS);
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
        if self.hop == Hop::Up {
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
        if self.hop == Hop::Down && component.0 == older::data_component_type::PROFILE {
            let removed = skin_patch(value);
            self.lose(u64::from(removed));
            self.changed |= removed;
        }
        let debug_stick_state = match self.hop {
            Hop::Down => older::data_component_type::DEBUG_STICK_STATE,
            Hop::Up => newer::data_component_type::DEBUG_STICK_STATE,
        };
        if component.0 == debug_stick_state {
            let walked = debug_stick(self.hop, value);
            self.lose(walked.lost);
            self.changed |= walked.changed;
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let counted = match (self.recovery, key) {
            (_, Rejected::Value(ComponentType(older::data_component_type::LOCK))) => true,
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

fn uuid(value: Option<&NbtTag>) -> bool {
    match value {
        Some(NbtTag::IntArray(ints)) => ints.len() == UUID_INTS,
        Some(NbtTag::List(ints)) => {
            ints.len() == UUID_INTS && ints.iter().all(|int| matches!(int, NbtTag::Int(_)))
        }
        Some(NbtTag::String(text)) => hyphenated(text),
        _ => false,
    }
}

fn hyphenated(text: &str) -> bool {
    let mut groups = text.split(UUID_SEPARATOR);
    let sized = UUID_GROUPS.iter().all(|size| {
        groups.next().is_some_and(|group| {
            group.len() == *size && group.bytes().all(|digit| digit.is_ascii_hexdigit())
        })
    });
    sized && groups.next().is_none()
}
