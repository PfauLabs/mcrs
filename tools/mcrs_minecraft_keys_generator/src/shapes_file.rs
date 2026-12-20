use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write as _;
use std::ptr;

use mcrs_minecraft_reports::registries::{Report, ordered};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::{Encode, VarInt};
use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::constant_name;
use crate::error::KeysError;
use crate::shape_file::{
    self, ArrayForm, COMPONENT_TYPE, ChoiceShape, EmptyStack, EntryOrInlineShape, Field,
    FieldDefault, FloatRange, Held, InlineForm, IntForm, KeyedMapShape, KeyedValue, ListShape,
    MultimapShape, NbtForm, Node, NodeId, Number, OutOfRange, PREDICATE_TYPE, Prefixed,
    ReadConstant, Scalar, ShapeFile, Single, SkipConstants, StringShape, Tag, Write, mismatch,
};

const COMPONENT_KEY: &str = "data_component_type";
const PREDICATE_KEY: &str = "data_component_predicate_type";
const NAME_MAX: u32 = 32767;
const WALK: &str = "const fn walk(node: u16) -> Root {\n    \
     Root { node: NodeId(node), wire: WireRead::Walk, equality: Equality::Walk }\n}\n\n";
const HISTORICAL_IMPORTS: &str = "use crate::{ArrayForm, CharRange, Equality, Field, FieldDefault, \
     FloatRange, InlineForm, IntForm, NameTable, NbtForm, NodeId, Number, OutOfRange, Root, \
     Roots, Shape, ShapeTable, Single, Tag, Wire, WireRead, Word};\n\n";

pub(crate) fn historical_file(tables: &[String]) -> String {
    if tables.is_empty() {
        return String::new();
    }
    let mut out = String::from(HISTORICAL_IMPORTS);
    if tables.iter().any(|table| table.contains("EmptyStack::")) {
        out.push_str("use crate::EmptyStack;\n\n");
    }
    out.push_str(WALK);
    out.push_str(&tables.join("\n"));
    out
}

struct Lowering<'f> {
    file: &'f ShapeFile,
    nodes: Vec<String>,
    named: BTreeMap<&'f str, usize>,
    interned: BTreeMap<String, usize>,
}

#[derive(Clone, Copy)]
pub(crate) enum Table {
    Native,
    Historical { protocol: u32 },
}

pub(crate) fn shapes_file(
    file: &ShapeFile,
    registries: &Report,
    table: Table,
) -> Result<String, KeysError> {
    let mut lowering = Lowering {
        file,
        nodes: Vec::new(),
        named: BTreeMap::new(),
        interned: BTreeMap::new(),
    };
    file.check_levels()?;
    for (name, _) in file.named_nodes() {
        let slot = lowering.reserve();
        lowering.named.insert(name, slot);
    }
    for (name, node) in file.named_nodes() {
        let text = lowering
            .shape(node)
            .map_err(|source| in_shape("nodes", name, source))?;
        lowering.fill(lowering.named.get(name).copied(), text)?;
    }
    let mut components = Vec::new();
    for name in ordered(registries, COMPONENT_TYPE)? {
        let id = lowering
            .lower(file.component(name)?.node)
            .map_err(|source| in_shape("types", name, source))?;
        components.push(id);
    }
    let mut predicates = Vec::new();
    for name in ordered(registries, PREDICATE_TYPE)? {
        let id = lowering
            .lower(file.predicate(name)?)
            .map_err(|source| in_shape("predicates", name, source))?;
        predicates.push(id);
    }
    let mut roots = Vec::new();
    for (name, node) in file.roots() {
        let id = lowering
            .lower(node)
            .map_err(|source| in_shape("roots", name, source))?;
        roots.push((name, id));
    }
    let fields = match table {
        Table::Native => field_constants(file)?,
        Table::Historical { .. } => String::new(),
    };
    Ok(render(
        &lowering.nodes,
        &components,
        &predicates,
        &roots,
        &fields,
        table,
    ))
}

fn in_shape(section: &'static str, name: &str, source: KeysError) -> KeysError {
    KeysError::InShape {
        section,
        name: name.to_owned(),
        source: Box::new(source),
    }
}

fn field_constants(file: &ShapeFile) -> Result<String, KeysError> {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for (name, id) in file.named_nodes() {
        let Node::Record { fields, .. } = file.node(id)? else {
            continue;
        };
        for (index, field) in fields.iter().enumerate() {
            let constant = format!("{name}_{}", field.name).to_ascii_uppercase();
            let index = u8::try_from(index).map_err(|_| KeysError::TooManyFields {
                name: name.to_owned(),
            })?;
            if !seen.insert(constant.clone()) {
                return Err(KeysError::FieldConstantTwice { constant });
            }
            let _ = writeln!(out, "pub const {constant}: u8 = {index};");
        }
    }
    Ok(out)
}

fn render(
    nodes: &[String],
    components: &[usize],
    predicates: &[usize],
    roots: &[(&str, usize)],
    fields: &str,
    table: Table,
) -> String {
    let mut out = match table {
        Table::Native => String::from(
            "use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;\n\
             use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;\n\n\
             use crate::name_table::NameTable;\n\
             use crate::shape::{ArrayForm, CharRange, Equality, Field, FieldDefault, FloatRange, InlineForm, \
             IntForm, NbtForm, NodeId, Number, OutOfRange, Root, RootId, Roots, Shape, Single, Tag, Wire, WireRead, Word};\n\
             use crate::shape_table::ShapeTable;\n\n",
        ),
        Table::Historical { .. } => String::new(),
    };
    out.push_str(fields);
    out.push('\n');
    let suffix = match table {
        Table::Native => String::new(),
        Table::Historical { protocol } => format!("_{protocol}"),
    };
    let _ = writeln!(out, "static NODES{suffix}: [Shape; {}] = [", nodes.len());
    for node in nodes {
        let _ = writeln!(out, "    {node},");
    }
    out.push_str("];\n\n");
    if matches!(table, Table::Native) {
        out.push_str(WALK);
    }
    match table {
        Table::Native => {
            out.push_str("static COMPONENTS: [Root; DataComponentType::ALL.len()] = [\n");
        }
        Table::Historical { .. } => {
            let _ = writeln!(
                out,
                "static COMPONENTS{suffix}: [Root; {}] = [",
                components.len()
            );
        }
    }
    for id in components {
        let _ = writeln!(out, "    walk({id}),");
    }
    out.push_str("];\n\n");
    match table {
        Table::Native => {
            out.push_str(
                "static PREDICATES: [NodeId; DataComponentPredicateType::ALL.len()] = [\n",
            );
        }
        Table::Historical { .. } => {
            let _ = writeln!(
                out,
                "static PREDICATES{suffix}: [NodeId; {}] = [",
                predicates.len()
            );
        }
    }
    for id in predicates {
        let _ = writeln!(out, "    NodeId({id}),");
    }
    out.push_str("];\n\n");
    if matches!(table, Table::Native) {
        for (index, (name, _)) in roots.iter().enumerate() {
            let _ = writeln!(
                out,
                "pub const {}_ROOT: RootId = RootId::Named({index});",
                name.to_ascii_uppercase()
            );
        }
        out.push('\n');
    }
    let _ = writeln!(out, "static NAMED{suffix}: [NodeId; {}] = [", roots.len());
    for (_, id) in roots {
        let _ = writeln!(out, "    NodeId({id}),");
    }
    out.push_str("];\n\n");
    match table {
        Table::Native => out.push_str(
            "pub static SHAPES: ShapeTable<'static> = ShapeTable::new(&NODES, &COMPONENTS, &PREDICATES, &NAMED);\n",
        ),
        Table::Historical { protocol } => {
            let _ = writeln!(
                out,
                "pub static SHAPES_{protocol}: ShapeTable<'static> = ShapeTable::new(&NODES{suffix}, &COMPONENTS{suffix}, &PREDICATES{suffix}, &NAMED{suffix});"
            );
        }
    }
    out
}

impl<'f> Lowering<'f> {
    fn reserve(&mut self) -> usize {
        self.nodes.push(String::new());
        self.nodes.len() - 1
    }

    fn fill(&mut self, slot: Option<usize>, text: String) -> Result<(), KeysError> {
        let slot = slot
            .and_then(|slot| self.nodes.get_mut(slot))
            .ok_or(KeysError::NoSlot)?;
        *slot = text;
        Ok(())
    }

    fn lower(&mut self, node: NodeId) -> Result<usize, KeysError> {
        if let Node::Use(name) = self.file.node(node)? {
            return self
                .named
                .get(name.as_str())
                .copied()
                .ok_or_else(|| KeysError::NoNodeNamed { name: name.clone() });
        }
        let text = self.shape(node)?;
        if let Some(slot) = self.interned.get(&text) {
            return Ok(*slot);
        }
        let slot = self.reserve();
        self.fill(Some(slot), text.clone())?;
        self.interned.insert(text, slot);
        Ok(slot)
    }

    fn id(&mut self, node: NodeId) -> Result<String, KeysError> {
        Ok(format!("NodeId({})", self.lower(node)?))
    }

    fn resolve(&self, node: NodeId) -> Result<&'f Node, KeysError> {
        match self.file.node(node)? {
            Node::Use(name) => self.resolve(self.file.named(name)?),
            other => Ok(other),
        }
    }

    fn shape(&mut self, node: NodeId) -> Result<String, KeysError> {
        Ok(match self.file.node(node)? {
            Node::Unit => "Shape::Unit".to_owned(),
            Node::Bool => "Shape::Bool".to_owned(),
            Node::Byte(form) => format!("Shape::Byte(OutOfRange::{})", out_of_range(*form)),
            Node::Int(range) => format!(
                "Shape::Int {{ min: {}, max: {}, wire: Wire::{} }}",
                range.min.unwrap_or(i32::MIN),
                range.max.unwrap_or(i32::MAX),
                match range.wire {
                    shape_file::Wire::Unchecked => "Unchecked",
                    shape_file::Wire::Checked => "Checked",
                }
            ),
            Node::FixedInt(form) => format!("Shape::FixedInt(IntForm::{})", int_form(*form)),
            Node::Long => "Shape::Long".to_owned(),
            Node::Float(range) => format!("Shape::Float({})", float_range(*range)),
            Node::Double => "Shape::Double".to_owned(),
            Node::String(string) => format!(
                "Shape::String {{ max: {}, chars: {} }}",
                string.max.unwrap_or(NAME_MAX),
                match string.chars {
                    Some([first, last]) =>
                        format!("Some(CharRange {{ first: {first}, last: {last} }})"),
                    None => "None".to_owned(),
                }
            ),
            Node::Name => "Shape::Name".to_owned(),
            Node::Entry(registry) => format!("Shape::Entry({})", name_table(registry)?),
            Node::Word(words) => {
                let words: Vec<String> = words
                    .iter()
                    .map(|word| format!("Word::new({}, {:?})", word.id, word.name))
                    .collect();
                format!("Shape::Word(&[{}])", words.join(", "))
            }
            Node::Text => "Shape::Text".to_owned(),
            Node::Nbt(form) => format!("Shape::Nbt(NbtForm::{})", nbt_form(*form)),
            Node::Position => "Shape::Position".to_owned(),
            Node::Bounds(number) => format!("Shape::Bounds(Number::{})", number_word(*number)),
            Node::Optional(item) => format!("Shape::Optional({})", self.id(*item)?),
            Node::List(list) => format!(
                "Shape::List {{ item: {}, min: {}, max: {}, single: Single::{} }}",
                self.id(list.item)?,
                list.min.unwrap_or(0),
                list.max.unwrap_or(u32::MAX),
                match list.single {
                    Single::List => "List",
                    Single::Bare => "Bare",
                }
            ),
            Node::Repeat(repeat) => format!(
                "Shape::Repeat {{ item: {}, count: {}, saved: ArrayForm::{} }}",
                self.id(repeat.item)?,
                repeat.count,
                match repeat.saved {
                    ArrayForm::List => "List",
                    ArrayForm::IntArray => "IntArray",
                }
            ),
            Node::Record { fields, bare } => self.record(fields, bare.as_deref())?,
            Node::Set(item) => format!("Shape::Set {{ item: {} }}", self.id(*item)?),
            Node::Map { key, value } => format!(
                "Shape::Map {{ key: {}, value: {} }}",
                self.id(*key)?,
                self.id(*value)?
            ),
            Node::Multimap(multimap) => self.multimap(multimap)?,
            Node::KeyedMap(map) => keyed_map(map)?,
            Node::EntryOrInline(entry) => self.entry_or_inline(entry)?,
            Node::EntrySet(registry) => format!("Shape::EntrySet({})", name_table(registry)?),
            Node::Choice(choice) => self.choice(choice)?,
            Node::Stack => "Shape::Stack".to_owned(),
            Node::WireStack(stack) => format!(
                "Shape::WireStack(EmptyStack::{})",
                match stack.empty {
                    EmptyStack::Allowed => "Allowed",
                    EmptyStack::Refused => "Refused",
                }
            ),
            Node::Slots(slots) => format!("Shape::Slots {{ max: {} }}", slots.max),
            Node::TypedNbt(registry) => format!("Shape::TypedNbt({})", name_table(registry)?),
            Node::SavedNbt(item) => format!("Shape::SavedNbt({})", self.id(*item)?),
            Node::Use(name) => return Err(KeysError::NamedNodeIsUse { name: name.clone() }),
        })
    }

    fn multimap(&mut self, multimap: &'f MultimapShape) -> Result<String, KeysError> {
        let Node::Record { fields, .. } = self.resolve(multimap.item)? else {
            return Err(KeysError::MultimapItemNotRecord);
        };
        let key = field_index(fields, &multimap.key)?;
        Ok(format!(
            "Shape::Multimap {{ item: {}, key: {key}, max: {} }}",
            self.id(multimap.item)?,
            multimap.max
        ))
    }

    fn entry_or_inline(&mut self, entry: &'f EntryOrInlineShape) -> Result<String, KeysError> {
        let inline = match &entry.inline {
            Some(inline) => format!("Some({})", self.id(*inline)?),
            None => "None".to_owned(),
        };
        let saved = match entry.saved {
            InlineForm::Both => "Both",
            InlineForm::WireOnly => "WireOnly",
        };
        Ok(format!(
            "Shape::EntryOrInline {{ registry: {}, inline: {inline}, saved: InlineForm::{saved} }}",
            name_table(&entry.registry)?
        ))
    }

    fn record(&mut self, record: &'f [Field], bare: Option<&str>) -> Result<String, KeysError> {
        let mut fields = String::new();
        for field in record {
            let default = match &field.default {
                None => "FieldDefault::Absent".to_owned(),
                Some(FieldDefault::Constant(bytes)) => {
                    format!("FieldDefault::Constant(&{bytes:?})")
                }
                Some(FieldDefault::Unread) => {
                    return Err(KeysError::DefaultNotRead {
                        field: field.name.clone(),
                    });
                }
                Some(FieldDefault::Field(name)) => {
                    format!("FieldDefault::Field({})", field_index(record, name)?)
                }
            };
            let _ = write!(
                fields,
                "Field::new({:?}, {}, {default}){}{}{}, ",
                field.name,
                self.id(field.shape)?,
                match field.write {
                    Write::Default => "",
                    Write::Always => ".written_always()",
                },
                match field.held {
                    Held::Yes => "",
                    Held::No => ".not_held()",
                },
                match field.read {
                    shape_file::Read::Strict => "",
                    shape_file::Read::Lenient => ".read_leniently()",
                }
            );
        }
        let bare = match bare {
            Some(name) => format!("Some({})", field_index(record, name)?),
            None => "None".to_owned(),
        };
        Ok(format!(
            "Shape::Record {{ fields: &[{fields}], bare: {bare} }}"
        ))
    }

    fn choice(&mut self, choice: &'f ChoiceShape) -> Result<String, KeysError> {
        let (tag, cases) = match &choice.tag {
            Tag::Bool(_) => ("Tag::Bool".to_owned(), 2),
            Tag::Entry(entry) => (
                format!(
                    "Tag::Entry {{ key: {:?}, registry: {} }}",
                    entry.key,
                    name_table(&entry.entry)?
                ),
                choice.cases.len(),
            ),
            Tag::Word(word) => (
                format!(
                    "Tag::Word {{ key: {:?}, words: &{:?} }}",
                    word.key, word.word
                ),
                word.word.len(),
            ),
        };
        if choice.cases.len() != cases {
            return Err(KeysError::TagCaseCount {
                expected: cases,
                actual: choice.cases.len(),
            });
        }
        let order = match &choice.saved {
            Some(order) => {
                let mut sorted = order.order.clone();
                sorted.sort_unstable();
                if !sorted.iter().copied().map(usize::from).eq(0..cases) {
                    return Err(KeysError::SavedOrderMismatch);
                }
                format!("Some(&{:?})", order.order)
            }
            None => "None".to_owned(),
        };
        if !matches!(choice.tag, Tag::Entry(_)) {
            check_cases(self.file, &choice.cases)?;
        }
        let mut ids = Vec::new();
        for case in &choice.cases {
            ids.push(self.id(*case)?);
        }
        Ok(format!(
            "Shape::Choice {{ tag: {tag}, order: {order}, cases: &[{}] }}",
            ids.join(", ")
        ))
    }
}

pub(crate) fn table_key(registry: &str) -> Result<String, KeysError> {
    ResourceLocation::read(registry)
        .map(|location| location.to_string())
        .map_err(|source| KeysError::BadRegistryName {
            registry: registry.to_owned(),
            source,
        })
}

pub(crate) fn name_table(registry: &str) -> Result<String, KeysError> {
    let key = table_key(registry)?;
    let constant = constant_name::constant(&key, &key)?;
    Ok(format!("NameTable::{}", constant_name::variant(&constant)))
}

fn keyed_map(map: &KeyedMapShape) -> Result<String, KeysError> {
    let keys: Vec<&str> = map.keys.iter().map(String::as_str).collect();
    let roots = match (map.value, keys.as_slice()) {
        (KeyedValue::Own, [COMPONENT_KEY]) => "Component",
        (KeyedValue::Predicate, [COMPONENT_KEY, PREDICATE_KEY]) => "Predicate",
        (KeyedValue::Predicate, [PREDICATE_KEY]) => "PredicateOnly",
        _ => {
            return Err(KeysError::KeyedMapRoots {
                keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            });
        }
    };
    Ok(format!(
        "Shape::KeyedMap {{ roots: Roots::{roots}, max: {} }}",
        map.max.unwrap_or(u32::MAX)
    ))
}

fn field_index(fields: &[Field], name: &str) -> Result<usize, KeysError> {
    fields
        .iter()
        .position(|field| field.name == name)
        .ok_or_else(|| KeysError::NoSuchField {
            name: name.to_owned(),
        })
}

fn out_of_range(form: OutOfRange) -> &'static str {
    match form {
        OutOfRange::Error => "Error",
        OutOfRange::Clamp => "Clamp",
    }
}

fn int_form(form: IntForm) -> &'static str {
    match form {
        IntForm::Plain => "Plain",
        IntForm::Colour => "Colour",
    }
}

fn nbt_form(form: NbtForm) -> &'static str {
    match form {
        NbtForm::Network => "Network",
        NbtForm::Snbt => "Snbt",
        NbtForm::Compound => "Compound",
    }
}

fn number_word(number: Number) -> &'static str {
    match number {
        Number::Int => "Int",
        Number::Double => "Double",
    }
}

fn float_range(range: FloatRange) -> String {
    match range {
        FloatRange::Any(_) => "FloatRange::Any".to_owned(),
        FloatRange::Range(limits) if limits.min_exclusive => format!(
            "FloatRange::AboveMin {{ min: {:?}, max: {:?} }}",
            limits.min, limits.max
        ),
        FloatRange::Range(limits) => format!(
            "FloatRange::Closed {{ min: {:?}, max: {:?} }}",
            limits.min, limits.max
        ),
    }
}

fn unwrap<'f>(
    table: &'f ShapeFile,
    node: NodeId,
    out: &mut Vec<u8>,
) -> Result<&'f Node, KeysError> {
    let mut node = table.resolve(node)?;
    for _ in 0..=table.node_count() {
        node = match node {
            Node::Optional(item) => {
                out.push(1);
                table.resolve(*item)?
            }
            Node::SavedNbt(item) => table.resolve(*item)?,
            other => return Ok(other),
        };
    }
    Err(KeysError::NodeReachesItself)
}

#[derive(Clone, Copy)]
struct ValueWriter<'f> {
    table: &'f ShapeFile,
}

impl ReadConstant for ValueWriter<'_> {
    fn scalar<E: de::Error>(self, shape: NodeId, scalar: Scalar<'_>) -> Result<FieldDefault, E> {
        let node = self.table.field_value(shape).map_err(E::custom)?;
        let mut bytes = Vec::new();
        self.write_scalar::<E>(node, scalar, &mut bytes)?;
        Ok(FieldDefault::Constant(bytes))
    }

    fn seq<'de, A: SeqAccess<'de>>(self, shape: NodeId, seq: A) -> Result<FieldDefault, A::Error> {
        let node = self.table.field_value(shape).map_err(de::Error::custom)?;
        let mut bytes = Vec::new();
        self.write_seq(node, seq, &mut bytes)?;
        Ok(FieldDefault::Constant(bytes))
    }

    fn map<'de, A: MapAccess<'de>>(
        self,
        shape: NodeId,
        map: Prefixed<A>,
    ) -> Result<FieldDefault, A::Error> {
        let node = self.table.field_value(shape).map_err(de::Error::custom)?;
        let mut bytes = Vec::new();
        self.write_map(node, map, &mut bytes)?;
        Ok(FieldDefault::Constant(bytes))
    }
}

pub fn parse(text: &str) -> Result<ShapeFile, KeysError> {
    let first = shape_file::read(text, SkipConstants)?;
    shape_file::read(text, ValueWriter { table: &first })
}

impl ValueWriter<'_> {
    fn write_scalar<E: de::Error>(
        self,
        node: NodeId,
        scalar: Scalar<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), E> {
        let table = self.table;
        let kind = unwrap(table, node, out).map_err(E::custom)?;
        self.scalar_of(kind, scalar, out)
    }

    fn write_seq<'de, A: SeqAccess<'de>>(
        self,
        node: NodeId,
        seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        let kind = unwrap(table, node, out).map_err(de::Error::custom)?;
        self.seq_of(kind, seq, out)
    }

    fn write_map<'de, A: MapAccess<'de>>(
        self,
        node: NodeId,
        map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        let kind = unwrap(table, node, out).map_err(de::Error::custom)?;
        self.map_of(kind, map, out)
    }

    fn scalar_of<E: de::Error>(
        self,
        kind: &Node,
        scalar: Scalar<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), E> {
        let table = self.table;
        match kind {
            Node::Bool => match scalar {
                Scalar::Bool(value) => out.push(u8::from(value)),
                _ => return Err(mismatch()),
            },
            Node::Byte(_) => var_int(i32::from(scalar.int::<u8, E>()?), out)?,
            Node::Int(range) => {
                let int: i32 = scalar.int()?;
                if range.min.is_some_and(|min| int < min) || range.max.is_some_and(|max| int > max)
                {
                    return Err(E::custom(format!("{int}: out of the range")));
                }
                var_int(int, out)?;
            }
            Node::FixedInt(_) => out.extend(scalar.int::<i32, E>()?.to_be_bytes()),
            Node::Long => out.extend(scalar.int::<i64, E>()?.to_be_bytes()),
            Node::Float(_) => out.extend(scalar.single::<E>()?.to_be_bytes()),
            Node::Double => out.extend(scalar.double::<E>()?.to_be_bytes()),
            Node::String(string) => string_value(*string, scalar.text()?, out)?,
            Node::Name => {
                let name = ResourceLocation::read(scalar.text()?).map_err(E::custom)?;
                string_bytes(&name.to_string(), out)?;
            }
            Node::Word(words) => {
                let name = scalar.text()?;
                let word = words
                    .iter()
                    .find(|word| word.name == name)
                    .ok_or_else(|| E::custom(format!("{name}: not a word of the list")))?;
                var_int(word.id, out)?;
            }
            Node::Bounds(number) => {
                for _ in 0..2 {
                    out.push(1);
                    number_value(*number, scalar, out)?;
                }
            }
            Node::List(list) => {
                one_item(list, out, |bytes| {
                    self.write_scalar(list.item, scalar, bytes)
                })?;
            }
            Node::Record {
                fields,
                bare: Some(bare),
            } => bare_record(table, fields, bare, out, |node, bytes| {
                self.write_scalar(node, scalar, bytes)
            })?,
            Node::Choice(choice) => self.scalar_choice(choice, scalar, out)?,
            _ => return Err(no_form()),
        }
        Ok(())
    }

    fn scalar_choice<E: de::Error>(
        self,
        choice: &ChoiceShape,
        scalar: Scalar<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), E> {
        match &choice.tag {
            Tag::Bool(_) => {
                for index in case_order(choice) {
                    let case = choice
                        .cases
                        .get(index)
                        .ok_or_else(|| E::custom("no case for the order"))?;
                    let mut bytes = vec![case_byte::<E>(index)?];
                    if self.write_scalar::<E>(*case, scalar, &mut bytes).is_ok() {
                        out.extend(bytes);
                        return Ok(());
                    }
                }
                Err(E::custom("no case accepts the value"))
            }
            Tag::Word(_) => Err(mismatch()),
            Tag::Entry(_) => Err(E::custom("the tag of the choice is a registry entry")),
        }
    }

    fn seq_of<'de, A: SeqAccess<'de>>(
        self,
        kind: &Node,
        seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        match kind {
            Node::List(list) => {
                let items = self.items(list.item, seq)?;
                check_count(list, items.len())?;
                counted(&items, out)
            }
            Node::Repeat(repeat) => {
                let items = self.items(repeat.item, seq)?;
                if u32::try_from(items.len()) != Ok(repeat.count) {
                    return Err(de::Error::custom(format!("not {} items", repeat.count)));
                }
                out.extend(items.concat());
                Ok(())
            }
            Node::Set(item) => {
                let items = self.items(*item, seq)?;
                let mut seen = BTreeSet::new();
                if !items.iter().all(|item| seen.insert(item.as_slice())) {
                    return Err(de::Error::custom("a set holds an element two times"));
                }
                counted(&items, out)
            }
            Node::Multimap(multimap) => self.multimap_of(multimap, seq, out),
            Node::Record {
                fields,
                bare: Some(bare),
            } => bare_record(table, fields, bare, out, |node, bytes| {
                self.write_seq(node, seq, bytes)
            }),
            Node::Choice(choice) => self.seq_choice(choice, seq, out),
            _ => Err(mismatch()),
        }
    }

    fn items<'de, A: SeqAccess<'de>>(
        self,
        item: NodeId,
        mut seq: A,
    ) -> Result<Vec<Vec<u8>>, A::Error> {
        let table = self.table;
        let mut items = Vec::new();
        loop {
            let mut bytes = Vec::new();
            let seed = ValueSeed {
                table,
                node: item,
                out: &mut bytes,
            };
            if seq.next_element_seed(seed)?.is_none() {
                return Ok(items);
            }
            items.push(bytes);
        }
    }

    fn seq_choice<'de, A: SeqAccess<'de>>(
        self,
        choice: &ChoiceShape,
        seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        if !matches!(choice.tag, Tag::Bool(_)) {
            return Err(mismatch());
        }
        let mut taken = None;
        for index in case_order(choice) {
            let case = choice
                .cases
                .get(index)
                .ok_or_else(|| de::Error::custom("no case for the order"))?;
            let kind = unwrap(table, *case, &mut Vec::new()).map_err(de::Error::custom)?;
            if !matches!(
                kind,
                Node::List(_) | Node::Repeat(_) | Node::Set(_) | Node::Multimap(_)
            ) {
                continue;
            }
            if taken.is_some() {
                return Err(de::Error::custom("two cases of a choice take a list"));
            }
            taken = Some((index, *case));
        }
        let (index, case) = taken.ok_or_else(|| de::Error::custom("no case accepts the value"))?;
        out.push(case_byte::<A::Error>(index)?);
        self.write_seq(case, seq, out)
    }

    fn multimap_of<'de, A: SeqAccess<'de>>(
        self,
        multimap: &MultimapShape,
        mut seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        let mut prefix = Vec::new();
        let Node::Record { fields, .. } =
            unwrap(table, multimap.item, &mut prefix).map_err(de::Error::custom)?
        else {
            return Err(de::Error::custom("the item of a multimap is not a record"));
        };
        let mut groups: Vec<Group> = Vec::new();
        let mut count: u32 = 0;
        while let Some(read) = seq.next_element_seed(RecordSeed { table, fields })? {
            count = count
                .checked_add(1)
                .ok_or_else(|| de::Error::custom("too many records"))?;
            let key = given(&read.entries, &multimap.key).map(<[u8]>::to_vec);
            let mut bytes = prefix.clone();
            assemble(table, fields, &read.entries, &mut bytes)?;
            match groups.iter_mut().find(|group| group.key == key) {
                Some(group) => group.records.extend(bytes),
                None => groups.push(Group {
                    key,
                    records: bytes,
                }),
            }
        }
        if count > multimap.max {
            return Err(de::Error::custom(format!(
                "more than {} records",
                multimap.max
            )));
        }
        var_int(i32::try_from(count).map_err(de::Error::custom)?, out)?;
        for group in groups {
            out.extend(group.records);
        }
        Ok(())
    }

    fn map_of<'de, A: MapAccess<'de>>(
        self,
        kind: &Node,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        match kind {
            Node::Unit => {
                if map.next_key::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("a unit is the empty map"));
                }
                Ok(())
            }
            Node::KeyedMap(_) => {
                if map.next_key::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom(
                        "a keyed map that is not empty needs registry ids",
                    ));
                }
                var_int(0, out)
            }
            Node::Bounds(number) => bounds(*number, map, out),
            Node::Record { fields, .. } => {
                let read = self.read_records(&[fields], None, map)?;
                assemble(table, fields, &read.entries, out)
            }
            Node::List(list) => one_item(list, out, |bytes| self.write_map(list.item, map, bytes)),
            Node::Choice(choice) => self.map_choice(choice, map, out),
            _ => Err(mismatch()),
        }
    }

    fn map_choice<'de, A: MapAccess<'de>>(
        self,
        choice: &ChoiceShape,
        map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let table = self.table;
        let order = match &choice.tag {
            Tag::Bool(_) => case_order(choice),
            Tag::Word(_) => (0..choice.cases.len()).collect(),
            Tag::Entry(_) => {
                return Err(de::Error::custom(
                    "the tag of the choice is a registry entry",
                ));
            }
        };
        let candidates = candidates::<A::Error>(table, choice, order)?;
        let cases: Vec<&[Field]> = candidates.iter().map(|case| case.fields).collect();
        let tag_key = match &choice.tag {
            Tag::Word(word) => Some(word.key.as_str()),
            Tag::Bool(_) | Tag::Entry(_) => None,
        };
        let read = self.read_records(&cases, tag_key, map)?;
        if let Tag::Word(word) = &choice.tag {
            let tag = read.tag.ok_or_else(|| de::Error::custom("no tag"))?;
            let index = word
                .word
                .iter()
                .position(|name| *name == tag)
                .ok_or_else(|| de::Error::custom(format!("{tag}: not a case")))?;
            let case = candidates
                .iter()
                .find(|case| case.index == index)
                .ok_or_else(|| de::Error::custom("a case of a word choice is not a record"))?;
            var_int(i32::try_from(index).map_err(de::Error::custom)?, out)?;
            out.extend(&case.prefix);
            return assemble(table, case.fields, &read.entries, out);
        }
        for case in &candidates {
            let mut bytes = vec![case_byte::<A::Error>(case.index)?];
            bytes.extend(&case.prefix);
            if assemble::<A::Error>(table, case.fields, &read.entries, &mut bytes).is_ok() {
                out.extend(bytes);
                return Ok(());
            }
        }
        Err(de::Error::custom("no case accepts the value"))
    }

    fn read_records<'de, A: MapAccess<'de>>(
        self,
        cases: &[&[Field]],
        tag: Option<&str>,
        mut map: A,
    ) -> Result<Read, A::Error> {
        let table = self.table;
        let mut read = Read {
            entries: Vec::new(),
            tag: None,
        };
        while let Some(key) = map.next_key::<String>()? {
            if tag == Some(key.as_str()) {
                read.tag = Some(map.next_value()?);
                continue;
            }
            let shape = shared_shape(table, cases, &key).map_err(de::Error::custom)?;
            let bytes = if let Some(node) = shape {
                let mut bytes = Vec::new();
                map.next_value_seed(ValueSeed {
                    table,
                    node,
                    out: &mut bytes,
                })?;
                Some(bytes)
            } else {
                map.next_value::<IgnoredAny>()?;
                None
            };
            read.entries.retain(|entry| entry.name != key);
            read.entries.push(Entry { name: key, bytes });
        }
        Ok(read)
    }
}

pub(crate) struct ValueSeed<'f, 'o> {
    pub table: &'f ShapeFile,
    pub node: NodeId,
    pub out: &'o mut Vec<u8>,
}

impl<'de> DeserializeSeed<'de> for ValueSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let kind = unwrap(self.table, self.node, self.out).map_err(de::Error::custom)?;
        let visitor = ValueVisitor {
            table: self.table,
            kind,
            out: self.out,
        };
        match kind {
            Node::Bool => deserializer.deserialize_bool(visitor),
            Node::Byte(_) => deserializer.deserialize_u8(visitor),
            Node::Int(_) | Node::FixedInt(_) => deserializer.deserialize_i32(visitor),
            Node::Long => deserializer.deserialize_i64(visitor),
            Node::Float(_) => deserializer.deserialize_f32(visitor),
            Node::Double => deserializer.deserialize_f64(visitor),
            Node::String(_) | Node::Name | Node::Word(_) => deserializer.deserialize_str(visitor),
            Node::Repeat(_) | Node::Set(_) | Node::Multimap(_) => {
                deserializer.deserialize_seq(visitor)
            }
            Node::List(list) if matches!(list.single, Single::List) => {
                deserializer.deserialize_seq(visitor)
            }
            Node::Unit | Node::KeyedMap(_) | Node::Record { bare: None, .. } => {
                deserializer.deserialize_map(visitor)
            }
            _ => deserializer.deserialize_any(visitor),
        }
    }
}

struct ValueVisitor<'f, 'o> {
    table: &'f ShapeFile,
    kind: &'f Node,
    out: &'o mut Vec<u8>,
}

impl ValueVisitor<'_, '_> {
    fn scalar<E: de::Error>(self, scalar: Scalar<'_>) -> Result<(), E> {
        ValueWriter { table: self.table }.scalar_of(self.kind, scalar, self.out)
    }
}

impl<'de> Visitor<'de> for ValueVisitor<'_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a value of the shape")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.scalar(Scalar::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        self.scalar(Scalar::Signed(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        self.scalar(Scalar::Unsigned(value))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        self.scalar(Scalar::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.scalar(Scalar::Str(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        ValueWriter { table: self.table }.seq_of(self.kind, seq, self.out)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<(), A::Error> {
        ValueWriter { table: self.table }.map_of(self.kind, map, self.out)
    }
}

fn no_form<E: de::Error>() -> E {
    E::custom("the value writer of the generator has no form for this kind")
}

fn string_value<E: de::Error>(string: StringShape, text: &str, out: &mut Vec<u8>) -> Result<(), E> {
    let max = string.max.unwrap_or(NAME_MAX);
    if text.encode_utf16().count() > usize::try_from(max).unwrap_or(usize::MAX) {
        return Err(E::custom(format!("{text}: longer than {max}")));
    }
    if let Some([first, last]) = string.chars
        && text
            .encode_utf16()
            .any(|unit| !(first..=last).contains(&u32::from(unit)))
    {
        return Err(E::custom(format!("{text}: a code unit out of its range")));
    }
    string_bytes(text, out)
}

fn number_value<E: de::Error>(
    number: Number,
    scalar: Scalar<'_>,
    out: &mut Vec<u8>,
) -> Result<(), E> {
    match number {
        Number::Int => var_int(scalar.int()?, out),
        Number::Double => {
            out.extend(scalar.double::<E>()?.to_be_bytes());
            Ok(())
        }
    }
}

fn one_item<E: de::Error>(
    list: &ListShape,
    out: &mut Vec<u8>,
    write: impl FnOnce(&mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    if matches!(list.single, Single::List) {
        return Err(mismatch());
    }
    check_count(list, 1)?;
    var_int(1, out)?;
    write(out)
}

fn check_count<E: de::Error>(list: &ListShape, count: usize) -> Result<(), E> {
    let count = u32::try_from(count).map_err(E::custom)?;
    if list.min.is_some_and(|min| count < min) || list.max.is_some_and(|max| count > max) {
        return Err(E::custom(format!("a list of {count} is out of its limits")));
    }
    Ok(())
}

fn bare_record<E: de::Error>(
    table: &ShapeFile,
    fields: &[Field],
    bare: &str,
    out: &mut Vec<u8>,
    write: impl FnOnce(NodeId, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    let field = fields
        .iter()
        .find(|field| field.name == bare)
        .ok_or_else(|| E::custom(format!("{bare}: no such field")))?;
    let mut bytes = Vec::new();
    write(
        table.field_value(field.shape).map_err(E::custom)?,
        &mut bytes,
    )?;
    let entries = [Entry {
        name: bare.to_owned(),
        bytes: Some(bytes),
    }];
    assemble(table, fields, &entries, out)
}

fn case_order(choice: &ChoiceShape) -> Vec<usize> {
    match &choice.saved {
        Some(order) => order.order.iter().copied().map(usize::from).collect(),
        None => (0..choice.cases.len()).collect(),
    }
}

fn case_byte<E: de::Error>(index: usize) -> Result<u8, E> {
    u8::try_from(index).map_err(E::custom)
}

fn counted<E: de::Error>(items: &[Vec<u8>], out: &mut Vec<u8>) -> Result<(), E> {
    var_int(i32::try_from(items.len()).map_err(E::custom)?, out)?;
    out.extend(items.concat());
    Ok(())
}

struct Group {
    key: Option<Vec<u8>>,
    records: Vec<u8>,
}

fn bounds<'de, A: MapAccess<'de>>(
    number: Number,
    mut map: A,
    out: &mut Vec<u8>,
) -> Result<(), A::Error> {
    let mut limits: [Option<Vec<u8>>; 2] = [None, None];
    while let Some(key) = map.next_key::<String>()? {
        let slot = match key.as_str() {
            "min" => &mut limits[0],
            "max" => &mut limits[1],
            other => return Err(de::Error::unknown_field(other, &["min", "max"])),
        };
        let mut bytes = Vec::new();
        match number {
            Number::Int => var_int(map.next_value()?, &mut bytes)?,
            Number::Double => bytes.extend(map.next_value::<f64>()?.to_be_bytes()),
        }
        *slot = Some(bytes);
    }
    for limit in limits {
        match limit {
            Some(bytes) => {
                out.push(1);
                out.extend(bytes);
            }
            None => out.push(0),
        }
    }
    Ok(())
}

struct Candidate<'f> {
    index: usize,
    prefix: Vec<u8>,
    fields: &'f [Field],
}

fn candidates<'f, E: de::Error>(
    table: &'f ShapeFile,
    choice: &ChoiceShape,
    order: Vec<usize>,
) -> Result<Vec<Candidate<'f>>, E> {
    let mut candidates = Vec::new();
    for index in order {
        let case = choice
            .cases
            .get(index)
            .ok_or_else(|| E::custom("no case for the order"))?;
        let mut prefix = Vec::new();
        match unwrap(table, *case, &mut prefix).map_err(E::custom)? {
            Node::Record { fields, .. } => candidates.push(Candidate {
                index,
                prefix,
                fields,
            }),
            Node::Unit
            | Node::KeyedMap(_)
            | Node::Bounds(_)
            | Node::Choice(_)
            | Node::List(ListShape {
                single: Single::Bare,
                ..
            }) => {
                return Err(E::custom(
                    "a case of a choice takes a map and is not a record",
                ));
            }
            _ => {}
        }
    }
    Ok(candidates)
}

struct Entry {
    name: String,
    bytes: Option<Vec<u8>>,
}

struct Read {
    entries: Vec<Entry>,
    tag: Option<String>,
}

struct RecordSeed<'f> {
    table: &'f ShapeFile,
    fields: &'f [Field],
}

impl<'de> DeserializeSeed<'de> for RecordSeed<'_> {
    type Value = Read;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Read, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for RecordSeed<'_> {
    type Value = Read;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a record")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Read, A::Error> {
        ValueWriter { table: self.table }.read_records(&[self.fields], None, map)
    }
}

fn shared_shape(
    table: &ShapeFile,
    cases: &[&[Field]],
    key: &str,
) -> Result<Option<NodeId>, KeysError> {
    let mut known = false;
    let mut shared = None;
    for field in cases.iter().flat_map(|fields| fields.iter()) {
        if field.name != key {
            continue;
        }
        known = true;
        if matches!(field.held, Held::No) {
            continue;
        }
        let node = table.field_value(field.shape)?;
        match shared {
            None => shared = Some(node),
            Some(first) if same_shape(table, first, node)? => {}
            Some(_) => {
                return Err(KeysError::KeyTwoShapes {
                    key: key.to_owned(),
                });
            }
        }
    }
    if !known {
        return Err(KeysError::NoSuchField {
            name: key.to_owned(),
        });
    }
    Ok(shared)
}

pub(crate) fn check_cases(table: &ShapeFile, cases: &[NodeId]) -> Result<(), KeysError> {
    let mut records = Vec::new();
    for case in cases {
        if let Node::Record { fields, .. } = unwrap(table, *case, &mut Vec::new())? {
            records.push(fields.as_slice());
        }
    }
    for field in records.iter().flat_map(|fields| fields.iter()) {
        shared_shape(table, &records, &field.name)?;
    }
    Ok(())
}

fn same_shape(table: &ShapeFile, left: NodeId, right: NodeId) -> Result<bool, KeysError> {
    let (left, right) = (table.resolve(left)?, table.resolve(right)?);
    if ptr::eq(left, right) {
        return Ok(true);
    }
    Ok(match (left, right) {
        (Node::Unit, Node::Unit)
        | (Node::Bool, Node::Bool)
        | (Node::Long, Node::Long)
        | (Node::Double, Node::Double)
        | (Node::Name, Node::Name)
        | (Node::Text, Node::Text)
        | (Node::Position, Node::Position)
        | (Node::Stack, Node::Stack) => true,
        (Node::Byte(left), Node::Byte(right)) => left == right,
        (Node::Int(left), Node::Int(right)) => left == right,
        (Node::FixedInt(left), Node::FixedInt(right)) => left == right,
        (Node::Float(left), Node::Float(right)) => left == right,
        (Node::String(left), Node::String(right)) => left == right,
        (Node::Entry(left), Node::Entry(right))
        | (Node::EntrySet(left), Node::EntrySet(right))
        | (Node::TypedNbt(left), Node::TypedNbt(right)) => left == right,
        (Node::Word(left), Node::Word(right)) => left == right,
        (Node::Nbt(left), Node::Nbt(right)) => left == right,
        (Node::Bounds(left), Node::Bounds(right)) => left == right,
        (Node::Slots(left), Node::Slots(right)) => left == right,
        (Node::WireStack(left), Node::WireStack(right)) => left == right,
        (Node::Optional(left), Node::Optional(right))
        | (Node::SavedNbt(left), Node::SavedNbt(right))
        | (Node::Set(left), Node::Set(right)) => same_shape(table, *left, *right)?,
        (Node::List(left), Node::List(right)) => {
            left.min == right.min
                && left.max == right.max
                && left.single == right.single
                && same_shape(table, left.item, right.item)?
        }
        (Node::Repeat(left), Node::Repeat(right)) => {
            left.count == right.count
                && left.saved == right.saved
                && same_shape(table, left.item, right.item)?
        }
        _ => false,
    })
}

fn given<'v>(entries: &'v [Entry], name: &str) -> Option<&'v [u8]> {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .and_then(|entry| entry.bytes.as_deref())
}

fn assemble<E: de::Error>(
    table: &ShapeFile,
    fields: &[Field],
    entries: &[Entry],
    out: &mut Vec<u8>,
) -> Result<(), E> {
    if let Some(entry) = entries
        .iter()
        .find(|entry| fields.iter().all(|field| field.name != entry.name))
    {
        return Err(E::custom(format!("{}: no such field", entry.name)));
    }
    for field in fields {
        let given = match field.held {
            Held::Yes => given(entries, &field.name),
            Held::No => None,
        };
        let optional = matches!(
            table.resolve(field.shape).map_err(E::custom)?,
            Node::Optional(_)
        );
        match (given, &field.default) {
            (Some(bytes), None) => {
                if optional {
                    out.push(1);
                }
                out.extend(bytes);
            }
            (Some(bytes), Some(_)) => out.extend(bytes),
            (None, Some(FieldDefault::Constant(bytes))) => out.extend(bytes),
            (None, Some(FieldDefault::Field(name))) => {
                let bytes = referred(table, fields, entries, field, name).map_err(E::custom)?;
                out.extend(bytes);
            }
            (None, Some(FieldDefault::Unread)) => {
                return Err(E::custom(format!(
                    "{}: a default leaves out a field whose default is not read yet",
                    field.name
                )));
            }
            (None, None) if optional => out.push(0),
            (None, None) => {
                return Err(E::custom(format!(
                    "{}: a necessary field is absent",
                    field.name
                )));
            }
        }
    }
    Ok(())
}

fn referred<'v>(
    table: &ShapeFile,
    fields: &'v [Field],
    entries: &'v [Entry],
    field: &Field,
    name: &str,
) -> Result<&'v [u8], KeysError> {
    let other = fields
        .iter()
        .find(|other| other.name == name)
        .ok_or_else(|| KeysError::NoSuchField {
            name: name.to_owned(),
        })?;
    let shapes = [field, other].map(|field| table.field_value(field.shape));
    let [left, right] = shapes;
    if !same_shape(table, left?, right?)? {
        return Err(KeysError::DefaultOtherShape {
            name: name.to_owned(),
        });
    }
    if let Some(bytes) = given(entries, name) {
        return Ok(bytes);
    }
    match &other.default {
        Some(FieldDefault::Constant(bytes)) => Ok(bytes),
        _ => Err(KeysError::DefaultNoValue {
            name: name.to_owned(),
        }),
    }
}

fn var_int<E: de::Error>(value: i32, out: &mut Vec<u8>) -> Result<(), E> {
    VarInt(value).encode(out).map_err(E::custom)
}

fn string_bytes<E: de::Error>(text: &str, out: &mut Vec<u8>) -> Result<(), E> {
    var_int(i32::try_from(text.len()).map_err(E::custom)?, out)?;
    out.extend(text.as_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde::Deserialize;

    use super::*;
    use crate::shape_file::SHAPES;

    #[derive(Deserialize)]
    struct SampleFile {
        samples: BTreeMap<String, Vec<Sample>>,
    }

    #[derive(Deserialize)]
    struct Sample {
        json: Option<String>,
        wire: String,
        wire_source: Option<String>,
    }

    const AT_DEFAULT: &[&str] = &[
        "attack_animation",
        "attack_range",
        "blocks_attacks",
        "consumable",
        "custom_model_data",
        "death_protection",
        "equippable",
        "fireworks",
        "food",
        "interact_animation",
        "kinetic_weapon",
        "lodestone_tracker",
        "piercing_weapon",
        "profile",
        "tool",
        "tooltip_display",
        "use_effects",
        "weapon",
        "writable_book_content",
        "written_book_content",
    ];

    fn read(path: &str) -> String {
        fs::read_to_string(std::fs::canonicalize("../..").unwrap().join(path)).unwrap()
    }

    #[test]
    fn a_choice_whose_cases_give_one_key_two_shapes_stops_generation() {
        let text = r#"{"types": {}, "predicates": {}, "nodes": {"a": {"choice": {"tag": "bool",
            "cases": [{"record": [{"name": "x", "shape": "bool"}]},
                      {"record": [{"name": "x", "shape": {"int": {}}}]}]}}}}"#;
        let registries: Report = serde_json::from_str(
            r#"{"minecraft:data_component_type": {"protocol_id": 0, "entries": {}},
                "minecraft:data_component_predicate_type": {"protocol_id": 1, "entries": {}}}"#,
        )
        .unwrap();
        let error = shapes_file(&parse(text).unwrap(), &registries, Table::Native).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("{SHAPES}: nodes: a: x: two cases of a choice give the key two shapes")
        );
    }

    #[test]
    fn the_value_writer_gives_the_wire_form_of_each_sample_that_it_accepts() {
        let file = parse(&read(SHAPES)).unwrap();
        let samples: SampleFile =
            serde_json::from_str(&read("docs/spec/fixtures/item-component-samples.json")).unwrap();
        let mut written = Vec::new();
        for (kind, samples) in &samples.samples {
            let node = file.component(kind).unwrap().node;
            if matches!(file.resolve(node).unwrap(), Node::SavedNbt(_)) {
                continue;
            }
            for sample in samples {
                let (Some(json), None) = (&sample.json, &sample.wire_source) else {
                    continue;
                };
                let mut bytes = Vec::new();
                let seed = ValueSeed {
                    table: &file,
                    node,
                    out: &mut bytes,
                };
                if seed
                    .deserialize(&mut serde_json::Deserializer::from_str(json))
                    .is_err()
                {
                    continue;
                }
                let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                assert_eq!(hex, sample.wire, "{kind} {json}");
                written.push(kind.trim_start_matches("minecraft:"));
            }
        }
        let missing: Vec<&&str> = AT_DEFAULT
            .iter()
            .filter(|kind| !written.contains(kind))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
