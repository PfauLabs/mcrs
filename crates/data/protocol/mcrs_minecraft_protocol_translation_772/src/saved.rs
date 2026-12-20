use alloc::string::ToString;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, Rejected, SHAPES_772, SHAPES_773, SavedSink, Shape, ShapeError,
    ShapeTable, walk_saved, walk_stack,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, Hovers, ObjectContent, full_key, int_or_hyphenated_uuid,
    substitute_entry,
};

use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_attribute_key::attribute_keys::{ATTRIBUTE_772, ATTRIBUTE_773};
use mcrs_minecraft_block_key::block_entity_type_keys::{
    BLOCK_ENTITY_TYPE_772, BLOCK_ENTITY_TYPE_773,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::{ENTITY_TYPE_772, ENTITY_TYPE_773};
use mcrs_minecraft_item_component_key::consume_effect_type_keys::{
    CONSUME_EFFECT_TYPE_772, CONSUME_EFFECT_TYPE_773,
};
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::{
    DATA_COMPONENT_PREDICATE_TYPE_772, DATA_COMPONENT_PREDICATE_TYPE_773,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_772, DATA_COMPONENT_TYPE_773, DataComponentType,
};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::registry_ids;

const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: int_or_hyphenated_uuid,
    atlases: &[],
    objects: ObjectContent::Literal,
};

fn older_names(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_772.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_772.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_772.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_772.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_772.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v772::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_772.names()),
        _ => None,
    }
}

fn newer_names(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_773.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_773.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_773.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_773.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_773.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v773::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_773.names()),
        _ => None,
    }
}

fn names(hop: Direction) -> KeyNames {
    match hop {
        Direction::Down => KeyNames(older_names),
        Direction::Up => KeyNames(newer_names),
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

pub(crate) fn debug_stick_node(hop: Direction, node: NodeId) -> bool {
    let input = tables(hop).input;
    let (order, component) = match hop {
        Direction::Down => (&DATA_COMPONENT_TYPE_773, DataComponentType::DebugStickState),
        Direction::Up => (&DATA_COMPONENT_TYPE_772, DataComponentType::DebugStickState),
    };
    let Some(component) = order.id_u16(component) else {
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
    let listed = state.child_tags.len();
    let mut renamed = false;
    state.child_tags.retain_mut(|(key, _)| {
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
    let lost = u64::try_from(listed.saturating_sub(state.child_tags.len())).unwrap_or(u64::MAX);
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

    fn lose(&mut self, count: u64) {
        self.lost = self.lost.saturating_add(count);
    }
}

impl SavedSink for Saved<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        if self.hop == Direction::Down {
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
        let own = DATA_COMPONENT_TYPE_772.key(u32::from(component.0));
        if self.hop == Direction::Down && own == Some(DataComponentType::Profile) {
            let removed = skin_patch(value);
            self.lose(u64::from(removed));
            self.changed |= removed;
        }
        let source = match self.hop {
            Direction::Down => own,
            Direction::Up => DATA_COMPONENT_TYPE_773.key(u32::from(component.0)),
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
                if DATA_COMPONENT_TYPE_772.key(u32::from(id)) == Some(DataComponentType::Lock) =>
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
