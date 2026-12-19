use alloc::format;
use alloc::string::ToString;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::{
    NameLookup, NameTable, NodeId, Rejected, SHAPES_772, SHAPES_773, SavedSink, ShapeError,
    walk_saved, walk_stack,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::{HoverItem, direct_sound};
use mcrs_minecraft_resource::ResourceLocation;

use crate::body;
use crate::data::registry_ids::v772 as older;
use crate::data::{KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};

const NAMESPACE: &str = "minecraft:";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];

pub(crate) struct Names;

impl NameLookup for Names {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let at = keys(table)?.iter().position(|key| name == *key)?;
        u16::try_from(at).ok()
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let key = keys(table)?.get(usize::from(id))?;
        ResourceLocation::read(key).ok()
    }
}

fn keys(table: NameTable) -> Option<&'static [&'static str]> {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Lock,
    Predicate,
}

impl Place {
    pub(crate) fn of(node: NodeId) -> Option<(Self, NodeId)> {
        if SHAPES_773.root_node(ITEM_PREDICATE_ROOT) == Some(node) {
            return Some((Self::Lock, SHAPES_772.root_node(ITEM_PREDICATE_ROOT)?));
        }
        let count = u16::try_from(SHAPES_773.predicate_count()).ok()?;
        let predicate = (0..count).find(|at| SHAPES_773.predicate_root(*at) == Some(node))?;
        Some((Self::Predicate, SHAPES_772.predicate_root(predicate)?))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recovery {
    Lock,
    Hover,
}

pub(crate) struct Walked {
    pub(crate) changed: bool,
    pub(crate) degraded: u64,
}

pub(crate) fn walk(node: NodeId, tag: &mut NbtTag) -> Result<Walked, ShapeError> {
    let mut sink = Saved::new(Recovery::Lock);
    walk_saved(SHAPES_772, node, tag, &Names, &mut sink)?;
    Ok(Walked {
        changed: sink.changed,
        degraded: sink.degraded,
    })
}

pub(crate) fn hover_item(item: &mut NbtCompound) -> HoverItem {
    let mut stack = NbtTag::Compound(core::mem::replace(item, NbtCompound::new()));
    let mut sink = Saved::new(Recovery::Hover);
    let walked = walk_stack(SHAPES_772, &mut stack, &Names, &mut sink);
    if let NbtTag::Compound(walked) = stack {
        *item = walked;
    }
    match walked {
        Ok(()) => HoverItem::Kept(sink.degraded),
        Err(_) => HoverItem::Removed,
    }
}

struct Saved {
    recovery: Recovery,
    changed: bool,
    degraded: u64,
}

impl Saved {
    fn new(recovery: Recovery) -> Self {
        Self {
            recovery,
            changed: false,
            degraded: 0,
        }
    }

    fn degrade(&mut self, count: u64) {
        self.degraded = self.degraded.saturating_add(count);
    }
}

impl SavedSink for Saved {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        let NbtTag::String(key) = name else {
            return Ok(());
        };
        let full = if key.contains(':') {
            key.clone()
        } else {
            format!("{NAMESPACE}{key}")
        };
        if table == NameTable::SoundEvent
            && SOURCE_ONLY_SOUNDS.binary_search(&full.as_str()).is_ok()
        {
            *name = direct_sound(full);
            self.changed = true;
            return Ok(());
        }
        let registry = table.registry();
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
        let before = text.clone();
        let degraded = body::HOVERS.tree(text);
        self.degrade(degraded);
        self.changed |= *text != before;
        Ok(())
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        if component.0 == older::data_component_type::PROFILE {
            let removed = skin_patch(value);
            self.degrade(u64::from(removed));
            self.changed |= removed;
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
        self.degrade(u64::from(counted));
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
