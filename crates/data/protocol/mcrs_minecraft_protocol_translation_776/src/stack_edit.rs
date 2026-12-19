use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_nbt::split_wire_below;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::edit_entry;
use mcrs_minecraft_protocol_translation_core::read_var_int;

use crate::block_entity;
use crate::body;
use crate::data::DEFAULT_PATCHES;
use crate::data::REMOVED_DEFAULTS;
use crate::data::registry_ids::v776 as older;
use crate::data::registry_ids::v777 as newer;
use crate::default_patch::DefaultPatch;
use crate::default_patch::Defaults;
use crate::default_patch::RemovedDefault;
use crate::default_patch::recount;
use crate::stack::DARKER_TRIM_ASSETS;
use crate::stack::Hop;
use crate::stack::MIN_USE_SECONDS;
use crate::stack::NBT_COMPOUND;
use crate::stack::PotionPredicate;
use crate::stack::STACK_COMPONENTS_LEVEL;
use crate::stack::Special;
use crate::stack::StackForm;
use crate::stack::Stacks;
use crate::stack::component_down;
use crate::stack::effect_cases;
use crate::stack::holder_count;
use crate::stack::is_teleport;
use crate::stack::malformed;
use crate::stack::plain_side;
use crate::stack::potions;
use crate::stack::special;
use crate::stack::stack_var_int;

type Mark<'a> = Part<'a, ()>;

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_777, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    let mut rest = editor.rest();
    let mut core = StackEdit::new(stacks, &DEFAULT_PATCHES, editor, rest);
    splice_stack(
        &mut core,
        StackForm::Stack,
        STACK_COMPONENTS_LEVEL,
        &mut rest,
    )?;
    editor.read_to(rest).map(drop)
}

fn splice_stack<'a>(
    splice: &mut StackEdit<'_, 'a, '_>,
    form: StackForm,
    level: u32,
    input: &mut &'a [u8],
) -> Result<(), TranslateError> {
    let count = match form {
        StackForm::Stack => stack_var_int(input)?,
        StackForm::Template => 1,
    };
    let mut walked = Ok(());
    if count > 0 {
        let at = *input;
        let item = stack_var_int(input)?;
        walked = splice
            .entry(
                NameTable::Item,
                item,
                IdForm::Plain,
                Token { at, rest: input },
            )
            .map(|_| splice.set_item(item))
            .and_then(|()| match form {
                StackForm::Stack => Ok(()),
                StackForm::Template => stack_var_int(input)
                    .map(drop)
                    .map_err(|_| ShapeError::Malformed),
            })
            .and_then(|()| SHAPES_777.patch(input, level, &mut Splice::new(splice)));
    }
    splice.finish(walked, input)
}

struct StackEdit<'c, 'a, 'e> {
    editor: &'c mut Editor<'a, 'e>,
    remaps: &'c Remaps,
    holders: &'c [HolderId],
    dropped: &'c mut u64,
    table: &'static [DefaultPatch],
    source: &'a [u8],
    item: Option<u32>,
    defaults: Defaults<Mark<'a>>,
}

impl<'c, 'a, 'e> StackEdit<'c, 'a, 'e> {
    fn new(
        stacks: &'c mut Stacks<'_>,
        table: &'static [DefaultPatch],
        editor: &'c mut Editor<'a, 'e>,
        source: &'a [u8],
    ) -> Self {
        Self {
            editor,
            remaps: stacks.remaps,
            holders: stacks.holders,
            dropped: &mut *stacks.dropped,
            table,
            source,
            item: None,
            defaults: Defaults::default(),
        }
    }

    fn count_drops(&mut self, count: u64) {
        *self.dropped = self.dropped.saturating_add(count);
    }

    fn has_default(&self, component: u16) -> bool {
        self.item
            .is_some_and(|item| RemovedDefault::has(&REMOVED_DEFAULTS, component, item))
    }

    fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.editor.stash(error)
    }

    fn field(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<Mark<'a>, ShapeError> {
        self.editor
            .between(at, rest)
            .map_err(|error| self.fail(error))
    }

    fn replace(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<Mark<'a>, ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace(&field, value);
        replaced.map_err(|error| self.fail(error))?;
        Ok(field)
    }

    fn remove(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    fn insert(&mut self, after: &Mark<'a>, value: &impl Encode) -> Result<(), ShapeError> {
        let inserted = self.editor.insert(after, value);
        inserted.map_err(|error| self.fail(error))
    }

    fn var_int(&mut self, value: u32) -> Result<VarInt, ShapeError> {
        i32::try_from(value)
            .map(VarInt)
            .map_err(|_| self.fail(TranslateError::Internal))
    }

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        edit_entry(self.editor, self.remaps, table, id, form, token)
    }

    fn retarget(&mut self, source: u32, target: u32, token: Token<'a>) -> Result<(), ShapeError> {
        if target != source {
            let target = self.var_int(target)?;
            self.replace(token.at, token.rest, &target)?;
        }
        Ok(())
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Mark<'a>, ShapeError> {
        let field = self.field(count.at, count.rest)?;
        self.defaults.hold(field, field);
        Ok(field)
    }

    fn recount(&mut self, mark: Mark<'a>, count: u32) -> Result<(), ShapeError> {
        if self.defaults.recount(mark, count) {
            return Ok(());
        }
        recount(self.editor, &mark, count).map_err(|error| self.fail(error))
    }

    fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        rewrite: impl FnOnce(&mut NbtCompound),
    ) -> Result<(), ShapeError> {
        if let Some(Shape::TypedNbt(table)) = walk.node(root) {
            let at = *input;
            let id = read_var_int(input).map_err(|error| self.fail(error))?;
            self.entry(*table, id, IdForm::Plain, Token { at, rest: input })?;
        }
        let at = *input;
        let span =
            split_wire_below(input, level.saturating_sub(1)).map_err(|_| self.fail(malformed()))?;
        if span.first() != Some(&NBT_COMPOUND) {
            return Ok(());
        }
        let mut compound = without_nbt_budget(|| NbtCompound::decode(&mut &*span))
            .map_err(|_| self.fail(malformed()))?;
        rewrite(&mut compound);
        self.replace(at, input, &compound).map(drop)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        let field = self.field(token.at, token.rest)?;
        let dropped = body::HOVERS
            .edit_text(self.editor, &field)
            .map_err(|error| self.fail(error))?;
        self.count_drops(dropped);
        Ok(())
    }

    fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match walk.node(root) {
            Some(Shape::Stack) => self.nested(input, level),
            Some(Shape::List { single, .. }) => {
                let count = holder_count(input)?;
                let stack = match single {
                    Single::Bare if count == 1 => level,
                    Single::Bare | Single::List => level.saturating_add(1),
                };
                (0..count).try_for_each(|_| self.nested(input, stack))
            }
            Some(Shape::Slots { .. }) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.nested(input, stack)?;
                    }
                }
                Ok(())
            }
            _ => Err(self.fail(TranslateError::Internal)),
        }
    }

    fn nested(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let mut inner = StackEdit {
            editor: &mut *self.editor,
            remaps: self.remaps,
            holders: self.holders,
            dropped: &mut *self.dropped,
            table: self.table,
            source: *input,
            item: None,
            defaults: Defaults::default(),
        };
        let spliced = splice_stack(
            &mut inner,
            StackForm::Template,
            level.saturating_add(1),
            input,
        );
        spliced.map_err(|error| self.fail(error))
    }

    fn set_item(&mut self, item: i32) {
        self.item = u32::try_from(item).ok();
        self.defaults = Defaults::of(self.table, self.item);
    }

    fn finish(
        &mut self,
        walked: Result<(), ShapeError>,
        rest: &'a [u8],
    ) -> Result<(), TranslateError> {
        self.editor.settle(walked)?;
        let end = self.editor.between(rest, rest)?;
        self.defaults
            .close(self.editor, self.holders, &end)
            .map_err(|_| TranslateError::Internal)
    }
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackEdit<'c, 'a, 'e>,
    cut_predicates: u32,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(core: &'s mut StackEdit<'c, 'a, 'e>) -> Self {
        Self {
            core,
            cut_predicates: 0,
        }
    }

    fn insert_text(&mut self, after: &Mark<'a>, parts: &[&str]) -> Result<(), ShapeError> {
        let length = parts.iter().map(|part| part.len()).sum::<usize>();
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let length = self.core.var_int(length)?;
        self.core.insert(after, &length)?;
        for part in parts {
            self.core.insert(after, &RawBytes(part.as_bytes()))?;
        }
        Ok(())
    }

    fn read_text(&mut self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = read_var_int(input).map_err(|error| self.core.fail(error))?;
        let length = usize::try_from(length).map_err(|_| self.core.fail(malformed()))?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or_else(|| self.core.fail(malformed()))?;
        *input = rest;
        core::str::from_utf8(text).map_err(|_| self.core.fail(malformed()))
    }

    fn read_count(&mut self, input: &mut &'a [u8]) -> Result<u32, ShapeError> {
        let count = read_var_int(input).map_err(|error| self.core.fail(error))?;
        u32::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn pots(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let start = *input;
        let at = self.core.field(start, start)?;
        let sides =
            u32::try_from(fields.len()).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let sides = self.core.var_int(sides)?;
        self.core.insert(&at, &sides)?;
        let inner = level.saturating_add(1);
        for field in *fields {
            let Some(Shape::Optional(stack)) = walk.node(field.shape) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            *input = rest;
            if *present == 0 {
                let brick = self.core.var_int(older::item::BRICK)?;
                self.core.insert(&at, &brick)?;
                continue;
            }
            let mut peek = *input;
            let item = read_var_int(&mut peek).map_err(|error| self.core.fail(error))?;
            let remap = self.core.remaps.item;
            let target = u32::try_from(item)
                .map_err(|_| self.core.fail(malformed()))
                .and_then(|item| remap.map(item).map_err(|error| self.core.fail(error)))?;
            let target = self.core.var_int(target)?;
            self.core.insert(&at, &target)?;
            if !plain_side(input).map_err(|error| self.core.fail(error))? {
                self.core.count_drops(1);
            }
            walk.value(*stack, input, inner, &mut CheckOnly)?;
        }
        self.core.remove(start, input)
    }

    fn trim(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some((material, rest)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let at = *input;
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            walk.fields(core::slice::from_ref(material), input, level, self)?;
        } else {
            *input = peek;
            let Some(Shape::EntryOrInline {
                inline: Some(inline),
                ..
            }) = walk.node(material.shape)
            else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let Some(description) = fields.last() else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            self.trim_material(at, input)?;
            walk.fields(core::slice::from_ref(description), input, level, self)?;
        }
        walk.fields(rest, input, level, self)
    }

    fn trim_material(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let palette = self.read_text(input)?;
        let path = palette.split_once(':').map_or(palette, |(_, path)| path);
        let asset = path.rsplit_once('/').map_or(path, |(_, name)| name);
        let material = self.core.replace(at, input, &VarInt(0))?;
        self.insert_text(&material, &[asset])?;
        if DARKER_TRIM_ASSETS.contains(&asset) {
            self.core.insert(&material, &VarInt(1))?;
            self.insert_text(&material, &["minecraft:", asset])?;
            self.insert_text(&material, &[asset, "_darker"])
        } else {
            self.core.insert(&material, &VarInt(0))
        }
    }

    fn instrument(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::EntryOrInline {
            inline: Some(inline),
            ..
        }) = walk.node(root)
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            return walk.value(root, input, level, self);
        }
        *input = peek;
        let [sound, _, range, damage, description] = fields else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.fields(core::slice::from_ref(sound), input, level, self)?;
        self.floor_use_duration(input)?;
        walk.fields(core::slice::from_ref(range), input, level, self)?;
        let at = *input;
        walk.fields(core::slice::from_ref(damage), input, level, &mut CheckOnly)?;
        let mut removed = at;
        if read_var_int(&mut removed).map_err(|error| self.core.fail(error))? != 0 {
            self.core.count_drops(1);
        }
        self.core.remove(at, input)?;
        walk.fields(core::slice::from_ref(description), input, level, self)
    }

    fn consume_effects(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        for field in *fields {
            match effect_cases(walk, field) {
                Some(cases) => self.effect_list(walk, cases, input, level)?,
                None => walk.fields(core::slice::from_ref(field), input, level, self)?,
            }
        }
        Ok(())
    }

    fn effect_list(
        &mut self,
        walk: WireCheck<'_>,
        cases: &[NodeId],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let inner = level.saturating_add(1);
        for _ in 0..self.read_count(input)? {
            let kind = usize::try_from(self.read_count(input)?)
                .map_err(|_| self.core.fail(TranslateError::Internal))?;
            let case = cases.get(kind).ok_or_else(|| self.core.fail(malformed()))?;
            match walk.node(*case) {
                Some(Shape::Record { fields, .. }) if is_teleport(fields) => {
                    self.teleport(walk, fields, input, inner)?;
                }
                _ => walk.value(*case, input, inner, self)?,
            }
        }
        Ok(())
    }

    fn teleport(
        &mut self,
        walk: WireCheck<'_>,
        fields: &[Field],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some((diameter, particles)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.fields(core::slice::from_ref(diameter), input, level, self)?;
        let at = *input;
        walk.fields(particles, input, level, &mut CheckOnly)?;
        if at.first() == Some(&0) {
            self.core.count_drops(1);
        }
        self.core.remove(at, input)
    }

    fn potion_predicate(&mut self, id: i32, token: Token<'a>) -> Result<i32, ShapeError> {
        let mut after = token.rest;
        let span =
            mcrs_minecraft_nbt::split_wire(&mut after).map_err(|_| self.core.fail(malformed()))?;
        match potions(span) {
            Err(()) => return Err(self.core.fail(malformed())),
            Ok(PotionPredicate {
                potions: Some((tag, payload)),
                effects,
            }) => {
                let predicate = self.core.replace(token.rest, after, &tag)?;
                self.core.insert(&predicate, &RawBytes(payload))?;
                if effects {
                    self.core.count_drops(1);
                }
            }
            Ok(PotionPredicate { potions: None, .. }) => {
                let source = self.core.source;
                let from = source
                    .len()
                    .checked_sub(token.at.len())
                    .and_then(|offset| offset.checked_sub(1))
                    .and_then(|offset| source.get(offset..));
                let Some(from) = from else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                self.core.remove(from, after)?;
                self.core.count_drops(1);
                self.cut_predicates = self.cut_predicates.saturating_add(1);
            }
        }
        Ok(id)
    }

    fn floor_use_duration(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        let (bytes, rest) = input
            .split_first_chunk::<4>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if f32::from_be_bytes(*bytes) == 0.0 {
            self.core
                .replace(at, input, &RawBytes(&MIN_USE_SECONDS.to_be_bytes()))?;
            self.core.count_drops(1);
        }
        Ok(())
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Mark<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        let potions = newer::data_component_predicate_type::POTION_CONTENTS;
        if table == NameTable::DataComponentPredicateType && u32::try_from(id).ok() == Some(potions)
        {
            return self.potion_predicate(id, token);
        }
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let Some(target) = component_down(self.core.remaps, source) else {
            return Ok(Patch::Drop(raw));
        };
        self.core.defaults.mention(target);
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        special(Hop::Down, component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match special(Hop::Down, component) {
            Some(Special::PotDecorations) => self.pots(walk, root, input, level),
            Some(Special::Trim) => self.trim(walk, root, input, level),
            Some(Special::Instrument) => self.instrument(walk, root, input, level),
            Some(Special::ConsumeEffects) => self.consume_effects(walk, root, input, level),
            Some(Special::MapDecorations) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, body::map_decorations)
            }
            Some(Special::NbtData) => {
                let mut dropped = 0;
                self.core
                    .rewrite_nbt(walk, root, input, level, |compound| {
                        dropped = block_entity::down(compound);
                    })?;
                self.core.count_drops(dropped);
                Ok(())
            }
            Some(Special::Holder) => self.core.holder(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Mark<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Mark<'a>, count: u32) -> Result<(), ShapeError> {
        let cut = core::mem::take(&mut self.cut_predicates);
        let count = count
            .checked_sub(cut)
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        self.core.recount(mark, count)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        let counted = match kind {
            Cut::Removal(ComponentType(component)) => self.core.has_default(component),
            _ => true,
        };
        if counted {
            self.core.count_drops(1);
        }
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(token)
    }
}
