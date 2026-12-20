use crate::default_patch::DefaultPatch;
use crate::default_patch::Defaults;
use crate::default_patch::RemovedDefault;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_nbt::split_wire_below;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::entry;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const NBT_COMPOUND: u8 = 10;

pub struct Stacks<'s> {
    remaps: &'s Remaps,
    holders: &'s [HolderId],
    counter: &'s mut u64,
}

impl<'s> Stacks<'s> {
    #[must_use]
    pub fn new(remaps: &'s Remaps, holders: &'s [HolderId], counter: &'s mut u64) -> Self {
        Self {
            remaps,
            holders,
            counter,
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'s Remaps {
        self.remaps
    }

    #[must_use]
    pub fn holders(&self) -> &'s [HolderId] {
        self.holders
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StackForm {
    Stack,
    Template,
}

pub fn splice_required(
    stacks: &mut Stacks<'_>,
    table: &'static [DefaultPatch],
    shapes: &ShapeTable<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
    patch: impl for<'c, 'a, 'e> FnOnce(
        &mut StackSplice<'c, 'a, 'e>,
        &mut &'a [u8],
    ) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let listed = editor.span(|e| {
        let listed = stack_part(e)?.value().0;
        for _ in 0..u32::try_from(listed).map_err(|_| malformed())? {
            let raw = stack_part(e)?.value().0;
            let component = u16::try_from(raw)
                .map(ComponentType)
                .map_err(|_| malformed())?;
            let mut rest = e.rest();
            shapes
                .check(
                    component,
                    &mut rest,
                    STACK_COMPONENTS_LEVEL.saturating_add(1),
                )
                .map_err(TranslateError::from)?;
            e.read_to(rest)?;
        }
        Ok(())
    })?;
    let mut entries = listed.bytes();
    let count = VarInt::decode(&mut entries).map_err(|_| TranslateError::Internal)?;
    scratch.clear();
    count
        .encode(&mut *scratch)
        .map_err(|_| TranslateError::Internal)?;
    let prefix = scratch.len();
    scratch.push(0);
    scratch.extend_from_slice(entries);
    let input = scratch.as_slice();
    editor.replace_source(&listed, input, |source| {
        let mut rest = input;
        let mut core = StackSplice::new(stacks, table, source, input);
        let walked = patch(&mut core, &mut rest);
        core.finish(walked, rest)?;
        let marker = input
            .get(prefix..)
            .zip(input.get(prefix.saturating_add(1)..))
            .ok_or(TranslateError::Internal)?;
        let marker = source.between(marker.0, marker.1)?;
        source.remove(&marker)
    })
}

fn stack_part<'a>(e: &mut Editor<'a, '_>) -> Result<Part<'a, VarInt>, TranslateError> {
    e.read::<VarInt>().map_err(|_| malformed())
}

pub fn splice_stack<'c, 'a, 'e>(
    splice: &mut StackSplice<'c, 'a, 'e>,
    form: StackForm,
    input: &mut &'a [u8],
    patch: impl FnOnce(&mut StackSplice<'c, 'a, 'e>, &mut &'a [u8]) -> Result<(), ShapeError>,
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
            .and_then(|()| patch(splice, input));
    }
    splice.finish(walked, input)
}

pub struct StackSplice<'c, 'a, 'e> {
    editor: &'c mut Editor<'a, 'e>,
    remaps: &'c Remaps,
    holders: &'c [HolderId],
    counter: &'c mut u64,
    table: &'static [DefaultPatch],
    source: &'a [u8],
    item: Option<u32>,
    defaults: Defaults<Part<'a, ()>>,
    removal: Option<&'a [u8]>,
}

impl<'c, 'a, 'e> StackSplice<'c, 'a, 'e> {
    #[must_use]
    pub fn new(
        stacks: &'c mut Stacks<'_>,
        table: &'static [DefaultPatch],
        editor: &'c mut Editor<'a, 'e>,
        source: &'a [u8],
    ) -> Self {
        Self {
            editor,
            remaps: stacks.remaps,
            holders: stacks.holders,
            counter: &mut *stacks.counter,
            table,
            source,
            item: None,
            defaults: Defaults::default(),
            removal: None,
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'c Remaps {
        self.remaps
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }

    #[must_use]
    pub fn has_default(&self, table: &[RemovedDefault], component: u16) -> bool {
        self.item
            .is_some_and(|item| RemovedDefault::has(table, component, item))
    }

    pub fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.editor.stash(error)
    }

    pub fn field(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<Part<'a, ()>, ShapeError> {
        self.editor
            .between(at, rest)
            .map_err(|error| self.fail(error))
    }

    pub fn replace(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<Part<'a, ()>, ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace(&field, value);
        replaced.map_err(|error| self.fail(error))?;
        Ok(field)
    }

    pub fn remove(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub fn remove_entry(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let entry = self.field(at, rest)?;
        let field = match self.editor.collapse(&entry) {
            Ok(collapsed) => collapsed.field(),
            Err(error) => return Err(self.fail(error)),
        };
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub fn insert(&mut self, after: &Part<'a, ()>, value: &impl Encode) -> Result<(), ShapeError> {
        let inserted = self.editor.insert(after, value);
        inserted.map_err(|error| self.fail(error))
    }

    pub fn var_int(&mut self, value: u32) -> Result<VarInt, ShapeError> {
        i32::try_from(value)
            .map(VarInt)
            .map_err(|_| self.fail(TranslateError::Internal))
    }

    pub fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        entry(self.editor, self.remaps, table, id, form, token)
    }

    pub fn mention(&mut self, component: u32) {
        self.defaults.mention(component);
    }

    pub fn retarget(
        &mut self,
        source: u32,
        target: u32,
        token: Token<'a>,
    ) -> Result<(), ShapeError> {
        if target != source {
            let target = self.var_int(target)?;
            self.replace(token.at, token.rest, &target)?;
        }
        Ok(())
    }

    pub fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        let field = self.field(count.at, count.rest)?;
        self.defaults.hold(field);
        Ok(field)
    }

    pub fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        if self.defaults.recount(mark, count) {
            return Ok(());
        }
        self.editor
            .recount(&mark, count)
            .map_err(|error| self.fail(error))
    }

    pub fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        rewrite: impl FnOnce(&mut NbtCompound),
    ) -> Result<(), ShapeError> {
        if let Some(Shape::TypedNbt(table)) = walk.node(root) {
            let at = *input;
            let id = VarInt::decode(input).map_err(|_| self.fail(MALFORMED))?.0;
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

    pub fn saved_tag(&mut self, nbt: Token<'a>) -> Result<NbtTag, ShapeError> {
        let span = nbt
            .at
            .len()
            .checked_sub(nbt.rest.len())
            .and_then(|len| nbt.at.get(..len))
            .ok_or_else(|| self.fail(TranslateError::Internal))?;
        without_nbt_budget(|| NbtTag::decode(&mut &*span)).map_err(|_| self.fail(malformed()))
    }

    pub fn remove_later(&mut self, start: &'a [u8]) -> Result<(), ShapeError> {
        if self.removal.replace(start).is_some() {
            return Err(self.fail(TranslateError::Internal));
        }
        Ok(())
    }

    pub fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        let component = i32::from(entry.component.0);
        let inside = self.removal.is_some_and(|start| {
            entry.id.rest.len() >= start.len() && start.len() > entry.end.len()
        });
        if !inside {
            return Ok(Patch::Keep(component));
        }
        self.removal = None;
        self.remove_entry(entry.id.at, entry.end)?;
        self.count(1);
        Ok(Patch::Drop(component))
    }

    pub fn settled(&mut self) -> Result<(), ShapeError> {
        match self.removal {
            Some(_) => Err(self.fail(TranslateError::Internal)),
            None => Ok(()),
        }
    }

    pub fn text(
        &mut self,
        token: Token<'a>,
        text: impl FnOnce(&mut Editor<'a, 'e>, &Part<'a, ()>) -> Result<u64, TranslateError>,
    ) -> Result<(), ShapeError> {
        let field = self.field(token.at, token.rest)?;
        let dropped = text(self.editor, &field).map_err(|error| self.fail(error))?;
        self.count(dropped);
        Ok(())
    }

    pub fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        mut patch: impl FnMut(
            &mut StackSplice<'_, 'a, 'e>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match walk.node(root) {
            Some(Shape::Stack) => self.nested(StackForm::Template, input, level, &mut patch),
            Some(Shape::List { single, .. }) => {
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count)
                    .try_for_each(|_| self.nested(StackForm::Template, input, stack, &mut patch))
            }
            Some(Shape::Slots { .. }) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.nested(StackForm::Template, input, stack, &mut patch)?;
                    }
                }
                Ok(())
            }
            _ => Err(self.fail(TranslateError::Internal)),
        }
    }

    #[must_use]
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn nested(
        &mut self,
        form: StackForm,
        input: &mut &'a [u8],
        level: u32,
        patch: &mut impl FnMut(
            &mut StackSplice<'_, 'a, 'e>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        let mut inner = StackSplice {
            editor: &mut *self.editor,
            remaps: self.remaps,
            holders: self.holders,
            counter: &mut *self.counter,
            table: self.table,
            source: input,
            item: None,
            defaults: Defaults::default(),
            removal: None,
        };
        let spliced = splice_stack(&mut inner, form, input, |core, input| {
            patch(core, input, level.saturating_add(1))
        });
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

fn holder_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    let count = VarInt::decode(input).map_err(|_| ShapeError::Malformed)?;
    u32::try_from(count.0).map_err(|_| ShapeError::Malformed)
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}
