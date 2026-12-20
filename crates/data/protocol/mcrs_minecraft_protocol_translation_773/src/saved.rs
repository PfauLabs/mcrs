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
use mcrs_minecraft_protocol_translation_rules::{Nested, same_key, source_only_sound};

use crate::body::{
    self, ATLASES, components_down, item_components, predicates_down, string, substitute_atlas,
};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_attribute_key::attribute_keys::{ATTRIBUTE_773, ATTRIBUTE_774};
use mcrs_minecraft_block_key::block_entity_type_keys::{
    BLOCK_ENTITY_TYPE_773, BLOCK_ENTITY_TYPE_774,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::{ENTITY_TYPE_773, ENTITY_TYPE_774};
use mcrs_minecraft_item_component_key::consume_effect_type_keys::{
    CONSUME_EFFECT_TYPE_773, CONSUME_EFFECT_TYPE_774,
};
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::{
    DATA_COMPONENT_PREDICATE_TYPE_773, DATA_COMPONENT_PREDICATE_TYPE_774,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_773, DATA_COMPONENT_TYPE_774, DataComponentType,
};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::registry_ids;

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

fn older_names(table: NameTable) -> Option<&'static [&'static str]> {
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

fn newer_names(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_774.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_774.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_774.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_774.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_774.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v774::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_774.names()),
        _ => None,
    }
}

pub(crate) struct Walked {
    pub(crate) changed: bool,
    pub(crate) lost: u64,
}

pub(crate) const fn tables(hop: Direction) -> (ShapeTable<'static>, ShapeTable<'static>) {
    match hop {
        Direction::Down => (SHAPES_774, SHAPES_773),
        Direction::Up => (SHAPES_773, SHAPES_774),
    }
}

pub(crate) fn walk(
    hovers: &Hovers,
    hop: Direction,
    node: NodeId,
    root: NodeId,
    tag: &mut NbtTag,
) -> Result<Walked, ShapeError> {
    let mut sink = Saved {
        hovers,
        changed: false,
        lost: 0,
    };
    if hop == Direction::Down {
        let mut proof = Proof::default();
        walk_saved(SHAPES_774, node, tag, &KeyNames(newer_names), &mut proof)?;
        sink.lost = proof.lost;
        sink.changed = proof.lost > 0;
        walk_saved(SHAPES_773, root, tag, &KeyNames(older_names), &mut sink)?;
    } else {
        let mut up = Up::default();
        walk_saved(SHAPES_774, root, tag, &KeyNames(newer_names), &mut up)?;
        sink.changed = up.changed;
    }
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
}

#[derive(Default)]
struct Proof {
    lost: u64,
}

impl SavedSink for Proof {
    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let lock = matches!(
            key,
            Rejected::Value(ComponentType(id))
                if DATA_COMPONENT_TYPE_774.key(u32::from(id)) == Some(DataComponentType::Lock)
        );
        if !lock {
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
        if DATA_COMPONENT_TYPE_773.key(u32::from(component.0))
            == Some(DataComponentType::Consumable)
        {
            self.changed |= body::animation(value);
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let counted = match key {
            Rejected::Unknown | Rejected::Check(_) => true,
            Rejected::Value(ComponentType(id))
                if DATA_COMPONENT_TYPE_773.key(u32::from(id)) == Some(DataComponentType::Lock) =>
            {
                true
            }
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
        if DATA_COMPONENT_TYPE_774.key(u32::from(component.0))
            == Some(DataComponentType::Consumable)
        {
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
            NbtTag::String(key) => string(key, source_only_sound(&SOURCE_ONLY_SOUNDS, key)),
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
    walk(hovers, Direction::Down, node, root, lock)
        .ok()
        .map(|walked| walked.lost)
}

pub(crate) fn keys(hovers: &Hovers, tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(hovers, compound),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |degraded, child| {
            let nested = match child {
                NbtTag::String(key) => {
                    let sound = source_only_sound(&SOURCE_ONLY_SOUNDS, key);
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
            let sound = source_only_sound(&SOURCE_ONLY_SOUNDS, key);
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
