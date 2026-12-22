use alloc::string::ToString;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{NameTable, ShapeError};
use mcrs_minecraft_item_shape_codec::{Rejected, SavedSink, walk_saved, walk_stack};
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{HoverItem, Hovers, substitute_entry};

use crate::component_form;
use crate::data::KEY_SUBSTITUTES;
use crate::event;
use crate::potion::entity_type_up;
use crate::text;

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_4);
const PAIR: Option<LayoutPair> = LayoutPair::above(PROTOCOL_1_21_4);
const PREDICATES: &str = "predicates";

pub(crate) fn item_down(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    hover_item(item, Side::Down(hovers))
}

pub(crate) fn item_up(item: &mut NbtCompound) -> HoverItem {
    hover_item(item, Side::Up)
}

pub(crate) fn lock_down(hovers: &Hovers, lock: &mut NbtTag) -> Result<u64, ShapeError> {
    walked_lock(lock, Side::Down(hovers))
}

pub(crate) fn lock_up(lock: &mut NbtTag) -> Result<u64, ShapeError> {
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

fn walked_lock(lock: &mut NbtTag, side: Side<'_>) -> Result<u64, ShapeError> {
    let pair = PAIR.ok_or(ShapeError::Malformed)?;
    let NbtTag::Compound(predicate) = lock else {
        return Err(ShapeError::Malformed);
    };
    let tests = predicate
        .child_tags
        .iter()
        .position(|(name, _)| name == PREDICATES)
        .zip(event::take(predicate, PREDICATES));
    let mut keys = Keys::new(pair, side);
    let source = keys.source();
    let node = source
        .component_id(DataComponentType::Lock)
        .and_then(|id| source.stacks.component_root(ComponentType(id)))
        .ok_or(ShapeError::Malformed)?;
    walk_saved(source.stacks, node, lock, source, &mut keys)?;
    let changed = component_form::lock(pair, side.direction(), lock);
    if let (Some((at, tests)), NbtTag::Compound(predicate)) = (tests, lock) {
        let mut walked = core::mem::take(&mut predicate.child_tags).into_iter();
        let fields = &mut predicate.child_tags;
        fields.extend(walked.by_ref().take(at));
        fields.push((PREDICATES.to_string(), tests));
        fields.extend(walked);
    }
    Ok(keys.lost.saturating_add(changed))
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
            (Side::Down(hovers), TextForm::Json) => text::to_json(hovers, text)?,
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
