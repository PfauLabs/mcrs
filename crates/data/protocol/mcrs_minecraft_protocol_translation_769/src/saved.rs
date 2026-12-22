use alloc::string::{String, ToString};

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{NameTable, ShapeError};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_saved, walk_stack};
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::{Direction, Schema, source_only_sound};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, ObjectContent, any_uuid, apply_block_rules, direct_sound, full_key,
    substitute_entry, substitute_of,
};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::component_form;
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use crate::text::{self, Conversion, entity_type_up, take};

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_4);
const PAIR: Option<LayoutPair> = LayoutPair::above(PROTOCOL_1_21_4);
const PREDICATES: &str = "predicates";
pub(crate) const TEXT_FIELDS: [&str; 3] = ["description", "title", "author"];
const CUSTOM_DATA: [&str; 2] = ["custom_data", "minecraft:custom_data"];
const COUNT: &str = "count";
const SOUND_ID: &str = "sound_id";

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: PAIR,
    keys: &KEY_SUBSTITUTES,
    item: item_down,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: Some(text::events_down),
};

pub(crate) fn text_up(text: &mut NbtTag) -> u64 {
    text::up(text, item_up)
}

pub(crate) fn json(text: &mut NbtTag) -> u64 {
    text::to_json(&HOVERS, text).lost()
}

fn item_down(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    hover_item(item, Side::Down(hovers))
}

fn item_up(item: &mut NbtCompound) -> HoverItem {
    hover_item(item, Side::Up)
}

pub(crate) fn lock_down(hovers: &Hovers, lock: &mut NbtTag) -> Conversion {
    walked_lock(lock, Side::Down(hovers))
}

pub(crate) fn lock_up(lock: &mut NbtTag) -> Conversion {
    walked_lock(lock, Side::Up)
}

fn hover_item(item: &mut NbtCompound, side: Side<'_>) -> HoverItem {
    let Some(pair) = PAIR else {
        return HoverItem::Removed;
    };
    let mut stack = NbtTag::Compound(core::mem::take(item));
    let mut keys = Keys::new(pair, side);
    let source = keys.source();
    let walked = walk_stack(source.stacks, &mut stack, source, &mut keys);
    let lost = keys.lost;
    let NbtTag::Compound(mut stack) = stack else {
        return HoverItem::Removed;
    };
    if walked.is_err() {
        return HoverItem::Removed;
    }
    let changed = component_form::stack(pair, side.direction(), &mut stack);
    *item = stack;
    HoverItem::Kept(lost.saturating_add(changed))
}

fn walked_lock(lock: &mut NbtTag, side: Side<'_>) -> Conversion {
    let (Some(pair), NbtTag::Compound(predicate)) = (PAIR, &mut *lock) else {
        return Conversion::Failed;
    };
    let tests = predicate
        .child_tags
        .iter()
        .position(|(name, _)| name == PREDICATES)
        .zip(take(predicate, PREDICATES));
    let mut keys = Keys::new(pair, side);
    let source = keys.source();
    let node = source
        .component_id(DataComponentType::Lock)
        .and_then(|id| source.stacks.component_root(ComponentType(id)));
    let Some(node) = node else {
        return Conversion::Failed;
    };
    if walk_saved(source.stacks, node, lock, source, &mut keys).is_err() {
        return Conversion::Failed;
    }
    let changed = component_form::lock(pair, side.direction(), lock);
    if let (Some((at, tests)), NbtTag::Compound(predicate)) = (tests, lock) {
        let mut walked = core::mem::take(&mut predicate.child_tags).into_iter();
        let fields = &mut predicate.child_tags;
        fields.extend(walked.by_ref().take(at));
        fields.push((PREDICATES.to_string(), tests));
        fields.extend(walked);
    }
    Conversion::Done(keys.lost.saturating_add(changed))
}

pub(crate) fn compound(compound: &mut NbtCompound) -> u64 {
    if is_stack(compound) {
        return stack(compound);
    }
    apply_block_rules(compound, &BLOCK_RULES);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        if !CUSTOM_DATA.contains(&name.as_str()) && !TEXT_FIELDS.contains(&name.as_str()) {
            lost = lost.saturating_add(value(name, child));
        }
    }
    lost
}

fn value(name: &str, tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(inner) => compound(inner),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |lost, element| {
            lost.saturating_add(value(name, element))
        }),
        NbtTag::String(key) => {
            if let Some(direct) = key_reference(name, key) {
                *tag = direct;
            }
            0
        }
        _ => 0,
    }
}

fn key_reference(name: &str, key: &mut String) -> Option<NbtTag> {
    let full = full_key(key);
    if let Some(substitute) = substitute_of(&KEY_SUBSTITUTES, &full) {
        *key = substitute.into();
        return None;
    }
    let direct = name != SOUND_ID && OLDER.is_some_and(|older| source_only_sound(older, &full));
    direct.then(|| direct_sound(full))
}

fn is_stack(compound: &NbtCompound) -> bool {
    let counted = matches!(
        compound.get(COUNT),
        Some(NbtTag::Byte(_) | NbtTag::Short(_) | NbtTag::Int(_) | NbtTag::Long(_))
    );
    let items = PAIR.and_then(|pair| pair.newer.items);
    counted
        && compound
            .get_string(ID)
            .zip(items)
            .is_some_and(|(id, items)| items.id_of(&full_key(id)).is_some())
}

pub(crate) fn stack(stack: &mut NbtCompound) -> u64 {
    let source = stack.clone();
    match item_down(&HOVERS, stack) {
        HoverItem::Kept(lost) => lost,
        HoverItem::Removed => {
            *stack = source;
            stack.child_tags.retain(|(name, _)| name != COMPONENTS);
            1
        }
    }
}

#[derive(Clone, Copy)]
enum Side<'h> {
    Down(&'h Hovers),
    Up,
}

impl Side<'_> {
    fn direction(self) -> Direction {
        match self {
            Side::Down(_) => Direction::Down,
            Side::Up => Direction::Up,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextForm {
    Json,
    Nbt,
}

struct Keys<'h> {
    pair: LayoutPair,
    side: Side<'h>,
    texts: TextForm,
    lost: u64,
}

impl<'h> Keys<'h> {
    fn new(pair: LayoutPair, side: Side<'h>) -> Self {
        Self {
            pair,
            side,
            texts: TextForm::Nbt,
            lost: 0,
        }
    }

    fn source(&self) -> &'static Layouts {
        match self.side {
            Side::Down(_) => self.pair.newer,
            Side::Up => self.pair.older,
        }
    }
}

impl SavedSink for Keys<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        match (self.side, name) {
            (Side::Down(_), name) => {
                let _ = substitute_entry(table, name, &KEY_SUBSTITUTES, OLDER);
            }
            (Side::Up, NbtTag::String(key)) if table == NameTable::EntityType => {
                entity_type_up(key);
            }
            (Side::Up, _) => {}
        }
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        let lost = match (self.side, self.texts) {
            (Side::Down(hovers), TextForm::Json) => match text::to_json(hovers, text) {
                Conversion::Done(lost) => lost,
                Conversion::Failed => return Err(ShapeError::Malformed),
            },
            (Side::Down(hovers), TextForm::Nbt) => hovers.tree(text),
            (Side::Up, TextForm::Json) => text::from_json(text),
            (Side::Up, TextForm::Nbt) => text::up(text, item_up),
        };
        self.lost = self.lost.saturating_add(lost);
        Ok(())
    }

    fn component(&mut self, component: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        self.texts = match self.source().component_type(u32::from(component.0)) {
            Some(
                DataComponentType::CustomName
                | DataComponentType::ItemName
                | DataComponentType::Lore
                | DataComponentType::WrittenBookContent,
            ) => TextForm::Json,
            _ => TextForm::Nbt,
        };
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, _: ShapeError) -> Result<(), ShapeError> {
        self.lost = self
            .lost
            .saturating_add(u64::from(key != Rejected::Removal));
        Ok(())
    }
}
