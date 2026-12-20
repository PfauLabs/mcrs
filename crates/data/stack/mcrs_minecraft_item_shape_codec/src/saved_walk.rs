use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::FloatRange;
use mcrs_minecraft_item_shape::Held;
use mcrs_minecraft_item_shape::InlineForm;
use mcrs_minecraft_item_shape::IntForm;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NbtForm;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Read;
use mcrs_minecraft_item_shape::Roots;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::is_air;

const TAG_MARKER: char = '#';
const REMOVAL_MARKER: char = '!';
const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "slot";
const ITEM: &str = "item";
const MIN: &str = "min";
const MAX: &str = "max";
const CHANNELS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    Value(ComponentType),
    Removal,
    Unknown,
    Check(ComponentType),
}

pub trait SavedSink {
    fn entry(&mut self, _table: NameTable, _name: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn text(&mut self, _text: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn component(
        &mut self,
        _component: ComponentType,
        _value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        Ok(())
    }

    fn rejected(&mut self, _key: Rejected, error: ShapeError) -> Result<(), ShapeError> {
        Err(error)
    }
}

struct Probe;

impl SavedSink for Probe {}

pub fn walk_saved<L: NameLookup, S: SavedSink>(
    table: ShapeTable<'_>,
    node: NodeId,
    tag: &mut NbtTag,
    names: &L,
    sink: &mut S,
) -> Result<(), ShapeError> {
    Walk { table, names }.value(node, tag, sink)
}

pub fn walk_stack<L: NameLookup, S: SavedSink>(
    table: ShapeTable<'_>,
    stack: &mut NbtTag,
    names: &L,
    sink: &mut S,
) -> Result<(), ShapeError> {
    Walk { table, names }.stack(stack, sink)
}

#[derive(Clone, Copy)]
enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    fn of(tag: &NbtTag) -> Option<Self> {
        match tag {
            NbtTag::Byte(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Short(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Int(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Long(value) => Some(Self::Int(*value)),
            NbtTag::Float(value) => Some(Self::Float(f64::from(*value))),
            NbtTag::Double(value) => Some(Self::Float(*value)),
            _ => None,
        }
    }

    fn int(self) -> i32 {
        match self {
            Self::Int(value) => value as i32,
            Self::Float(value) => value as i32,
        }
    }

    fn float(self) -> f32 {
        match self {
            Self::Int(value) => value as f32,
            Self::Float(value) => value as f32,
        }
    }

    fn double(self) -> f64 {
        match self {
            Self::Int(value) => value as f64,
            Self::Float(value) => value,
        }
    }
}

enum Checked {
    Kept,
    Failed { key: Rejected, error: ShapeError },
}

struct Walk<'t, 'n, L> {
    table: ShapeTable<'t>,
    names: &'n L,
}

impl<L> Clone for Walk<'_, '_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for Walk<'_, '_, L> {}

impl<'t, L: NameLookup> Walk<'t, '_, L> {
    fn shape(self, node: NodeId) -> Result<&'t Shape, ShapeError> {
        self.table.node(node).ok_or(ShapeError::Malformed)
    }

    fn peel(self, node: NodeId) -> Result<(NodeId, &'t Shape), ShapeError> {
        let mut node = node;
        for _ in 0..=self.table.node_count() {
            match self.shape(node)? {
                Shape::Optional(item) => node = *item,
                shape => return Ok((node, shape)),
            }
        }
        Err(ShapeError::Malformed)
    }

    fn value<S: SavedSink>(
        self,
        node: NodeId,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let (_, shape) = self.peel(node)?;
        match shape {
            Shape::Unit => compound(tag).map(drop),
            Shape::Bool
            | Shape::Byte(_)
            | Shape::FixedInt(IntForm::Plain)
            | Shape::Long
            | Shape::Double => number(tag).map(drop),
            Shape::Int { min, max, .. } => {
                let int = number(tag)?.int();
                check((*min..=*max).contains(&int))
            }
            Shape::Float(range) => float(*range, tag),
            Shape::FixedInt(IntForm::Colour) => match Number::of(tag) {
                Some(_) => Ok(()),
                None => numbers(tag, CHANNELS),
            },
            Shape::Position => numbers(tag, CHANNELS),
            Shape::String { max, chars } => {
                let text = string(tag)?;
                let length = text.encode_utf16().count();
                check(u32::try_from(length).is_ok_and(|length| length <= *max))?;
                match chars {
                    Some(range) => check(
                        text.encode_utf16()
                            .all(|unit| (range.first..=range.last).contains(&u32::from(unit))),
                    ),
                    None => Ok(()),
                }
            }
            Shape::Name => location(string(tag)?).map(drop),
            Shape::Entry(table) => entry(*table, tag, sink),
            Shape::Word(words) => {
                let text = string(tag)?;
                check(words.iter().any(|word| word.name == text))
            }
            Shape::Text => match tag {
                NbtTag::String(_) | NbtTag::Compound(_) | NbtTag::List(_) => sink.text(tag),
                _ => Err(ShapeError::Malformed),
            },
            Shape::Nbt(form) => nbt(*form, tag),
            Shape::TypedNbt(_) => typed_nbt(tag),
            Shape::SavedNbt(item) => self.value(*item, tag, sink),
            Shape::Bounds(_) => bounds(tag),
            Shape::EntryOrInline {
                registry,
                inline,
                saved,
            } => match (tag, inline, saved) {
                (tag @ NbtTag::String(_), _, _) => entry(*registry, tag, sink),
                (tag, Some(inline), InlineForm::Both) => self.value(*inline, tag, sink),
                _ => Err(ShapeError::Malformed),
            },
            Shape::EntrySet(table) => entry_set(*table, tag, sink),
            Shape::List {
                item,
                min,
                max,
                single,
            } => self.list(*item, *min, *max, *single, tag, sink),
            Shape::Repeat { item, count, .. } => {
                self.list(*item, *count, *count, Single::List, tag, sink)
            }
            Shape::Set { item } => self.list(*item, 0, u32::MAX, Single::List, tag, sink),
            Shape::Multimap { item, max, .. } => match tag {
                NbtTag::Compound(map) => multimap(map, *max),
                tag => self.list(*item, 0, *max, Single::List, tag, sink),
            },
            Shape::Map { key, value } => self.map(*key, *value, tag, sink),
            Shape::KeyedMap { roots, max } => self.keyed_map(*roots, *max, tag, sink),
            Shape::Choice {
                tag: kind,
                order,
                cases,
            } => self.choice(*kind, *order, cases, tag, sink),
            Shape::Record { fields, bare } => self.record(fields, *bare, tag, sink),
            Shape::Stack | Shape::WireStack(_) => self.stack(tag, sink),
            Shape::Slots { max } => self.slots(*max, tag, sink),
            Shape::Optional(_) => Err(ShapeError::Malformed),
        }
    }

    fn list<S: SavedSink>(
        self,
        item: NodeId,
        min: u32,
        max: u32,
        single: Single,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let count = match tag {
            NbtTag::List(list) => {
                for element in &mut *list {
                    self.value(item, element, sink)?;
                }
                list.len()
            }
            NbtTag::ByteArray(array) => self.array(
                item,
                array.iter().map(|byte| NbtTag::Byte(byte.cast_signed())),
            )?,
            NbtTag::IntArray(array) => {
                self.array(item, array.iter().map(|int| NbtTag::Int(*int)))?
            }
            NbtTag::LongArray(array) => {
                self.array(item, array.iter().map(|long| NbtTag::Long(*long)))?
            }
            tag if single == Single::Bare => {
                self.value(item, tag, sink)?;
                1
            }
            _ => return Err(ShapeError::Malformed),
        };
        check(u32::try_from(count).is_ok_and(|count| (min..=max).contains(&count)))
    }

    fn array(
        self,
        item: NodeId,
        elements: impl Iterator<Item = NbtTag>,
    ) -> Result<usize, ShapeError> {
        let mut count: usize = 0;
        for mut element in elements {
            self.value(item, &mut element, &mut Probe)?;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    fn map<S: SavedSink>(
        self,
        key: NodeId,
        value: NodeId,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let map = compound(tag)?;
        for (name, child) in &mut map.child_tags {
            let mut named = NbtTag::String(core::mem::take(name));
            let walked = self.value(key, &mut named, sink);
            if let NbtTag::String(mapped) = named {
                *name = mapped;
            }
            walked?;
            self.value(value, child, sink)?;
        }
        let names = &map.child_tags;
        let repeated = names.iter().enumerate().any(|(at, (name, _))| {
            names
                .iter()
                .skip(at.saturating_add(1))
                .any(|(other, _)| other == name)
        });
        check(!repeated)
    }

    fn keyed_map<S: SavedSink>(
        self,
        roots: Roots,
        max: u32,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let map = compound(tag)?;
        check(u32::try_from(map.child_tags.len()).is_ok_and(|count| count <= max))?;
        match roots {
            Roots::Component => self.components(map, Removals::Refused, sink),
            Roots::Predicate | Roots::PredicateOnly => self.predicates(roots, map, sink),
        }
    }

    fn predicates<S: SavedSink>(
        self,
        roots: Roots,
        map: &mut NbtCompound,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let mut failed = None;
        map.child_tags.retain_mut(|(name, child)| {
            if failed.is_some() {
                return true;
            }
            let rejected = match self.predicate(roots, name, child, sink) {
                Ok(Checked::Kept) => return true,
                Ok(Checked::Failed { key, error }) => sink.rejected(key, error),
                Err(error) => Err(error),
            };
            rejected.map_err(|error| failed = Some(error)).is_err()
        });
        failed.map_or(Ok(()), Err)
    }

    fn predicate<S: SavedSink>(
        self,
        roots: Roots,
        name: &str,
        child: &mut NbtTag,
        sink: &mut S,
    ) -> Result<Checked, ShapeError> {
        let name = location(name)?;
        if let Some(id) = self.names.id(NameTable::DataComponentPredicateType, name) {
            let root = self.table.predicate_root(id).ok_or(ShapeError::Malformed)?;
            return self.value(root, child, sink).map(|()| Checked::Kept);
        }
        let component = self.names.id(NameTable::DataComponentType, name);
        match (roots, component) {
            (Roots::Predicate, Some(_)) => Ok(Checked::Kept),
            (Roots::PredicateOnly, Some(component)) => Ok(Checked::Failed {
                key: Rejected::Check(ComponentType(component)),
                error: ShapeError::Malformed,
            }),
            (Roots::Component | Roots::Predicate | Roots::PredicateOnly, _) => {
                Err(ShapeError::Malformed)
            }
        }
    }

    fn components<S: SavedSink>(
        self,
        map: &mut NbtCompound,
        removals: Removals,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let mut failed = None;
        map.child_tags.retain_mut(|(name, child)| {
            if failed.is_some() {
                return true;
            }
            let rejected = match self.component(name, child, removals, sink) {
                Ok(Checked::Kept) => return true,
                Ok(Checked::Failed { key, error }) => sink.rejected(key, error),
                Err(error) => Err(error),
            };
            rejected.map_err(|error| failed = Some(error)).is_err()
        });
        failed.map_or(Ok(()), Err)
    }

    fn component<S: SavedSink>(
        self,
        name: &str,
        child: &mut NbtTag,
        removals: Removals,
        sink: &mut S,
    ) -> Result<Checked, ShapeError> {
        let (removal, name) = match (removals, name.strip_prefix(REMOVAL_MARKER)) {
            (Removals::Allowed, Some(name)) => (true, name),
            _ => (false, name),
        };
        let component = location(name)
            .ok()
            .and_then(|name| self.names.id(NameTable::DataComponentType, name))
            .map(ComponentType)
            .filter(|component| self.table.component_root(*component).is_some());
        let unknown = if removal {
            Rejected::Removal
        } else {
            Rejected::Unknown
        };
        let Some(component) = component else {
            return Ok(Checked::Failed {
                key: unknown,
                error: ShapeError::Malformed,
            });
        };
        if removal {
            return Ok(Checked::Kept);
        }
        let root = self
            .table
            .component_root(component)
            .ok_or(ShapeError::Malformed)?;
        sink.component(component, child)?;
        Ok(match self.value(root, child, sink) {
            Ok(()) => Checked::Kept,
            Err(error) => Checked::Failed {
                key: Rejected::Value(component),
                error,
            },
        })
    }

    fn choice<S: SavedSink>(
        self,
        kind: Tag,
        order: Option<&[u8]>,
        cases: &[NodeId],
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let (key, registry) = match kind {
            Tag::Bool => {
                let slots = order.map_or(cases.len(), <[u8]>::len);
                for slot in 0..slots {
                    let index = match order {
                        Some(order) => order.get(slot).map(|index| usize::from(*index)),
                        None => Some(slot),
                    };
                    let case = *index
                        .and_then(|index| cases.get(index))
                        .ok_or(ShapeError::Malformed)?;
                    if self.value(case, tag, &mut Probe).is_ok() {
                        return self.value(case, tag, sink);
                    }
                }
                return Err(ShapeError::Malformed);
            }
            Tag::Word { key, .. } => (key, None),
            Tag::Entry { key, registry } => (key, Some(registry)),
        };
        let map = compound(tag)?;
        let index = {
            let name = child(map, key).ok_or(ShapeError::Malformed)?;
            if let Some(registry) = registry.filter(|_| matches!(name, NbtTag::String(_))) {
                sink.entry(registry, name)?;
            }
            let NbtTag::String(name) = name else {
                return Err(ShapeError::Malformed);
            };
            match (kind, registry) {
                (Tag::Word { words, .. }, _) => words
                    .iter()
                    .position(|word| *word == name.as_str())
                    .ok_or(ShapeError::Malformed)?,
                (_, Some(registry)) => {
                    let id = self
                        .names
                        .id(registry, location(name)?)
                        .ok_or(ShapeError::Malformed)?;
                    usize::from(id)
                }
                _ => return Err(ShapeError::Malformed),
            }
        };
        let case = *cases.get(index).ok_or(ShapeError::Malformed)?;
        match self.peel(case)? {
            (_, Shape::Unit) => Ok(()),
            (_, Shape::Record { fields, .. }) => self.fields(fields, map, sink),
            _ => Err(ShapeError::Malformed),
        }
    }

    fn record<S: SavedSink>(
        self,
        fields: &[Field],
        bare: Option<u8>,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        match (tag, bare) {
            (NbtTag::Compound(map), Some(bare)) if self.bare_text(fields, bare) => {
                if self.fields(fields, map, &mut Probe).is_ok() {
                    return self.fields(fields, map, sink);
                }
                let mut tag = NbtTag::Compound(core::mem::take(map));
                let walked = self.bare(fields, bare, &mut tag, sink);
                if let NbtTag::Compound(walked) = tag {
                    *map = walked;
                }
                walked
            }
            (NbtTag::Compound(map), _) => self.fields(fields, map, sink),
            (tag, Some(bare)) => self.bare(fields, bare, tag, sink),
            (_, None) => Err(ShapeError::Malformed),
        }
    }

    fn bare_text(self, fields: &[Field], bare: u8) -> bool {
        fields
            .get(usize::from(bare))
            .is_some_and(|field| matches!(self.peel(field.shape), Ok((_, Shape::Text))))
    }

    fn bare<S: SavedSink>(
        self,
        fields: &[Field],
        bare: u8,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let field = fields.get(usize::from(bare)).ok_or(ShapeError::Malformed)?;
        self.value(field.shape, tag, sink)?;
        for (index, field) in fields.iter().enumerate() {
            if index != usize::from(bare) && self.required(field)? {
                return Err(ShapeError::Malformed);
            }
        }
        Ok(())
    }

    fn required(self, field: &Field) -> Result<bool, ShapeError> {
        let optional = matches!(self.shape(field.shape)?, Shape::Optional(_));
        Ok(field.default == FieldDefault::Absent && !optional)
    }

    fn fields<S: SavedSink>(
        self,
        fields: &[Field],
        map: &mut NbtCompound,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        for field in fields {
            let given = match (field.held, child(map, field.name)) {
                (Held::Yes, Some(child)) => match field.read {
                    Read::Strict => {
                        self.value(field.shape, child, sink)?;
                        true
                    }
                    Read::Lenient if self.value(field.shape, child, &mut Probe).is_ok() => {
                        self.value(field.shape, child, sink)?;
                        true
                    }
                    Read::Lenient => false,
                },
                (Held::Yes | Held::No, _) => false,
            };
            if !given && self.required(field)? {
                return Err(ShapeError::Malformed);
            }
        }
        Ok(())
    }

    fn stack<S: SavedSink>(self, tag: &mut NbtTag, sink: &mut S) -> Result<(), ShapeError> {
        let map = match tag {
            NbtTag::String(_) => return item(tag, sink),
            NbtTag::Compound(map) => map,
            _ => return Err(ShapeError::Malformed),
        };
        let mut named = false;
        for (name, child) in &mut map.child_tags {
            match (name.as_str(), child) {
                (ID, id @ NbtTag::String(_)) => {
                    item(id, sink)?;
                    named = true;
                }
                (ID, _) => return Err(ShapeError::Malformed),
                (COUNT, count) => number(count).map(drop)?,
                (COMPONENTS, NbtTag::Compound(components)) => {
                    self.components(components, Removals::Allowed, sink)?;
                }
                (COMPONENTS, _) => return Err(ShapeError::Malformed),
                _ => {}
            }
        }
        check(named)
    }

    fn slots<S: SavedSink>(
        self,
        max: u32,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let NbtTag::List(slots) = tag else {
            return Err(ShapeError::Malformed);
        };
        check(u32::try_from(slots.len()).is_ok_and(|count| count <= max))?;
        for slot in slots {
            let map = compound(slot)?;
            number(child(map, SLOT).ok_or(ShapeError::Malformed)?)?;
            self.stack(child(map, ITEM).ok_or(ShapeError::Malformed)?, sink)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Removals {
    Allowed,
    Refused,
}

fn check(holds: bool) -> Result<(), ShapeError> {
    if holds {
        Ok(())
    } else {
        Err(ShapeError::Malformed)
    }
}

fn compound(tag: &mut NbtTag) -> Result<&mut NbtCompound, ShapeError> {
    match tag {
        NbtTag::Compound(map) => Ok(map),
        _ => Err(ShapeError::Malformed),
    }
}

fn number(tag: &NbtTag) -> Result<Number, ShapeError> {
    Number::of(tag).ok_or(ShapeError::Malformed)
}

fn float(range: FloatRange, tag: &NbtTag) -> Result<(), ShapeError> {
    check(range.contains(number(tag)?.float()))
}

fn numbers(tag: &NbtTag, count: usize) -> Result<(), ShapeError> {
    let length = match tag {
        NbtTag::List(list) => {
            for element in list {
                number(element)?;
            }
            list.len()
        }
        NbtTag::ByteArray(array) => array.len(),
        NbtTag::IntArray(array) => array.len(),
        NbtTag::LongArray(array) => array.len(),
        _ => return Err(ShapeError::Malformed),
    };
    check(length == count)
}

fn bounds(tag: &mut NbtTag) -> Result<(), ShapeError> {
    let map = match tag {
        NbtTag::Compound(map) => map,
        tag => return number(tag).map(drop),
    };
    let mut bound = |key: &str| {
        child(map, key)
            .map(|tag| number(tag).map(Number::double))
            .transpose()
    };
    match (bound(MIN)?, bound(MAX)?) {
        (Some(min), Some(max)) => check(min <= max),
        _ => Ok(()),
    }
}

fn string(tag: &NbtTag) -> Result<&str, ShapeError> {
    match tag {
        NbtTag::String(text) => Ok(text),
        _ => Err(ShapeError::Malformed),
    }
}

fn location(text: &str) -> Result<ResourceLocation<'_>, ShapeError> {
    ResourceLocation::read(text).map_err(|_| ShapeError::Malformed)
}

fn entry<S: SavedSink>(table: NameTable, tag: &mut NbtTag, sink: &mut S) -> Result<(), ShapeError> {
    let NbtTag::String(name) = tag else {
        return Err(ShapeError::Malformed);
    };
    location(name)?;
    sink.entry(table, tag)
}

fn entry_set<S: SavedSink>(
    table: NameTable,
    tag: &mut NbtTag,
    sink: &mut S,
) -> Result<(), ShapeError> {
    match tag {
        NbtTag::String(name) => match name.strip_prefix(TAG_MARKER) {
            Some(tag) => location(tag).map(drop),
            None => entry(table, tag, sink),
        },
        NbtTag::List(names) => {
            for name in names {
                entry(table, name, sink)?;
            }
            Ok(())
        }
        _ => Err(ShapeError::Malformed),
    }
}

fn item<S: SavedSink>(tag: &mut NbtTag, sink: &mut S) -> Result<(), ShapeError> {
    let NbtTag::String(name) = tag else {
        return Err(ShapeError::Malformed);
    };
    check(!is_air(location(name)?))?;
    sink.entry(NameTable::Item, tag)
}

fn nbt(form: NbtForm, tag: &NbtTag) -> Result<(), ShapeError> {
    match (form, tag) {
        (NbtForm::Network, _)
        | (NbtForm::Snbt | NbtForm::Compound, NbtTag::String(_) | NbtTag::Compound(_)) => Ok(()),
        (NbtForm::Snbt | NbtForm::Compound, _) => Err(ShapeError::Malformed),
    }
}

fn typed_nbt(tag: &NbtTag) -> Result<(), ShapeError> {
    match tag {
        NbtTag::String(_) => Ok(()),
        NbtTag::Compound(map) => match map.get(ID) {
            Some(NbtTag::String(id)) => location(id).map(drop),
            _ => Err(ShapeError::Malformed),
        },
        _ => Err(ShapeError::Malformed),
    }
}

fn multimap(map: &NbtCompound, max: u32) -> Result<(), ShapeError> {
    let mut count: usize = 0;
    for (_, values) in &map.child_tags {
        let NbtTag::List(values) = values else {
            return Err(ShapeError::Malformed);
        };
        for value in values {
            string(value)?;
        }
        count = count.saturating_add(values.len());
    }
    let within = |count: usize| u32::try_from(count).is_ok_and(|count| count <= max);
    check(within(map.child_tags.len()) && within(count))
}

fn child<'m>(map: &'m mut NbtCompound, key: &str) -> Option<&'m mut NbtTag> {
    map.child_tags
        .iter_mut()
        .find_map(|(name, tag)| (name == key).then_some(tag))
}
