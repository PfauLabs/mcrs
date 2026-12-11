use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;

use crate::shape::ArrayForm;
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

const NAME_MAX: u32 = 32767;
const BYTES_PER_CHAR: u64 = 3;

#[derive(Clone, Copy)]
pub(crate) struct WireCheck<'t> {
    nodes: &'t [Shape],
    components: &'t [Root],
    predicate_count: usize,
    root: RootId,
}

impl<'t> WireCheck<'t> {
    pub(crate) fn new(
        nodes: &'t [Shape],
        components: &'t [Root],
        predicate_count: usize,
        component: ComponentType,
    ) -> Self {
        Self {
            nodes,
            components,
            predicate_count,
            root: RootId::Component(component),
        }
    }

    fn of(self, component: ComponentType) -> Self {
        Self {
            root: RootId::Component(component),
            ..self
        }
    }

    fn root(self, component: ComponentType) -> Option<NodeId> {
        self.components
            .get(usize::from(component.0))
            .map(|root| root.node)
    }

    fn bad(self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    pub(crate) fn value(
        self,
        node: NodeId,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let shape = self.nodes.get(usize::from(node.0)).ok_or(self.bad())?;
        match shape {
            Shape::Optional(item) => self.optional(*item, input, level),
            Shape::EntryOrInline { inline, .. } => self.entry_or_inline(*inline, input, level),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, level),
            Shape::Stack => self.stack(input, level),
            Shape::List {
                item, max, single, ..
            } => self.list(*item, *max, *single, input, level),
            Shape::Repeat { item, count, saved } => {
                let items = match saved {
                    ArrayForm::IntArray => level,
                    ArrayForm::List => enter(level)?,
                };
                self.repeat(*item, *count, input, items)
            }
            Shape::Record { fields, .. } => self.record(fields, input, level),
            Shape::Set { item } => self.list(*item, u32::MAX, Single::List, input, level),
            Shape::Multimap { item, max, .. } => self.list(*item, *max, Single::List, input, level),
            Shape::Map { key, value } => self.map(*key, *value, input, level),
            Shape::KeyedMap { roots, max } => self.keyed_map(*roots, *max, input, level),
            Shape::Slots { max } => self.slots(*max, input, level),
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
            | Shape::Entry(_)
            | Shape::Word(_)
            | Shape::Text
            | Shape::Nbt(_)
            | Shape::Position
            | Shape::Bounds(_)
            | Shape::EntrySet(_)
            | Shape::TypedNbt(_)
            | Shape::SavedNbt(_) => self.leaf(shape, input, level),
        }
    }

    fn leaf(self, shape: &Shape, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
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
            Shape::Name => self.string(input, NAME_MAX),
            Shape::Entry(_) => self.count(input).map(drop),
            Shape::Word(words) => {
                let id = self.var_int(input)?;
                if words.iter().any(|word| word.id == id) {
                    Ok(())
                } else {
                    Err(self.bad())
                }
            }
            Shape::Text | Shape::SavedNbt(_) => self.nbt(input, level.saturating_sub(1)),
            Shape::Nbt(NbtForm::Compound) if input.first() != Some(&10) => Err(self.bad()),
            Shape::Nbt(_) => self.nbt(input, level.saturating_sub(1)),
            Shape::TypedNbt(_) => {
                self.count(input)?;
                self.nbt(input, level.saturating_sub(1))
            }
            Shape::EntrySet(_) => match self.var_int(input)? {
                0 => self.string(input, NAME_MAX),
                size if size > 0 => {
                    for _ in 1..size {
                        self.var_int(input)?;
                    }
                    Ok(())
                }
                _ => Err(self.bad()),
            },
            Shape::Bounds(_)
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
            | Shape::Slots { .. } => Err(self.bad()),
        }
    }

    fn optional(self, item: NodeId, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        if self.boolean(input)? {
            self.value(item, input, level)?;
        }
        Ok(())
    }

    fn choice(
        self,
        tag: Tag,
        cases: &[NodeId],
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let index = match tag {
            Tag::Bool => usize::from(self.boolean(input)?),
            Tag::Entry { .. } | Tag::Word { .. } => {
                usize::try_from(self.count(input)?).map_err(|_| self.bad())?
            }
        };
        let case = cases.get(index).ok_or(self.bad())?;
        self.value(*case, input, level)
    }

    fn list(
        self,
        item: NodeId,
        max: u32,
        single: Single,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let items = match single {
            Single::Bare if count == 1 => level,
            Single::Bare | Single::List => enter(level)?,
        };
        self.repeat(item, count, input, items)
    }

    fn record(self, fields: &[Field], input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        let inner = enter(level)?;
        for field in fields {
            if field.held == Held::No {
                self.skip(field.shape, input, inner)?;
            } else {
                self.field(field, input, inner)?;
            }
        }
        Ok(())
    }

    fn field(self, field: &Field, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        match self.omitted(field, input) {
            Some(rest) => *input = rest,
            None => self.value(field.shape, input, level)?,
        }
        Ok(())
    }

    fn skip(self, start: NodeId, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        let mut node = start;
        loop {
            match self.nodes.get(usize::from(node.0)).ok_or(self.bad())? {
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
                        self.field(field, input, level)?;
                    }
                    if last.shape != start {
                        return self.field(last, input, level);
                    }
                    node = start;
                }
                _ => return self.value(node, input, level),
            }
        }
    }

    fn omitted<'a>(self, field: &Field, input: &'a [u8]) -> Option<&'a [u8]> {
        let FieldDefault::Constant(default) = field.default else {
            return None;
        };
        match (field.write, self.nodes.get(usize::from(field.shape.0))) {
            (Write::Default, Some(shape)) if !matches!(shape, Shape::Optional(_)) => {
                input.strip_prefix(default)
            }
            _ => None,
        }
    }

    fn map(
        self,
        key: NodeId,
        value: NodeId,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let inner = enter(level)?;
        for _ in 0..self.count(input)? {
            self.value(key, input, inner)?;
            self.value(value, input, inner)?;
        }
        Ok(())
    }

    fn keyed_map(
        self,
        roots: Roots,
        max: u32,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let inner = enter(level)?;
        match roots {
            Roots::Component => self.components(count, input, inner),
            Roots::Predicate => self.predicates(count, input),
        }
    }

    fn slots(self, max: u32, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        let count = self.count(input)?;
        if count > max {
            return Err(self.bad());
        }
        let stack = enter(enter(level)?)?;
        for _ in 0..count {
            if self.boolean(input)? {
                self.stack(input, stack)?;
            }
        }
        Ok(())
    }

    fn repeat(
        self,
        item: NodeId,
        count: u32,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.value(item, input, level)?;
        }
        Ok(())
    }

    fn entry_or_inline(
        self,
        inline: Option<NodeId>,
        input: &mut &[u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match (self.var_int(input)?, inline) {
            (0, Some(inline)) => self.value(inline, input, level),
            (id, _) if id > 0 => Ok(()),
            _ => Err(self.bad()),
        }
    }

    fn components(self, count: u32, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        for _ in 0..count {
            let component = self.component_type(input)?;
            let root = self.root(component).ok_or(self.bad())?;
            self.of(component).value(root, input, level)?;
        }
        Ok(())
    }

    fn predicates(self, count: u32, input: &mut &[u8]) -> Result<(), ShapeError> {
        for _ in 0..count {
            let registry = if self.boolean(input)? {
                self.predicate_count
            } else {
                self.components.len()
            };
            let id = usize::try_from(self.count(input)?).map_err(|_| self.bad())?;
            if id >= registry {
                return Err(self.bad());
            }
            self.nbt(input, 0)?;
        }
        Ok(())
    }

    fn stack(self, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        let components = enter(level)?;
        frame_var_int(input)?;
        frame_var_int(input)?;
        let values = frame_count(input)?;
        let removals = frame_count(input)?;
        if values == 0 && removals == 0 {
            return Ok(());
        }
        let value_level = enter(components)?;
        for _ in 0..values {
            let component = self.component_type(input)?;
            let root = self.root(component).ok_or(self.bad())?;
            self.of(component).value(root, input, value_level)?;
        }
        if removals > 0 {
            enter(value_level)?;
        }
        for _ in 0..removals {
            self.component_type(input)?;
        }
        Ok(())
    }

    fn component_type(self, input: &mut &[u8]) -> Result<ComponentType, ShapeError> {
        let raw = frame_var_int(input)?;
        u16::try_from(raw)
            .ok()
            .filter(|id| usize::from(*id) < self.components.len())
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))
    }

    fn var_int(self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        VarInt::decode(input)
            .map(|VarInt(value)| value)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
                _ => self.bad(),
            })
    }

    fn count(self, input: &mut &[u8]) -> Result<u32, ShapeError> {
        u32::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn boolean(self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        Ok(*byte != 0)
    }

    fn bytes(self, input: &mut &[u8], count: usize) -> Result<(), ShapeError> {
        *input = input.get(count..).ok_or(ShapeError::UnexpectedEnd)?;
        Ok(())
    }

    fn string(self, input: &mut &[u8], max: u32) -> Result<(), ShapeError> {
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
        if text.encode_utf16().nth(max).is_some() {
            return Err(self.bad());
        }
        *input = rest;
        Ok(())
    }

    fn nbt(self, input: &mut &[u8], level: u32) -> Result<(), ShapeError> {
        let start = *input;
        mcrs_minecraft_nbt::split_wire_below(input, level)
            .map(drop)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
                _ if mcrs_minecraft_nbt::split_wire(&mut &start[..]).is_ok() => ShapeError::TooDeep,
                _ => self.bad(),
            })
    }
}

fn enter(level: u32) -> Result<u32, ShapeError> {
    if level > MAX_DEPTH {
        return Err(ShapeError::TooDeep);
    }
    Ok(level.saturating_add(1))
}

fn frame_var_int(input: &mut &[u8]) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => ShapeError::Malformed,
        })
}

fn frame_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    u32::try_from(frame_var_int(input)?).map_err(|_| ShapeError::Malformed)
}
