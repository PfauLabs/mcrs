use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_item_shape::Bare;
use mcrs_minecraft_item_shape::EmptyStack;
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

use crate::page_bound::count_fits;
use crate::page_bound::string_fits;
use crate::scalar::Scalar;
use crate::stack_key::COMPONENTS;
use crate::stack_key::COUNT;
use crate::stack_key::ID;
use crate::stack_key::ITEM;
use crate::stack_key::MAX;
use crate::stack_key::MAX_COUNT;
use crate::stack_key::MIN;
use crate::stack_key::REMOVAL_MARKER;
use crate::stack_key::SLOT;
use crate::stack_key::TAG_MARKER;

const CHANNELS: usize = 3;

pub trait SavedSink {
    const REWRITES: bool = true;

    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError>;

    fn keeps(&mut self, table: NameTable, member: &NbtTag) -> bool;

    fn tag_set(&mut self, _table: NameTable, _set: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag, place: TextPlace) -> Result<(), ShapeError>;

    fn stack(&mut self, item: Option<&str>, components: &mut NbtCompound);

    fn component_key(&mut self, name: &mut String);

    fn predicate(&mut self, id: u16, value: &mut NbtTag) -> bool;

    fn component_predicate(&mut self, name: &str, value: &mut NbtTag) -> bool;

    fn component(&mut self, component: ComponentType, value: &mut NbtTag)
    -> Result<(), ShapeError>;

    fn losses(&self) -> u64 {
        0
    }

    fn set_losses(&mut self, _losses: u64) {}
}

#[derive(Default)]
struct Probe {
    losses: u64,
}

impl SavedSink for Probe {
    const REWRITES: bool = false;

    fn entry(&mut self, _: NameTable, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn keeps(&mut self, _: NameTable, _: &NbtTag) -> bool {
        true
    }

    fn text(&mut self, _: &mut NbtTag, _: TextPlace) -> Result<(), ShapeError> {
        Ok(())
    }

    fn stack(&mut self, _: Option<&str>, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &mut alloc::string::String) {}

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, _: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn losses(&self) -> u64 {
        self.losses
    }

    fn set_losses(&mut self, losses: u64) {
        self.losses = losses;
    }
}

fn probes(read: impl FnOnce(&mut Probe) -> Result<(), ShapeError>) -> bool {
    let mut probe = Probe::default();
    read(&mut probe).is_ok() && probe.losses == 0
}

pub fn walk_saved<L: NameLookup, S: SavedSink>(
    table: ShapeTable<'_>,
    node: NodeId,
    tag: &mut NbtTag,
    names: &L,
    sink: &mut S,
) -> Result<(), ShapeError> {
    Walk::new(table, names).value(node, tag, sink)
}

pub fn walk_stack<L: NameLookup, S: SavedSink>(
    table: ShapeTable<'_>,
    stack: &mut NbtTag,
    names: &L,
    sink: &mut S,
) -> Result<(), ShapeError> {
    Walk::new(table, names).stack(stack, sink)
}

pub fn walk_components<L: NameLookup, S: SavedSink>(
    table: ShapeTable<'_>,
    components: &mut NbtCompound,
    names: &L,
    sink: &mut S,
) {
    Walk::new(table, names).components(components, Removals::Allowed, sink);
}

enum Checked {
    Kept,
    Failed { counted: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextPlace {
    Strict,
    Lenient,
}

struct Walk<'t, 'n, L> {
    table: ShapeTable<'t>,
    names: &'n L,
    place: TextPlace,
}

impl<L> Clone for Walk<'_, '_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for Walk<'_, '_, L> {}

impl<'t, 'n, L: NameLookup> Walk<'t, 'n, L> {
    fn new(table: ShapeTable<'t>, names: &'n L) -> Self {
        Self {
            table,
            names,
            place: TextPlace::Lenient,
        }
    }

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
            | Shape::FixedInt(IntForm::Plain | IntForm::IntColour)
            | Shape::Long
            | Shape::Double => number(tag).map(drop),
            Shape::Int { min, max, .. } => {
                let int = number(tag)?.int().ok_or(ShapeError::Malformed)?;
                check((*min..=*max).contains(&int))
            }
            Shape::Float(range) => float(*range, tag),
            Shape::FixedInt(IntForm::Colour) => match Scalar::of_tag(tag) {
                Some(_) => Ok(()),
                None => numbers(tag, CHANNELS),
            },
            Shape::Position => numbers(tag, CHANNELS),
            Shape::String { max, chars } => {
                let text = string(tag)?;
                check(string_fits(text, *max, *chars))
            }
            Shape::Name => location(string(tag)?).map(drop),
            Shape::TagName => {
                let tag = string(tag)?.strip_prefix(TAG_MARKER);
                location(tag.ok_or(ShapeError::Malformed)?).map(drop)
            }
            Shape::Entry(table) => entry(*table, tag, sink),
            Shape::Word(words) => {
                let text = string(tag)?;
                check(words.iter().any(|word| word.name == text))
            }
            Shape::Text => match tag {
                NbtTag::String(_) | NbtTag::Compound(_) | NbtTag::List(_) => {
                    sink.text(tag, self.place)
                }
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
            } => match self.table.node(*item) {
                Some(Shape::WireStack(EmptyStack::Allowed)) => self.slots(*max, tag, sink),
                _ => self.list(*item, *min, *max, *single, tag, sink),
            },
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

    fn accepts(self, node: NodeId, tag: &mut NbtTag) -> bool {
        probes(|probe| self.value(node, tag, probe))
    }

    fn rewrite<S: SavedSink>(
        self,
        node: NodeId,
        accepted: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        if S::REWRITES {
            self.value(node, accepted, sink)
        } else {
            Ok(())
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
                list.retain(|element| self.holds_member(item, element, sink));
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
        check(count_fits(count, min, max))
    }

    fn holds_member<S: SavedSink>(self, item: NodeId, member: &NbtTag, sink: &mut S) -> bool {
        match (self.table.node(item), member) {
            (Some(Shape::Entry(table)), member) => sink.keeps(*table, member),
            (Some(Shape::Record { fields, .. }), NbtTag::Compound(record)) => {
                fields.iter().all(|field| {
                    let Some(Shape::Entry(table)) = self.table.node(field.shape) else {
                        return true;
                    };
                    record
                        .get(field.name)
                        .is_none_or(|key| sink.keeps(*table, key))
                })
            }
            _ => true,
        }
    }

    fn array(
        self,
        item: NodeId,
        elements: impl Iterator<Item = NbtTag>,
    ) -> Result<usize, ShapeError> {
        let mut count: usize = 0;
        for mut element in elements {
            check(probes(|probe| self.value(item, &mut element, probe)))?;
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
        for at in 0..map.child_tags.len() {
            let Some((name, child)) = map.child_tags.get_mut(at) else {
                break;
            };
            let read = (name.as_ptr(), name.len());
            let mut named = NbtTag::String(core::mem::take(name));
            let walked = self.value(key, &mut named, sink);
            if let NbtTag::String(mapped) = named {
                *name = mapped;
            }
            walked?;
            let replaced = read != (name.as_ptr(), name.len());
            self.value(value, child, sink)?;
            if replaced {
                check(!repeated(&map.child_tags, at))?;
            }
        }
        Ok(())
    }

    fn keyed_map<S: SavedSink>(
        self,
        roots: Roots,
        max: u32,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let map = compound(tag)?;
        check(count_fits(map.child_tags.len(), 0, max))?;
        match roots {
            Roots::Component => {
                if S::REWRITES {
                    sink.stack(None, map);
                }
                self.components(map, Removals::Refused, sink);
            }
            Roots::Predicate | Roots::PredicateOnly => self.predicates(roots, map, sink),
        }
        Ok(())
    }

    fn predicates<S: SavedSink>(self, roots: Roots, map: &mut NbtCompound, sink: &mut S) {
        retain_checked(map, sink, |name, child, sink| {
            sink.component_key(name);
            self.predicate(roots, name, child, sink)
        });
    }

    fn predicate<S: SavedSink>(
        self,
        roots: Roots,
        name: &str,
        child: &mut NbtTag,
        sink: &mut S,
    ) -> Checked {
        let failed = Checked::Failed { counted: true };
        let text = name;
        let name = match location(name) {
            Ok(name) => name,
            Err(_) => return failed,
        };
        if let Some(id) = self.names.id(NameTable::DataComponentPredicateType, name) {
            if !sink.predicate(id, child) {
                return failed;
            }
            let Some(root) = self.table.predicate_root(id) else {
                return failed;
            };
            return self
                .value(root, child, sink)
                .map_or(failed, |()| Checked::Kept);
        }
        let component = self.names.id(NameTable::DataComponentType, name);
        match (roots, component) {
            (Roots::Predicate, Some(_)) if sink.component_predicate(text, child) => Checked::Kept,
            (Roots::Component | Roots::Predicate | Roots::PredicateOnly, _) => failed,
        }
    }

    fn components<S: SavedSink>(self, map: &mut NbtCompound, removals: Removals, sink: &mut S) {
        let within = Self {
            place: TextPlace::Strict,
            ..self
        };
        retain_checked(map, sink, |name, child, sink| {
            within.component(name, child, removals, sink)
        });
    }

    fn component<S: SavedSink>(
        self,
        name: &mut String,
        child: &mut NbtTag,
        removals: Removals,
        sink: &mut S,
    ) -> Checked {
        sink.component_key(name);
        let (removal, name) = match (removals, name.strip_prefix(REMOVAL_MARKER)) {
            (Removals::Allowed, Some(name)) => (true, name),
            _ => (false, name.as_str()),
        };
        let resolved = location(name)
            .ok()
            .and_then(|name| self.names.id(NameTable::DataComponentType, name))
            .map(ComponentType)
            .and_then(|component| Some((component, self.table.component_root(component)?)));
        let Some((component, root)) = resolved else {
            return Checked::Failed { counted: !removal };
        };
        if removal {
            return Checked::Kept;
        }
        let walked = sink
            .component(component, child)
            .and_then(|()| self.value(root, child, sink));
        match walked {
            Ok(()) => Checked::Kept,
            Err(_) => Checked::Failed { counted: true },
        }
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
                    if self.accepts(case, tag) {
                        return self.rewrite(case, tag, sink);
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
        bare: Option<Bare>,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let Some(bare) = bare else {
            return self.fields(fields, compound(tag)?, sink);
        };
        if let NbtTag::Compound(map) = tag {
            if !self.table.bare_is_compound(fields, bare) {
                return self.fields(fields, map, sink);
            }
            if probes(|probe| self.fields(fields, map, probe)) {
                return if S::REWRITES {
                    self.fields(fields, map, sink)
                } else {
                    Ok(())
                };
            }
        }
        self.bare(fields, bare, tag, sink)
    }

    fn bare<S: SavedSink>(
        self,
        fields: &[Field],
        bare: Bare,
        tag: &mut NbtTag,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        let at = usize::from(bare.field());
        let node = self.table.bare_node(fields, bare);
        let node = node.ok_or(ShapeError::Malformed)?;
        self.value(node, tag, sink)?;
        for (index, field) in fields.iter().enumerate() {
            if index != at && self.required(field)? {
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
                    Read::Lenient if self.accepts(field.shape, child) => {
                        self.rewrite(field.shape, child, sink)?;
                        true
                    }
                    Read::Lenient => {
                        if S::REWRITES {
                            map.child_tags.retain(|(name, _)| name != field.name);
                        }
                        false
                    }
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
        if S::REWRITES {
            let (mut id, mut components) = (None, None);
            for (name, child) in &mut map.child_tags {
                match (name.as_str(), child) {
                    (ID, NbtTag::String(item)) => {
                        id.get_or_insert(item.as_str());
                    }
                    (COMPONENTS, NbtTag::Compound(map)) => {
                        components.get_or_insert(map);
                    }
                    _ => {}
                }
            }
            if let Some((id, components)) = id.zip(components) {
                sink.stack(Some(id), components);
            }
        }
        let mut named = false;
        for (name, child) in &mut map.child_tags {
            match (name.as_str(), child) {
                (ID, id @ NbtTag::String(_)) => {
                    item(id, sink)?;
                    named = true;
                }
                (ID, _) => return Err(ShapeError::Malformed),
                (COUNT, count) => {
                    let count = number(count)?.int().ok_or(ShapeError::Malformed)?;
                    check((1..=MAX_COUNT).contains(&count))?;
                }
                (COMPONENTS, NbtTag::Compound(components)) => {
                    self.components(components, Removals::Allowed, sink);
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
        check(count_fits(slots.len(), 0, max))?;
        for slot in slots {
            let map = compound(slot)?;
            let slot = number(child(map, SLOT).ok_or(ShapeError::Malformed)?)?
                .int()
                .ok_or(ShapeError::Malformed)?;
            check(u32::try_from(slot).is_ok_and(|slot| slot < max))?;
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

fn retain_checked<S: SavedSink>(
    map: &mut NbtCompound,
    sink: &mut S,
    mut check: impl FnMut(&mut String, &mut NbtTag, &mut S) -> Checked,
) {
    map.child_tags.retain_mut(|(name, child)| {
        let losses = sink.losses();
        let Checked::Failed { counted } = check(name, child, sink) else {
            return true;
        };
        sink.set_losses(losses.saturating_add(u64::from(counted || !S::REWRITES)));
        !S::REWRITES
    });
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

fn number(tag: &NbtTag) -> Result<Scalar<'_>, ShapeError> {
    Scalar::of_tag(tag).ok_or(ShapeError::Malformed)
}

fn float(range: FloatRange, tag: &NbtTag) -> Result<(), ShapeError> {
    check(range.contains(number(tag)?.float().ok_or(ShapeError::Malformed)?))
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
            .map(|tag| number(tag)?.double().ok_or(ShapeError::Malformed))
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

fn repeated(entries: &[(String, NbtTag)], at: usize) -> bool {
    let Some((name, _)) = entries.get(at) else {
        return false;
    };
    entries
        .iter()
        .enumerate()
        .any(|(other, (held, _))| other != at && held == name)
}

fn location(text: &str) -> Result<ResourceLocation<'_>, ShapeError> {
    ResourceLocation::parse(text).ok_or(ShapeError::Malformed)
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
        NbtTag::String(name) if name.starts_with(TAG_MARKER) => {
            location(name.strip_prefix(TAG_MARKER).ok_or(ShapeError::Malformed)?)?;
            sink.tag_set(table, tag)
        }
        NbtTag::String(_) if sink.keeps(table, tag) => entry(table, tag, sink),
        NbtTag::String(_) => {
            *tag = NbtTag::List(Vec::new());
            Ok(())
        }
        NbtTag::List(names) => {
            names.retain(|name| sink.keeps(table, name));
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
    let within = |count: usize| count_fits(count, 0, max);
    check(within(map.child_tags.len()) && within(count))
}

fn child<'m>(map: &'m mut NbtCompound, key: &str) -> Option<&'m mut NbtTag> {
    map.child_tags
        .iter_mut()
        .find_map(|(name, tag)| (name == key).then_some(tag))
}
