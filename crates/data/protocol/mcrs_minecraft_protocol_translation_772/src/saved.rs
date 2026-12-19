use alloc::format;
use alloc::string::{String, ToString};

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, Rejected, SHAPES_772, SHAPES_773, SavedSink, Shape, ShapeError,
    ShapeTable, walk_saved, walk_stack,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::{HoverItem, direct_sound};

use crate::body;
use crate::data::registry_ids::{v772 as older, v773 as newer};
use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use crate::stack::Hop;

const NAMESPACE: &str = "minecraft:";
const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];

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

pub(crate) fn tables(hop: Hop) -> (ShapeTable<'static>, ShapeTable<'static>) {
    match hop {
        Hop::Down => (SHAPES_773, SHAPES_772),
        Hop::Up => (SHAPES_772, SHAPES_773),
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
    let (input, _) = tables(hop);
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

fn full_key(key: &str) -> String {
    if key.contains(':') {
        key.to_string()
    } else {
        format!("{NAMESPACE}{key}")
    }
}

pub(crate) fn walk(hop: Hop, node: NodeId, tag: &mut NbtTag) -> Result<Walked, ShapeError> {
    let mut sink = Saved::new(hop, Recovery::Lock);
    walk_saved(tables(hop).1, node, tag, &names(hop), &mut sink)?;
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
}

pub(crate) fn hover_item(item: &mut NbtCompound) -> HoverItem {
    let mut stack = NbtTag::Compound(core::mem::replace(item, NbtCompound::new()));
    let mut sink = Saved::new(Hop::Down, Recovery::Hover);
    let walked = walk_stack(SHAPES_772, &mut stack, &names(Hop::Down), &mut sink);
    if let NbtTag::Compound(walked) = stack {
        *item = walked;
    }
    match walked {
        Ok(()) => HoverItem::Kept(sink.lost),
        Err(_) => HoverItem::Removed,
    }
}

struct Saved {
    hop: Hop,
    recovery: Recovery,
    changed: bool,
    lost: u64,
}

impl Saved {
    fn new(hop: Hop, recovery: Recovery) -> Self {
        Self {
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

impl SavedSink for Saved {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        let NbtTag::String(key) = name else {
            return Ok(());
        };
        let full = full_key(key);
        let registry = table.registry();
        if self.hop == Hop::Up {
            if let Some(row) = KEY_RENAMES
                .iter()
                .find(|row| row.key == full && registry == row.registry)
            {
                *key = row.substitute.to_string();
                self.changed = true;
            }
            return Ok(());
        }
        if table == NameTable::SoundEvent
            && SOURCE_ONLY_SOUNDS.binary_search(&full.as_str()).is_ok()
        {
            *name = direct_sound(full);
            self.changed = true;
            return Ok(());
        }
        if let Some(row) = KEY_SUBSTITUTES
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
        let degraded = body::HOVERS.tree(text);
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
            (Recovery::Lock, _) => return Err(error),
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
