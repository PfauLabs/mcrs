use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::{Budget, COMPONENT_QUOTA, MAX_DEPTH, NetworkTag, ReadError};

use crate::name_table::NameTable;
use crate::shape::ArrayForm;
use crate::shape::EmptyStack;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::Held;
use crate::shape::NbtForm;
use crate::shape::NodeId;
use crate::shape::OutOfRange;
use crate::shape::Root;
use crate::shape::RootId;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Single;
use crate::shape::Tag;
use crate::shape::Wire;
use crate::shape::Write;
use crate::shape_error::ShapeError;
use crate::tape::read_byte;
use crate::tape::read_bytes;
use crate::tape::read_var_int;
use crate::wire_sink::Cut;
use crate::wire_sink::Fate;
use crate::wire_sink::IdForm;
use crate::wire_sink::Patch;
use crate::wire_sink::StackSite;
use crate::wire_sink::Token;

pub trait WireSink<'a> {
    type Mark: Copy;

    fn budget(&mut self) -> Option<&mut Budget> {
        None
    }

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError>;

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError>;

    fn predicate(
        &mut self,
        id: i32,
        _start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        self.entry(
            NameTable::DataComponentPredicateType,
            id,
            IdForm::Plain,
            token,
        )
        .map(Patch::Keep)
    }

    fn stack(
        &mut self,
        walk: WireCheck<'_>,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError>
    where
        Self: Sized,
    {
        walk.walk_stack(site, input, level, self)
    }

    fn takes(&self, _component: ComponentType) -> bool {
        false
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        _component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<Fate, ShapeError>
    where
        Self: Sized,
    {
        walk.value(root, input, level, self)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Self::Mark, ShapeError>;

    fn recount(&mut self, mark: Self::Mark, count: u32) -> Result<(), ShapeError>;

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError>;

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError>;

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<Fate, ShapeError>;
}

pub struct CheckOnly<'b>(pub &'b mut Budget);

impl<'a> WireSink<'a> for CheckOnly<'_> {
    type Mark = ();

    #[inline]
    fn budget(&mut self) -> Option<&mut Budget> {
        Some(self.0)
    }

    #[inline]
    fn entry(
        &mut self,
        _table: NameTable,
        id: i32,
        _form: IdForm,
        _token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        Ok(id)
    }

    #[inline]
    fn component(&mut self, raw: i32, _token: Token<'a>) -> Result<Patch, ShapeError> {
        Ok(Patch::Keep(raw))
    }

    #[inline]
    fn text(&mut self, _: Token<'a>) -> Result<(), ShapeError> {
        Ok(())
    }

    fn saved(&mut self, _: NodeId, _: Token<'a>) -> Result<Fate, ShapeError> {
        Ok(Fate::Kept)
    }

    fn hold(&mut self, _count: Token<'a>) -> Result<(), ShapeError> {
        Ok(())
    }

    #[inline]
    fn recount(&mut self, _mark: (), _count: u32) -> Result<(), ShapeError> {
        Ok(())
    }

    #[inline]
    fn cut(&mut self, _from: &'a [u8], _to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        Ok(())
    }
}

const NAME_MAX: u32 = 32767;
const BYTES_PER_CHAR: u64 = 3;

#[derive(Clone, Copy)]
pub struct WireCheck<'t> {
    nodes: &'t [Shape],
    components: &'t [Root],
    predicates: &'t [NodeId],
    root: RootId,
}

impl<'t> WireCheck<'t> {
    pub(crate) fn new(
        nodes: &'t [Shape],
        components: &'t [Root],
        predicates: &'t [NodeId],
        component: ComponentType,
    ) -> Self {
        Self {
            nodes,
            components,
            predicates,
            root: RootId::Component(component),
        }
    }

    fn of(&self, component: ComponentType) -> Self {
        Self {
            root: RootId::Component(component),
            ..*self
        }
    }

    fn root(&self, component: ComponentType) -> Option<NodeId> {
        self.components
            .get(usize::from(component.0))
            .map(|root| root.node)
    }

    fn bad(&self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    #[must_use]
    pub fn node(&self, node: NodeId) -> Option<&'t Shape> {
        self.nodes.get(usize::from(node.0))
    }

    pub fn value<'a, S: WireSink<'a>>(
        &self,
        node: NodeId,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<Fate, ShapeError> {
        let shape = self
            .nodes
            .get(usize::from(node.0))
            .ok_or_else(|| self.bad())?;
        match shape {
            Shape::SavedNbt(inner) => {
                let at = *input;
                self.nbt(input, level.saturating_sub(1), sink)?;
                sink.saved(*inner, token(at, input))
            }
            _ => self.kept(shape, input, level, sink).map(|()| Fate::Kept),
        }
    }

    pub fn nested<'a, S: WireSink<'a>>(
        &self,
        node: NodeId,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match self.value(node, input, level, sink)? {
            Fate::Kept => Ok(()),
            Fate::Removed => Err(self.bad()),
        }
    }

    fn kept<'a, S: WireSink<'a>>(
        &self,
        shape: &Shape,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match shape {
            Shape::Optional(item) => self.optional(*item, input, level, sink),
            Shape::EntryOrInline {
                registry, inline, ..
            } => self.entry_or_inline(*registry, *inline, input, level, sink),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, level, sink),
            Shape::Stack => sink.stack(*self, StackSite::Template, input, level),
            Shape::WireStack(empty) => {
                let mut peek = *input;
                if *empty == EmptyStack::Refused && frame_var_int(&mut peek)? <= 0 {
                    return Err(self.bad());
                }
                sink.stack(*self, StackSite::Wire(*empty), input, level)
            }
            Shape::List {
                item, max, single, ..
            } => self.list(*item, *max, *single, input, level, sink),
            Shape::Repeat { item, count, saved } => {
                let items = match saved {
                    ArrayForm::IntArray => level,
                    ArrayForm::List => enter(level)?,
                };
                self.repeat(*item, *count, input, items, sink)
            }
            Shape::Record { fields, .. } => self.fields(fields, input, level, sink),
            Shape::Set { item } => self.list(*item, u32::MAX, Single::List, input, level, sink),
            Shape::Multimap { item, max, .. } => {
                self.list(*item, *max, Single::List, input, level, sink)
            }
            Shape::Map { key, value } => self.map(*key, *value, input, level, sink),
            Shape::KeyedMap { roots, max } => self.keyed_map(*roots, *max, input, level, sink),
            Shape::Slots { max } => self.slots(*max, input, level, sink),
            Shape::Unit
            | Shape::Bool
            | Shape::Byte(_)
            | Shape::Int { .. }
            | Shape::FixedInt(_)
            | Shape::Long
            | Shape::Float(_)
            | Shape::Double
            | Shape::String { .. }
            | Shape::Name
            | Shape::TagName
            | Shape::Entry(_)
            | Shape::Word(_)
            | Shape::Text
            | Shape::Nbt(_)
            | Shape::Position
            | Shape::Bounds(_)
            | Shape::EntrySet(_)
            | Shape::TypedNbt(_)
            | Shape::SavedNbt(_) => self.leaf(shape, input, level, sink),
        }
    }

    fn leaf<'a, S: WireSink<'a>>(
        &self,
        shape: &Shape,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match shape {
            Shape::Unit => enter(level).map(drop),
            Shape::Bool => self.boolean(input).map(drop),
            Shape::Byte(form) => {
                let byte = self.var_int(input)?;
                match form {
                    OutOfRange::Error if !(0..=255).contains(&byte) => Err(self.bad()),
                    OutOfRange::Error | OutOfRange::Clamp => Ok(()),
                }
            }
            Shape::Int { min, max, wire } => {
                let int = self.var_int(input)?;
                match wire {
                    Wire::Checked if !(*min..=*max).contains(&int) => Err(self.bad()),
                    Wire::Checked | Wire::Unchecked => Ok(()),
                }
            }
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4),
            Shape::Long | Shape::Double | Shape::Position => self.bytes(input, 8),
            Shape::String { max, .. } => self.string(input, *max),
            Shape::Name | Shape::TagName => self.string(input, NAME_MAX),
            Shape::Entry(table) => self.entry(*table, input, sink).map(drop),
            Shape::Word(words) => {
                let id = self.var_int(input)?;
                if words.iter().any(|word| word.id == id) {
                    Ok(())
                } else {
                    Err(self.bad())
                }
            }
            Shape::Text => {
                let at = *input;
                self.nbt(input, level.saturating_sub(1), sink)?;
                sink.text(token(at, input))
            }
            Shape::Nbt(NbtForm::Compound) if input.first() != Some(&10) => Err(self.bad()),
            Shape::Nbt(_) => self.nbt(input, level.saturating_sub(1), sink),
            Shape::TypedNbt(table) => {
                self.entry(*table, input, sink)?;
                self.nbt(input, level.saturating_sub(1), sink)
            }
            Shape::EntrySet(table) => match self.var_int(input)? {
                0 => self.string(input, NAME_MAX),
                size if size > 0 => {
                    for _ in 1..size {
                        let at = *input;
                        let id = self.var_int(input)?;
                        sink.entry(*table, id, IdForm::Plain, token(at, input))?;
                    }
                    Ok(())
                }
                _ => Err(self.bad()),
            },
            Shape::SavedNbt(_)
            | Shape::Bounds(_)
            | Shape::Optional(_)
            | Shape::List { .. }
            | Shape::Repeat { .. }
            | Shape::Record { .. }
            | Shape::Set { .. }
            | Shape::Map { .. }
            | Shape::Multimap { .. }
            | Shape::KeyedMap { .. }
            | Shape::EntryOrInline { .. }
            | Shape::Choice { .. }
            | Shape::Stack
            | Shape::WireStack(_)
            | Shape::Slots { .. } => Err(self.bad()),
        }
    }

    fn entry<'a, S: WireSink<'a>>(
        &self,
        table: NameTable,
        input: &mut &'a [u8],
        sink: &mut S,
    ) -> Result<i32, ShapeError> {
        let at = *input;
        let id = i32::try_from(self.count(input)?).map_err(|_| self.bad())?;
        sink.entry(table, id, IdForm::Plain, token(at, input))
    }

    fn optional<'a, S: WireSink<'a>>(
        &self,
        item: NodeId,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        if self.boolean(input)? {
            self.nested(item, input, level, sink)?;
        }
        Ok(())
    }

    fn choice<'a, S: WireSink<'a>>(
        &self,
        tag: Tag,
        cases: &[NodeId],
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let index = match tag {
            Tag::Bool => usize::from(self.boolean(input)?),
            Tag::Entry { registry, .. } => {
                usize::try_from(self.entry(registry, input, sink)?).map_err(|_| self.bad())?
            }
            Tag::Word { .. } => usize::try_from(self.count(input)?).map_err(|_| self.bad())?,
        };
        let case = cases.get(index).ok_or_else(|| self.bad())?;
        self.nested(*case, input, level, sink)
    }

    fn list<'a, S: WireSink<'a>>(
        &self,
        item: NodeId,
        max: u32,
        single: Single,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let items = match single {
            Single::Bare if count == 1 => level,
            Single::Bare | Single::List => enter(level)?,
        };
        if let Some(Shape::Entry(NameTable::DataComponentType)) = self.node(item) {
            return self.component_types(token(at, input), count, input, sink);
        }
        self.repeat(item, count, input, items, sink)
    }

    fn component_types<'a, S: WireSink<'a>>(
        &self,
        count_token: Token<'a>,
        count: u32,
        input: &mut &'a [u8],
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let mark = sink.hold(count_token)?;
        let mut kept: u32 = 0;
        for _ in 0..count {
            let at = *input;
            let raw = i32::try_from(self.count(input)?).map_err(|_| self.bad())?;
            match sink.component(raw, token(at, input))? {
                Patch::Keep(_) => kept = kept.checked_add(1).ok_or_else(|| self.bad())?,
                Patch::Drop(_) => sink.cut(at, input, Cut::Entry)?,
            }
        }
        sink.recount(mark, kept)
    }

    pub fn fields<'a, S: WireSink<'a>>(
        &self,
        fields: &[Field],
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let inner = enter(level)?;
        for field in fields {
            if field.held == Held::No {
                self.skip(field.shape, input, inner, sink)?;
            } else {
                self.field(field, input, inner, sink)?;
            }
        }
        Ok(())
    }

    fn field<'a, S: WireSink<'a>>(
        &self,
        field: &Field,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match self.omitted(field, input) {
            Some(rest) => *input = rest,
            None => self.nested(field.shape, input, level, sink)?,
        }
        Ok(())
    }

    fn skip<'a, S: WireSink<'a>>(
        &self,
        start: NodeId,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let mut node = start;
        loop {
            match self.node(node).ok_or_else(|| self.bad())? {
                Shape::Optional(item) => {
                    if !self.boolean(input)? {
                        return Ok(());
                    }
                    node = *item;
                }
                Shape::Record { fields, .. } => {
                    let Some((last, head)) = fields.split_last() else {
                        return Ok(());
                    };
                    for field in head {
                        self.field(field, input, level, sink)?;
                    }
                    if last.shape != start {
                        return self.field(last, input, level, sink);
                    }
                    node = start;
                }
                _ => return self.nested(node, input, level, sink),
            }
        }
    }

    fn omitted<'a>(&self, field: &Field, input: &'a [u8]) -> Option<&'a [u8]> {
        let FieldDefault::Constant(default) = field.default else {
            return None;
        };
        match (field.write, self.node(field.shape)) {
            (Write::Default, Some(shape)) if !matches!(shape, Shape::Optional(_)) => {
                input.strip_prefix(default)
            }
            _ => None,
        }
    }

    fn map<'a, S: WireSink<'a>>(
        &self,
        key: NodeId,
        value: NodeId,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let inner = enter(level)?;
        for _ in 0..self.count(input)? {
            self.nested(key, input, inner, sink)?;
            self.nested(value, input, inner, sink)?;
        }
        Ok(())
    }

    fn keyed_map<'a, S: WireSink<'a>>(
        &self,
        roots: Roots,
        max: u32,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let inner = enter(level)?;
        let mark = sink.hold(token(at, input))?;
        let mut kept: u32 = 0;
        for _ in 0..count {
            let patch = match roots {
                Roots::Component => self.component_value(input, inner, sink)?,
                Roots::Predicate | Roots::PredicateOnly => self.predicate(roots, input, sink)?,
            };
            if let Patch::Keep(_) = patch {
                kept = kept.checked_add(1).ok_or_else(|| self.bad())?;
            }
        }
        sink.recount(mark, kept)
    }

    fn slots<'a, S: WireSink<'a>>(
        &self,
        max: u32,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let stack = enter(enter(level)?)?;
        for _ in 0..count {
            let at = *input;
            if self.boolean(input)? {
                sink.stack(*self, StackSite::Slot(at), input, stack)?;
            }
        }
        Ok(())
    }

    fn repeat<'a, S: WireSink<'a>>(
        &self,
        item: NodeId,
        count: u32,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.nested(item, input, level, sink)?;
        }
        Ok(())
    }

    fn entry_or_inline<'a, S: WireSink<'a>>(
        &self,
        registry: NameTable,
        inline: Option<NodeId>,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let at = *input;
        match (self.var_int(input)?, inline) {
            (0, Some(inline)) => self.nested(inline, input, level, sink),
            (id, _) if id > 0 => sink
                .entry(
                    registry,
                    id.saturating_sub(1),
                    IdForm::Holder,
                    token(at, input),
                )
                .map(drop),
            _ => Err(self.bad()),
        }
    }

    fn component_value<'a, S: WireSink<'a>>(
        &self,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<Patch, ShapeError> {
        let start = *input;
        let raw = frame_var_int(input)?;
        let id = token(start, input);
        let patch = sink.component(raw, id)?;
        let (Patch::Keep(kept) | Patch::Drop(kept)) = patch;
        let component = self.component_type(kept)?;
        let root = self.root(component).ok_or_else(|| self.bad())?;
        let walk = self.of(component);
        let fate = match patch {
            Patch::Keep(_) if sink.takes(component) => {
                sink.value(walk, component, root, input, level)?
            }
            Patch::Keep(_) => walk.value(root, input, level, sink)?,
            Patch::Drop(_) => {
                let mut unlimited = Budget::unlimited();
                let budget = sink.budget().unwrap_or(&mut unlimited);
                walk.nested(root, input, level, &mut CheckOnly(budget))?;
                sink.cut(start, input, Cut::Value)?;
                return Ok(patch);
            }
        };
        match fate {
            Fate::Kept => Ok(patch),
            Fate::Removed => {
                sink.cut(start, input, Cut::Refused)?;
                Ok(Patch::Drop(kept))
            }
        }
    }

    fn predicate<'a, S: WireSink<'a>>(
        &self,
        roots: Roots,
        input: &mut &'a [u8],
        sink: &mut S,
    ) -> Result<Patch, ShapeError> {
        let start = *input;
        let typed = match roots {
            Roots::PredicateOnly => true,
            Roots::Component | Roots::Predicate => self.boolean(input)?,
        };
        let at = *input;
        let id = i32::try_from(self.count(input)?).map_err(|_| self.bad())?;
        let (patch, registry) = if typed {
            (
                sink.predicate(id, start, token(at, input))?,
                self.predicates.len(),
            )
        } else {
            (sink.component(id, token(at, input))?, self.components.len())
        };
        let (Patch::Keep(id) | Patch::Drop(id)) = patch;
        let index = usize::try_from(id).map_err(|_| self.bad())?;
        if index >= registry {
            return Err(self.bad());
        }
        let nbt = *input;
        self.nbt(input, 0, sink)?;
        match (patch, typed) {
            (Patch::Drop(_), _) => sink.cut(start, input, Cut::Entry)?,
            (Patch::Keep(_), true) => {
                let root = self.predicates.get(index).ok_or_else(|| self.bad())?;
                if sink.saved(*root, token(nbt, input))? == Fate::Removed {
                    sink.cut(start, input, Cut::Entry)?;
                    return Ok(Patch::Drop(id));
                }
            }
            (Patch::Keep(_), false) => {}
        }
        Ok(patch)
    }

    pub(crate) fn walk_stack<'a, S: WireSink<'a>>(
        &self,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match site {
            StackSite::Template | StackSite::Slot(_) => self.stack(input, level, sink),
            StackSite::Wire(empty) => self.wire_stack(empty, input, level, sink),
        }
    }

    fn stack<'a, S: WireSink<'a>>(
        &self,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let components = enter(level)?;
        let at = *input;
        let item = frame_var_int(input)?;
        sink.entry(NameTable::Item, item, IdForm::Plain, token(at, input))?;
        frame_var_int(input)?;
        self.patch(input, components, sink)
    }

    fn wire_stack<'a, S: WireSink<'a>>(
        &self,
        empty: EmptyStack,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let components = enter(level)?;
        let count = frame_var_int(input)?;
        match (count, empty) {
            (1.., _) => {}
            (_, EmptyStack::Allowed) => return Ok(()),
            (_, EmptyStack::Refused) => return Err(self.bad()),
        }
        let at = *input;
        let item = frame_var_int(input)?;
        sink.entry(NameTable::Item, item, IdForm::Plain, token(at, input))?;
        self.patch(input, components, sink)
    }

    pub(crate) fn patch<'a, S: WireSink<'a>>(
        &self,
        input: &mut &'a [u8],
        components: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let values = frame_count(input)?;
        let values_mark = sink.hold(token(at, input))?;
        let at = *input;
        let removals = frame_count(input)?;
        let removals_mark = sink.hold(token(at, input))?;
        if values == 0 && removals == 0 {
            sink.recount(removals_mark, 0)?;
            return sink.recount(values_mark, 0);
        }
        let value_level = enter(components)?;
        let mut kept: u32 = 0;
        for _ in 0..values {
            if let Patch::Keep(_) = self.component_value(input, value_level, sink)? {
                kept = kept.checked_add(1).ok_or(ShapeError::Malformed)?;
            }
        }
        if removals > 0 {
            enter(value_level)?;
        }
        let mut removed: u32 = 0;
        for _ in 0..removals {
            let at = *input;
            let raw = frame_var_int(input)?;
            let id = token(at, input);
            match sink.component(raw, id)? {
                Patch::Keep(kept) => {
                    self.component_type(kept)?;
                    removed = removed.checked_add(1).ok_or(ShapeError::Malformed)?;
                }
                Patch::Drop(id) => {
                    let component = self.component_type(id)?;
                    sink.cut(at, input, Cut::Removal(component))?;
                }
            }
        }
        sink.recount(removals_mark, removed)?;
        sink.recount(values_mark, kept)
    }

    fn component_type(&self, raw: i32) -> Result<ComponentType, ShapeError> {
        u16::try_from(raw)
            .ok()
            .filter(|id| usize::from(*id) < self.components.len())
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))
    }

    fn var_int(&self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        read_var_int(input, || self.bad())
    }

    fn count(&self, input: &mut &[u8]) -> Result<u32, ShapeError> {
        u32::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn boolean(&self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        read_byte(input).map(|byte| byte != 0)
    }

    fn bytes(&self, input: &mut &[u8], count: usize) -> Result<(), ShapeError> {
        read_bytes(input, count).map(drop)
    }

    fn string(&self, input: &mut &[u8], max: u32) -> Result<(), ShapeError> {
        let length = self.count(input)?;
        if u64::from(length) > u64::from(max) * BYTES_PER_CHAR {
            return Err(self.bad());
        }
        let length = usize::try_from(length).map_err(|_| self.bad())?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or(ShapeError::UnexpectedEnd)?;
        let text = core::str::from_utf8(text).map_err(|_| self.bad())?;
        let max = usize::try_from(max).map_err(|_| self.bad())?;
        if text.len() > max && text.encode_utf16().nth(max).is_some() {
            return Err(self.bad());
        }
        *input = rest;
        Ok(())
    }

    #[inline(never)]
    fn nbt<'a, S: WireSink<'a>>(
        &self,
        input: &mut &'a [u8],
        level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let mut unlimited = Budget::unlimited();
        let budget = sink.budget().unwrap_or(&mut unlimited);
        let nbt = NetworkTag::read_below(input, level, budget)
            .map_err(|error| self.nbt_error(error, input))?;
        check_component_quota(nbt)
    }

    #[cold]
    fn nbt_error(&self, error: ReadError, mut input: &[u8]) -> ShapeError {
        match error {
            ReadError::UnexpectedEnd => ShapeError::UnexpectedEnd,
            ReadError::Budget => ShapeError::QuotaExceeded,
            ReadError::TooDeep
                if NetworkTag::read(&mut input, &mut Budget::unlimited()).is_ok() =>
            {
                ShapeError::TooDeep
            }
            _ => self.bad(),
        }
    }
}

pub fn check_component_quota(nbt: NetworkTag<'_>) -> Result<(), ShapeError> {
    match nbt.tag().component_charge_fits(COMPONENT_QUOTA) {
        Ok(true) => Ok(()),
        Ok(false) => Err(ShapeError::QuotaExceeded),
        Err(_) => Err(ShapeError::Malformed),
    }
}

fn token<'a>(at: &'a [u8], rest: &&'a [u8]) -> Token<'a> {
    Token { at, rest }
}

fn enter(level: u32) -> Result<u32, ShapeError> {
    if level > MAX_DEPTH {
        return Err(ShapeError::TooDeep);
    }
    Ok(level.saturating_add(1))
}

fn frame_var_int(input: &mut &[u8]) -> Result<i32, ShapeError> {
    read_var_int(input, || ShapeError::Malformed)
}

fn frame_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    u32::try_from(frame_var_int(input)?).map_err(|_| ShapeError::Malformed)
}
