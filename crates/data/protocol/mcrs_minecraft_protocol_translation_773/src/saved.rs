use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::{
    KeyNames, NameTable, NodeId, SHAPES_773, SHAPES_774, ShapeError, ShapeTable,
};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_saved};
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_rules::same_key;
use mcrs_minecraft_protocol_translation_rules::{
    EntryChange, HoverItem, Hovers, ObjectContent, any_uuid, apply_block_rules, item_components,
    substitute_entry,
};

use crate::body::{self, ATLASES, WALK, components_down, predicates_down, substitute_atlas};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema, names_773, names_774};

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_9);
const ATLAS: &str = "atlas";
const PREDICATES: &str = "predicates";
const LOCK: &str = "minecraft:lock";

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_9),
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &ATLASES,
    objects: ObjectContent::Keep,
};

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
        let mut proof = Proof {
            lost: 0,
            source: hovers.layouts.map(|pair| pair.newer),
        };
        walk_saved(SHAPES_774, node, tag, &KeyNames(names_774), &mut proof)?;
        sink.lost = proof.lost;
        sink.changed = proof.lost > 0;
        walk_saved(SHAPES_773, root, tag, &KeyNames(names_773), &mut sink)?;
    } else {
        let mut up = Up {
            changed: false,
            source: hovers.layouts.map(|pair| pair.newer),
        };
        walk_saved(SHAPES_774, root, tag, &KeyNames(names_774), &mut up)?;
        sink.changed = up.changed;
    }
    Ok(Walked {
        changed: sink.changed,
        lost: sink.lost,
    })
}

struct Proof {
    lost: u64,
    source: Option<&'static Layouts>,
}

impl SavedSink for Proof {
    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let lock = matches!(
            key,
            Rejected::Value(ComponentType(id))
                if self.source.and_then(|layouts| layouts.component_type(u32::from(id)))
                    == Some(DataComponentType::Lock)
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

impl Saved<'_> {
    fn target_component(&self, component: ComponentType) -> Option<DataComponentType> {
        self.hovers
            .layouts
            .and_then(|pair| pair.older.component_type(u32::from(component.0)))
    }
}

impl SavedSink for Saved<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        match substitute_entry(table, name, &KEY_SUBSTITUTES, OLDER) {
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
        if self.target_component(component) == Some(DataComponentType::Consumable) {
            self.changed |= body::animation(value);
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        let counted = match key {
            Rejected::Unknown | Rejected::Check(_) => true,
            Rejected::Value(ComponentType(id))
                if self.target_component(ComponentType(id)) == Some(DataComponentType::Lock) =>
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

struct Up {
    changed: bool,
    source: Option<&'static Layouts>,
}

impl SavedSink for Up {
    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        if self
            .source
            .and_then(|layouts| layouts.component_type(u32::from(component.0)))
            == Some(DataComponentType::Consumable)
        {
            self.changed |= body::animation_up(value);
        }
        Ok(())
    }
}

pub(crate) fn compound_keys(hovers: &Hovers, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let mut degraded = item_components(compound, |item, components| {
        components_down(hovers.layouts, item, components)
    });
    compound.child_tags.retain_mut(|(name, child)| {
        if same_key(LOCK, name) {
            let lost = lock_down(hovers, child);
            degraded = degraded.saturating_add(lost.unwrap_or(1));
            return lost.is_some();
        }
        if let NbtTag::Compound(predicates) = child
            && name == PREDICATES
        {
            degraded = degraded.saturating_add(predicates_down(hovers.layouts, predicates));
        }
        if let NbtTag::String(atlas) = child
            && name == ATLAS
        {
            substitute_atlas(atlas);
            return true;
        }
        degraded = degraded
            .saturating_add(WALK.child(name, child, &mut |inner| compound_keys(hovers, inner)));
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
    WALK.tag(tag, (), &mut |compound| compound_keys(hovers, compound))
}

fn hover_item(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |id, components| {
        components_down(hovers.layouts, id, components)
            .saturating_add(compound_keys(hovers, components))
    })
}
