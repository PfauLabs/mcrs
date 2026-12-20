use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, Rejected, SHAPES_773, SHAPES_774, SavedSink, ShapeError,
    ShapeTable, walk_saved,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, Hovers, ObjectContent, any_uuid, apply_block_rules, substitute_entry,
};

use crate::body::{
    self, ATLASES, Nested, child_sound, components_down, item_components, predicates_down,
    same_key, string, substitute_atlas,
};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_protocol_translation_core::registry_ids::{v773 as older, v774 as newer};

const SOUND_ID: &str = "sound_id";
const ATLAS: &str = "atlas";
const PREDICATES: &str = "predicates";
const LOCK: &str = "minecraft:lock";

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &ATLASES,
    objects: ObjectContent::Keep,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hop {
    Down,
    Up,
}

pub(crate) struct Walked {
    pub(crate) changed: bool,
    pub(crate) lost: u64,
}

pub(crate) const fn tables(hop: Hop) -> (ShapeTable<'static>, ShapeTable<'static>) {
    match hop {
        Hop::Down => (SHAPES_774, SHAPES_773),
        Hop::Up => (SHAPES_773, SHAPES_774),
    }
}

pub(crate) fn walk(
    hovers: &Hovers,
    hop: Hop,
    node: NodeId,
    root: NodeId,
    tag: &mut NbtTag,
) -> Result<Walked, ShapeError> {
    let mut sink = Saved {
        hovers,
        changed: false,
        lost: 0,
    };
    if hop == Hop::Down {
        let mut proof = Proof::default();
        walk_saved(SHAPES_774, node, tag, &KeyNames(newer_keys), &mut proof)?;
        sink.lost = proof.lost;
        sink.changed = proof.lost > 0;
        walk_saved(SHAPES_773, root, tag, &KeyNames(older_keys), &mut sink)?;
    } else {
        let mut up = Up::default();
        walk_saved(SHAPES_774, root, tag, &KeyNames(newer_keys), &mut up)?;
        sink.changed = up.changed;
    }
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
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

#[derive(Default)]
struct Proof {
    lost: u64,
}

impl SavedSink for Proof {
    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        if key != Rejected::Value(ComponentType(newer::data_component_type::LOCK)) {
            return Err(error);
        }
        self.lost = self.lost.saturating_add(1);
        Ok(())
    }
}

struct Saved<'h> {
    hovers: &'h Hovers,
    changed: bool,
    lost: u64,
}

impl SavedSink for Saved<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        match substitute_entry(table, name, &KEY_SUBSTITUTES, &SOURCE_ONLY_SOUNDS) {
            EntryChange::Kept => {}
            EntryChange::Substituted => self.changed = true,
            EntryChange::Direct => {
                self.changed = true;
                self.lost = self.lost.saturating_add(1);
            }
        }
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        let before = text.clone();
        let degraded = self.hovers.tree(text);
        self.lost = self.lost.saturating_add(degraded);
        self.changed |= *text != before;
        Ok(())
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        if component.0 == older::data_component_type::CONSUMABLE {
            self.changed |= body::animation(value);
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let counted = match key {
            Rejected::Unknown
            | Rejected::Check(_)
            | Rejected::Value(ComponentType(older::data_component_type::LOCK)) => true,
            Rejected::Removal => false,
            Rejected::Value(_) => return Err(error),
        };
        self.lost = self.lost.saturating_add(u64::from(counted));
        self.changed = true;
        Ok(())
    }
}

#[derive(Default)]
struct Up {
    changed: bool,
}

impl SavedSink for Up {
    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        if component.0 == newer::data_component_type::CONSUMABLE {
            self.changed |= body::animation_up(value);
        }
        Ok(())
    }
}

pub(crate) fn compound_keys(hovers: &Hovers, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let mut degraded = item_components(compound);
    compound.child_tags.retain_mut(|(name, child)| {
        if same_key(LOCK, name) {
            let lost = lock_down(hovers, child);
            degraded = degraded.saturating_add(lost.unwrap_or(1));
            return lost.is_some();
        }
        if let NbtTag::Compound(predicates) = child
            && name == PREDICATES
        {
            degraded = degraded.saturating_add(predicates_down(predicates));
        }
        let nested = match child {
            NbtTag::String(_) if name == SOUND_ID => Nested::from(0),
            NbtTag::String(atlas) if name == ATLAS => {
                substitute_atlas(atlas);
                Nested::from(0)
            }
            NbtTag::String(key) => string(key, child_sound(key)),
            _ => Nested::from(keys(hovers, child)),
        };
        if let Some(direct) = nested.direct {
            *child = direct;
        }
        degraded = degraded.saturating_add(nested.degraded);
        true
    });
    degraded
}

fn lock_down(hovers: &Hovers, lock: &mut NbtTag) -> Option<u64> {
    let node = SHAPES_774.root_node(ITEM_PREDICATE_ROOT)?;
    let root = SHAPES_773.root_node(ITEM_PREDICATE_ROOT)?;
    walk(hovers, Hop::Down, node, root, lock)
        .ok()
        .map(|walked| walked.lost)
}

pub(crate) fn keys(hovers: &Hovers, tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(hovers, compound),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |degraded, child| {
            let nested = match child {
                NbtTag::String(key) => {
                    let sound = child_sound(key);
                    string(key, sound)
                }
                _ => Nested::from(keys(hovers, child)),
            };
            if let Some(direct) = nested.direct {
                *child = direct;
            }
            degraded.saturating_add(nested.degraded)
        }),
        NbtTag::String(key) => {
            let sound = child_sound(key);
            let nested = string(key, sound);
            if let Some(direct) = nested.direct {
                *tag = direct;
            }
            nested.degraded
        }
        _ => 0,
    }
}

fn hover_item(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |id, components| {
        components_down(id, components).saturating_add(compound_keys(hovers, components))
    })
}
