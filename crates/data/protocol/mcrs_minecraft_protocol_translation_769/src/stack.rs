use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::{
    CheckOnly, Cut, Field, IdForm, NameTable, NodeId, Patch, PatchEntry, Shape, ShapeError, Token,
    WireCheck, WireSink,
};
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Direction, Editor, MALFORMED, Malformed, Part, Remap, Remaps, RepeatedIds, TranslateError,
    id_set, mapped_id_set,
};
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Count, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, TrimPattern, mapped_component, no_prelude, slot_display,
    substitute_of,
};
use mcrs_minecraft_resource::ResourceLocation;

use crate::component_form::{debug_stick, ingredient, property, template};
use crate::data::{HIDDEN_DEFAULTS, KEY_RENAMES};
use crate::saved::{HOVERS, lock_down, lock_up, text_up};
use crate::text::Conversion;
use crate::tooltip::{
    Display, FLAGGED, HIDE_ADDITIONAL_TOOLTIP, HIDE_TOOLTIP, HiddenDefault, HiddenEntry, Types,
};

const INSTRUMENT: &str = "minecraft:instrument";
const ALLOWED_ENTITIES: &str = "allowed_entities";
const SADDLE_SLOT: i32 = 7;
const SADDLE_GROUP: i32 = 10;
const BODY_GROUP: i32 = 9;
const SHARED_EQUIPPABLE_FIELDS: usize = 8;
const SHARED_PREDICATE_FIELDS: usize = 3;
const BY_KEY: u8 = 0;

pub(crate) static RULES: StackRules = StackRules {
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Drop,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    displayed: StackForm::Stack,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules {
        repeated: RepeatedIds::Drop,
        trim_pattern: TrimPattern::Template,
    },
    text: |e, field| HOVERS.text(e, field),
};

pub(crate) fn advancements_tail(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let before = e.rest().len().checked_sub(1).ok_or(MALFORMED)?;
    e.bytes(before)?;
    let shows_message = e.read::<bool>()?;
    if !shows_message.value() {
        stacks.count(1);
    }
    e.remove(&shows_message)
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    let shapes = &core.remaps().from.stacks;
    let mut splice = Splice {
        core,
        values_left: None,
        uncounted: false,
        display: None,
        mentioned: Types::default(),
        ends: [None; FLAGGED.len()],
    };
    shapes.patch(input, level, &mut splice)?;
    match splice.core.direction() {
        Direction::Down => splice.close_down(),
        Direction::Up => splice.close_up(),
    }
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    values_left: Option<i32>,
    uncounted: bool,
    display: Option<Display>,
    mentioned: Types,
    ends: [Option<Part<'a, ()>>; FLAGGED.len()],
}

fn flag_of(component: DataComponentType) -> Option<usize> {
    FLAGGED.iter().position(|flagged| *flagged == component)
}

impl<'a> Splice<'_, '_, 'a, '_> {
    fn down(&self) -> bool {
        self.core.direction() == Direction::Down
    }

    fn malformed(&mut self) -> ShapeError {
        self.core.fail(TranslateError::Malformed(Malformed::Stack))
    }

    fn internal(&mut self) -> ShapeError {
        self.core.fail(TranslateError::Internal)
    }

    fn peek<T: Decode<'a>>(&mut self, mut input: &'a [u8]) -> Result<T, ShapeError> {
        T::decode(&mut input).map_err(|_| self.malformed())
    }

    fn reads_value(&mut self) -> bool {
        match self.values_left {
            Some(left) if left > 0 => {
                self.values_left = Some(left - 1);
                true
            }
            _ => false,
        }
    }

    fn component_down(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let is_value = self.reads_value();
        let id = u32::try_from(raw).map_err(|_| self.malformed())?;
        let key = self
            .core
            .remaps()
            .from
            .data_component_types
            .and_then(|order| order.key(id));
        match key {
            Some(DataComponentType::TooltipDisplay) => {
                if is_value {
                    self.display = Some(self.peek(token.rest)?);
                }
                self.uncounted = true;
                return Ok(Patch::Drop(raw));
            }
            Some(DataComponentType::Equippable)
                if is_value && self.peek::<VarInt>(token.rest)?.0 == SADDLE_SLOT =>
            {
                return Ok(Patch::Drop(raw));
            }
            Some(DataComponentType::Instrument)
                if is_value
                    && self.peek::<u8>(token.rest)? == BY_KEY
                    && self.instrument_id(token.rest)?.is_none() =>
            {
                return Ok(Patch::Drop(raw));
            }
            _ => {}
        }
        self.mentioned.insert(id);
        let patch = self.core.retarget_component(raw, token)?;
        self.uncounted = !is_value && patch == Patch::Drop(raw);
        Ok(patch)
    }

    fn component_up(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let is_value = self.reads_value();
        let remaps = self.core.remaps();
        let name = u32::try_from(raw)
            .ok()
            .and_then(|id| remaps.from.data_component_types?.name(id));
        let hidden = match name {
            Some(HIDE_TOOLTIP) => Display {
                hides_all: true,
                hidden: Types::default(),
            },
            Some(HIDE_ADDITIONAL_TOOLTIP) => Display {
                hides_all: false,
                hidden: Types::additional(remaps.to),
            },
            _ => return self.core.retarget_component(raw, token),
        };
        if is_value {
            self.hide(hidden);
        }
        self.uncounted = true;
        Ok(Patch::Drop(raw))
    }

    fn hide(&mut self, more: Display) {
        let display = self.display.get_or_insert_default();
        display.hides_all |= more.hides_all;
        display.hidden = display.hidden.with(more.hidden);
    }

    fn close_down(mut self) -> Result<(), ShapeError> {
        let remaps = self.core.remaps();
        let (Some(newer), Some(older)) = (
            remaps.from.data_component_types,
            remaps.to.data_component_types,
        ) else {
            return Err(self.internal());
        };
        let display = self.display.unwrap_or_default();
        let additional = Types::additional(remaps.from);
        for (name, hides) in [
            (HIDE_TOOLTIP, display.hides_all),
            (HIDE_ADDITIONAL_TOOLTIP, display.hidden.meets(additional)),
        ] {
            if hides {
                let id = older
                    .id_of(ResourceLocation::split_unchecked(name))
                    .ok_or_else(|| self.internal())?;
                let id = self.core.var_int(id)?;
                self.core.add_entry(&id)?;
            }
        }
        let mut flagged = Types::default();
        for (component, end) in FLAGGED.into_iter().zip(self.ends) {
            let id = newer.id(component).ok_or_else(|| self.internal())?;
            flagged.insert(id);
            let hidden = display.hidden.contains(id);
            if let Some(end) = end {
                self.core.insert(&end, &!hidden)?;
            } else if hidden && !self.mentioned.contains(id) {
                self.hide_default(component)?;
            }
        }
        for id in display.hidden.without(additional).without(flagged).iter() {
            if remaps.data_component_type.get(id).is_some() {
                self.core.count(1);
            }
        }
        Ok(())
    }

    fn hide_default(&mut self, component: DataComponentType) -> Result<(), ShapeError> {
        let remaps = self.core.remaps();
        let entry = self
            .core
            .item()
            .and_then(|item| remaps.item.get(item))
            .and_then(|item| HiddenDefault::value_of(&HIDDEN_DEFAULTS, item, component))
            .and_then(|default| HiddenEntry::of(remaps.to, component, default));
        match entry {
            Some(entry) => self.core.add_entry(&entry),
            None => Ok(()),
        }
    }

    fn close_up(mut self) -> Result<(), ShapeError> {
        let Some(display) = self
            .display
            .filter(|display| display.hides_all || !display.hidden.is_empty())
        else {
            return Ok(());
        };
        let id = self
            .core
            .remaps()
            .to
            .data_component_types
            .and_then(|order| order.id(DataComponentType::TooltipDisplay))
            .ok_or_else(|| self.internal())?;
        let id = self.core.var_int(id)?;
        self.core.add_entry(&(id, display))
    }

    fn flag(
        &mut self,
        component: DataComponentType,
        input: &mut &'a [u8],
    ) -> Result<(), ShapeError> {
        let Some(index) = flag_of(component) else {
            return Ok(());
        };
        if self.down() {
            let end = self.core.field(input, input)?;
            let Some(slot) = self.ends.get_mut(index) else {
                return Err(self.internal());
            };
            return match slot.replace(end) {
                None => Ok(()),
                Some(_) => Err(self.malformed()),
            };
        }
        let shown = self.core.edit(input, |e| {
            let shown = e.read::<bool>()?;
            e.remove(&shown)?;
            Ok(*shown.value())
        })?;
        if !shown {
            let id = self
                .core
                .remaps()
                .to
                .data_component_types
                .and_then(|order| order.id(component))
                .ok_or_else(|| self.internal())?;
            let mut hidden = Types::default();
            hidden.insert(id);
            self.hide(Display {
                hides_all: false,
                hidden,
            });
        }
        Ok(())
    }

    fn instrument_id(&mut self, value: &'a [u8]) -> Result<Option<u32>, ShapeError> {
        let (_, key) = self.peek::<(u8, &str)>(value)?;
        Ok(self.core.holder_id(INSTRUMENT, key))
    }

    fn fields<'t>(&mut self, walk: WireCheck<'t>, root: NodeId) -> Result<&'t [Field], ShapeError> {
        match walk.node(root) {
            Some(Shape::Record { fields, .. }) => Ok(fields),
            _ => Err(self.internal()),
        }
    }

    fn unflagged(&mut self, walk: WireCheck<'_>, root: NodeId) -> Result<NodeId, ShapeError> {
        if self.down() {
            return Ok(root);
        }
        let fields = self.fields(walk, root)?;
        fields
            .first()
            .map(|field| field.shape)
            .ok_or_else(|| self.internal())
    }

    fn text(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        self.core.edit(input, |e| e.read::<WireNbt>().map(drop))?;
        self.text_token(Token { at, rest: input })
    }

    fn text_token(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        if self.down() {
            return self.core.text(token);
        }
        let mut text = self.core.saved_tag(token)?;
        let before = text.clone();
        let pruned = text_up(&mut text);
        self.core.count(pruned);
        self.replace_changed(token, &before, &text)
    }

    fn lock(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        self.core.edit(input, |e| e.read::<WireNbt>().map(drop))?;
        let token = Token { at, rest: input };
        let mut lock = self.core.saved_tag(token)?;
        let before = lock.clone();
        let lost = match self.core.direction() {
            Direction::Down => lock_down(&HOVERS, &mut lock),
            Direction::Up => lock_up(&mut lock),
        };
        let Conversion::Done(lost) = lost else {
            return self.core.remove_later(at);
        };
        self.core.count(lost);
        self.replace_changed(token, &before, &lock)
    }

    fn replace_changed(
        &mut self,
        token: Token<'a>,
        before: &NbtTag,
        after: &NbtTag,
    ) -> Result<(), ShapeError> {
        if before != after {
            self.core.replace(token.at, token.rest, after)?;
        }
        Ok(())
    }

    fn trim(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let older = self.core.remaps().to;
        let down = self.down();
        let trim_item = |e: &mut Editor<'a, '_>, item: Option<&str>, asset: &Part<'a, &'a str>| {
            if down {
                let item = item
                    .and_then(|item| older.items?.id_of(ResourceLocation::split_unchecked(item)))
                    .and_then(|item| i32::try_from(item).ok())
                    .ok_or(TranslateError::Internal)?;
                return e.insert(asset, &VarInt(item));
            }
            let item = e.read::<VarInt>()?;
            e.remove(&item)
        };
        let direct = self.core.edit(input, |e| {
            if e.read::<VarInt>()?.value().0 != 0 {
                return Ok(false);
            }
            let asset = e.read::<&str>()?;
            trim_item(e, Some(ingredient(asset.value())), &asset)?;
            for _ in 0..*e.length()?.value() {
                e.read::<(&str, &str)>()?;
            }
            Ok(true)
        })?;
        if direct {
            self.text(input)?;
        }
        let direct = self.core.edit(input, |e| {
            if e.read::<VarInt>()?.value().0 != 0 {
                return Ok(false);
            }
            let asset = e.read::<&str>()?;
            trim_item(e, template(older, asset.value()), &asset)?;
            Ok(true)
        })?;
        if direct {
            self.text(input)?;
            self.core.edit(input, |e| e.read::<bool>().map(drop))?;
        }
        Ok(())
    }

    fn attribute_modifiers(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let Some(attributes) = self.core.remaps().attribute.as_ref() else {
            return Err(self.internal());
        };
        let down = self.down();
        let degraded = self.core.edit(input, |e| {
            let mut degraded = 0u64;
            for _ in 0..*e.length()?.value() {
                e.map_var_int(attributes)?;
                e.read::<(&str, f64, VarInt)>()?;
                let group = e.read::<VarInt>()?;
                if down && group.value().0 == SADDLE_GROUP {
                    e.replace(&group, &VarInt(BODY_GROUP))?;
                    degraded = degraded.saturating_add(1);
                }
            }
            Ok(degraded)
        })?;
        self.core.count(degraded);
        Ok(())
    }

    fn block_predicates(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::List { item, .. }) = walk.node(root) else {
            return Err(self.internal());
        };
        let fields = self.fields(walk, *item)?;
        let (_, added) = fields
            .split_at_checked(SHARED_PREDICATE_FIELDS)
            .unwrap_or_default();
        let blocks = &self.core.remaps().block;
        let direction = self.core.direction();
        let predicates = self.core.edit(input, |e| Ok(*e.length()?.value()))?;
        for _ in 0..predicates {
            self.core.edit(input, |e| {
                optional_id_set(e, blocks)?;
                if *e.read::<bool>()?.value() {
                    for _ in 0..*e.length()?.value() {
                        state_matcher(direction, e)?;
                    }
                }
                if *e.read::<bool>()?.value() {
                    e.read::<WireNbt>()?;
                }
                if direction == Direction::Up {
                    let end = e.here();
                    e.insert(&end, &(VarInt(0), VarInt(0)))?;
                }
                Ok(())
            })?;
            for field in added {
                let at = *input;
                let entries = self.peek::<VarInt>(at)?.0;
                walk.value(field.shape, input, level, &mut CheckOnly)?;
                self.core.remove(at, input)?;
                self.core.count(u64::try_from(entries).unwrap_or(0));
            }
        }
        Ok(())
    }

    fn tool(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let blocks = &self.core.remaps().block;
        let down = self.down();
        self.core.edit(input, |e| {
            for _ in 0..*e.length()?.value() {
                id_set(e, blocks, RepeatedIds::Drop)?;
                e.read::<(Option<f32>, Option<bool>)>()?;
            }
            let shared = e.read::<(f32, VarInt)>()?;
            if !down {
                return e.insert(&shared, &true);
            }
            let breaks_in_creative = e.read::<bool>()?;
            e.remove(&breaks_in_creative)
        })
    }

    fn equippable(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let remaps = self.core.remaps();
        let down = self.down();
        let fields = self.fields(walk, root)?;
        for field in fields.iter().take(SHARED_EQUIPPABLE_FIELDS) {
            if field.name == ALLOWED_ENTITIES {
                self.core.edit(input, |e| {
                    if down {
                        return optional_id_set(e, &remaps.entity_type);
                    }
                    if *e.read::<bool>()?.value() {
                        mapped_id_set(e, |id| entity_type_id_up(remaps, id))?;
                    }
                    Ok(())
                })?;
            } else {
                walk.value(field.shape, input, level, self)?;
            }
        }
        self.core.edit(input, |e| {
            if !down {
                let end = e.here();
                return e.insert(&end, &false);
            }
            let equips_on_interaction = e.read::<bool>()?;
            e.remove(&equips_on_interaction)
        })
    }

    fn instrument(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        if !self.down() {
            let start = self.core.field(at, at)?;
            self.core.insert(&start, &true)?;
            return walk.value(root, input, level, self);
        }
        if self.peek::<u8>(at)? == BY_KEY {
            let id = self.instrument_id(at)?;
            let holder = id
                .and_then(|id| id.checked_add(1))
                .ok_or_else(|| self.internal())?;
            let holder = self.core.var_int(holder)?;
            self.core
                .edit(input, |e| e.read::<(u8, &str)>().map(drop))?;
            return self.core.replace(at, input, &holder).map(drop);
        }
        self.core.edit(input, |e| {
            let direct = e.read::<u8>()?;
            e.remove(&direct)
        })?;
        let Some(Shape::Choice { cases, .. }) = walk.node(root) else {
            return Err(self.internal());
        };
        let holder = cases.get(1).copied().ok_or_else(|| self.internal())?;
        walk.value(holder, input, level, self)
    }

    fn block_state(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let direction = self.core.direction();
        self.core.edit(input, |e| {
            for _ in 0..*e.length()?.value() {
                let name = e.read::<&str>()?;
                let value = e.read::<&str>()?;
                if let Some(heart) = property(direction, name.value(), value.value()) {
                    e.replace(&name, &heart.name)?;
                    e.replace(&value, &heart.value)?;
                }
            }
            Ok(())
        })
    }

    fn debug_stick_state(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        self.core.edit(input, |e| e.read::<WireNbt>().map(drop))?;
        let token = Token { at, rest: input };
        let mut state = self.core.saved_tag(token)?;
        let before = state.clone();
        let removed = debug_stick(self.core.direction(), &mut state);
        self.core.count(removed);
        self.replace_changed(token, &before, &state)
    }
}

fn optional_id_set(e: &mut Editor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
    if *e.read::<bool>()?.value() {
        id_set(e, remap, RepeatedIds::Drop)?;
    }
    Ok(())
}

fn entity_type_id_up(remaps: &Remaps, id: u32) -> Result<i32, TranslateError> {
    let newer = remaps
        .from
        .entity_types
        .and_then(|order| order.name(id))
        .and_then(|key| substitute_of(&KEY_RENAMES, key))
        .and_then(|key| {
            remaps
                .to
                .entity_types?
                .id_of(ResourceLocation::split_unchecked(key))
        });
    match newer {
        Some(id) => i32::try_from(id).map_err(|_| TranslateError::Internal),
        None => remaps.entity_type.wire(id),
    }
}

fn state_matcher(direction: Direction, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let name = e.read::<&str>()?;
    if !*e.read::<bool>()?.value() {
        return e.read::<(Option<&str>, Option<&str>)>().map(drop);
    }
    let value = e.read::<&str>()?;
    if let Some(heart) = property(direction, name.value(), value.value()) {
        e.replace(&name, &heart.name)?;
        e.replace(&value, &heart.value)?;
    }
    Ok(())
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        match self.core.direction() {
            Direction::Down => self.component_down(raw, token),
            Direction::Up => self.component_up(raw, token),
        }
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.core.component_key(component).is_some_and(|key| {
            flag_of(key).is_some()
                || matches!(
                    key,
                    DataComponentType::Tool
                        | DataComponentType::Equippable
                        | DataComponentType::Instrument
                        | DataComponentType::Repairable
                        | DataComponentType::BlockState
                        | DataComponentType::DebugStickState
                        | DataComponentType::Lock
                        | DataComponentType::UseRemainder
                        | DataComponentType::ChargedProjectiles
                        | DataComponentType::BundleContents
                        | DataComponentType::Container
                )
        })
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(key) = self.core.component_key(component) else {
            return Err(self.internal());
        };
        match key {
            DataComponentType::Unbreakable => {}
            DataComponentType::Enchantments
            | DataComponentType::StoredEnchantments
            | DataComponentType::DyedColor
            | DataComponentType::JukeboxPlayable => {
                let node = self.unflagged(walk, root)?;
                walk.value(node, input, level, self)?;
            }
            DataComponentType::CanPlaceOn | DataComponentType::CanBreak => {
                let node = self.unflagged(walk, root)?;
                self.block_predicates(walk, node, input, level)?;
            }
            DataComponentType::AttributeModifiers => self.attribute_modifiers(input)?,
            DataComponentType::Trim => self.trim(input)?,
            DataComponentType::Tool => self.tool(input)?,
            DataComponentType::Equippable => self.equippable(walk, root, input, level)?,
            DataComponentType::Instrument => self.instrument(walk, root, input, level)?,
            DataComponentType::Repairable => {
                let items = &self.core.remaps().item;
                self.core
                    .edit(input, |e| id_set(e, items, RepeatedIds::Drop))?;
            }
            DataComponentType::BlockState => self.block_state(input)?,
            DataComponentType::DebugStickState => self.debug_stick_state(input)?,
            DataComponentType::Lock => self.lock(input)?,
            _ => self.core.holder(walk, root, input, level)?,
        }
        self.flag(key, input)
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        if self.values_left.is_none() {
            self.values_left = Some(self.peek::<VarInt>(count.at)?.0);
        }
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        if core::mem::take(&mut self.uncounted) {
            return self.core.remove(from, to);
        }
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.text_token(token)
    }

    fn saved(&mut self, _: NodeId, _: Token<'a>) -> Result<SavedNbt, ShapeError> {
        Ok(SavedNbt::Kept)
    }
}
