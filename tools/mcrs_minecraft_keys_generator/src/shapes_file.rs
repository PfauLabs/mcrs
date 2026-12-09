use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use mcrs_minecraft_reports::registries::{Report, ordered};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::{Encode, VarInt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::constant_name;
use crate::shape_file::{
    ArrayForm, COMPONENT_TYPE, ChoiceShape, Field, FieldDefault, FloatRange, Held, InlineForm,
    IntForm, KeyedMapShape, KeyedValue, ListShape, MultimapShape, NbtForm, Node, NodeId, Number,
    OutOfRange, PREDICATE_TYPE, SHAPES, ShapeFile, Single, Tag, Write,
};

const COMPONENT_KEY: &str = "data_component_type";
const PREDICATE_KEY: &str = "data_component_predicate_type";
const NAME_MAX: u32 = 32767;

struct Lowering<'f> {
    file: &'f ShapeFile,
    nodes: Vec<String>,
    named: BTreeMap<&'f str, usize>,
    interned: BTreeMap<String, usize>,
}

pub fn shapes_file(file: &ShapeFile, registries: &Report) -> Result<String, String> {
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
            .map_err(|error| format!("{SHAPES}: nodes: {name}: {error}"))?;
        lowering.fill(lowering.named.get(name).copied(), text)?;
    }
    let mut components = Vec::new();
    for name in ordered(registries, COMPONENT_TYPE)? {
        let id = lowering
            .lower(file.component(name)?.node)
            .map_err(|error| format!("{SHAPES}: types: {name}: {error}"))?;
        components.push(id);
    }
    let mut predicates = Vec::new();
    for name in ordered(registries, PREDICATE_TYPE)? {
        let id = lowering
            .lower(file.predicate(name)?)
            .map_err(|error| format!("{SHAPES}: predicates: {name}: {error}"))?;
        predicates.push(id);
    }
    Ok(render(&lowering.nodes, &components, &predicates))
}

fn render(nodes: &[String], components: &[usize], predicates: &[usize]) -> String {
    let mut out = String::from(
        "use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;\n\
         use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;\n\n\
         use crate::name_table::NameTable;\n\
         use crate::shape::{ArrayForm, CharRange, Equality, Field, FieldDefault, FloatRange, InlineForm, \
         IntForm, NbtForm, NodeId, Number, OutOfRange, Root, Roots, Shape, Single, Tag, WireRead, Word};\n\
         use crate::shape_table::ShapeTable;\n\n",
    );
    let _ = writeln!(out, "static NODES: [Shape; {}] = [", nodes.len());
    for node in nodes {
        let _ = writeln!(out, "    {node},");
    }
    out.push_str("];\n\n");
    out.push_str(
        "const fn walk(node: u16) -> Root {\n    \
         Root { node: NodeId(node), wire: WireRead::Walk, equality: Equality::Walk }\n}\n\n",
    );
    out.push_str("static COMPONENTS: [Root; DataComponentType::ALL.len()] = [\n");
    for id in components {
        let _ = writeln!(out, "    walk({id}),");
    }
    out.push_str("];\n\n");
    out.push_str("static PREDICATES: [NodeId; DataComponentPredicateType::ALL.len()] = [\n");
    for id in predicates {
        let _ = writeln!(out, "    NodeId({id}),");
    }
    out.push_str("];\n\n");
    out.push_str(
        "pub static SHAPES: ShapeTable<'static> = ShapeTable::new(&NODES, &COMPONENTS, &PREDICATES);\n",
    );
    out
}

impl<'f> Lowering<'f> {
    fn reserve(&mut self) -> usize {
        self.nodes.push(String::new());
        self.nodes.len() - 1
    }

    fn fill(&mut self, slot: Option<usize>, text: String) -> Result<(), String> {
        let slot = slot
            .and_then(|slot| self.nodes.get_mut(slot))
            .ok_or("a node without a slot")?;
        *slot = text;
        Ok(())
    }

    fn lower(&mut self, node: NodeId) -> Result<usize, String> {
        if let Node::Use(name) = self.file.node(node)? {
            return self
                .named
                .get(name.as_str())
                .copied()
                .ok_or_else(|| format!("{name}: no such node"));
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

    fn id(&mut self, node: NodeId) -> Result<String, String> {
        Ok(format!("NodeId({})", self.lower(node)?))
    }

    fn resolve(&self, node: NodeId) -> Result<&'f Node, String> {
        match self.file.node(node)? {
            Node::Use(name) => self.resolve(self.file.named(name)?),
            other => Ok(other),
        }
    }

    fn shape(&mut self, node: NodeId) -> Result<String, String> {
        Ok(match self.file.node(node)? {
            Node::Unit => "Shape::Unit".to_owned(),
            Node::Bool => "Shape::Bool".to_owned(),
            Node::Byte(form) => format!("Shape::Byte(OutOfRange::{})", out_of_range(*form)),
            Node::Int(range) => format!(
                "Shape::Int {{ min: {}, max: {} }}",
                range.min.unwrap_or(i32::MIN),
                range.max.unwrap_or(i32::MAX)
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
            Node::Multimap(multimap) => {
                let Node::Record { fields, .. } = self.resolve(multimap.item)? else {
                    return Err("the item of a multimap is not a record".to_owned());
                };
                let key = field_index(fields, &multimap.key)?;
                format!(
                    "Shape::Multimap {{ item: {}, key: {key}, max: {} }}",
                    self.id(multimap.item)?,
                    multimap.max
                )
            }
            Node::KeyedMap(map) => keyed_map(map)?,
            Node::EntryOrInline(entry) => format!(
                "Shape::EntryOrInline {{ registry: {}, inline: {}, saved: InlineForm::{} }}",
                name_table(&entry.registry)?,
                match &entry.inline {
                    Some(inline) => format!("Some({})", self.id(*inline)?),
                    None => "None".to_owned(),
                },
                match entry.saved {
                    InlineForm::Both => "Both",
                    InlineForm::WireOnly => "WireOnly",
                }
            ),
            Node::EntrySet(registry) => format!("Shape::EntrySet({})", name_table(registry)?),
            Node::Choice(choice) => self.choice(choice)?,
            Node::Stack => "Shape::Stack".to_owned(),
            Node::Slots(slots) => format!("Shape::Slots {{ max: {} }}", slots.max),
            Node::TypedNbt(registry) => format!("Shape::TypedNbt({})", name_table(registry)?),
            Node::SavedNbt(item) => format!("Shape::SavedNbt({})", self.id(*item)?),
            Node::Use(name) => return Err(format!("a named node is a use of {name}")),
        })
    }

    fn record(&mut self, record: &'f [Field], bare: Option<&str>) -> Result<String, String> {
        let mut fields = String::new();
        for field in record {
            let default = match &field.default {
                None => "FieldDefault::Absent".to_owned(),
                Some(FieldDefault::Constant(value)) => {
                    let mut bytes = Vec::new();
                    ValueWriter::new(self.file)
                        .field(field, value, &mut bytes)
                        .map_err(|error| format!("{}: default: {error}", field.name))?;
                    format!("FieldDefault::Constant(&{bytes:?})")
                }
                Some(FieldDefault::Field(name)) => {
                    format!("FieldDefault::Field({})", field_index(record, name)?)
                }
            };
            let _ = write!(
                fields,
                "Field::new({:?}, {}, {default}){}{}, ",
                field.name,
                self.id(field.shape)?,
                match field.write {
                    Write::Default => "",
                    Write::Always => ".written_always()",
                },
                match field.held {
                    Held::Yes => "",
                    Held::No => ".not_held()",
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

    fn choice(&mut self, choice: &'f ChoiceShape) -> Result<String, String> {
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
            return Err(format!(
                "the tag selects {cases} cases and the choice has {}",
                choice.cases.len()
            ));
        }
        let order = match &choice.saved {
            Some(order) => {
                let mut sorted = order.order.clone();
                sorted.sort_unstable();
                if !sorted.iter().copied().map(usize::from).eq(0..cases) {
                    return Err("the saved order is not an order of the cases".to_owned());
                }
                format!("Some(&{:?})", order.order)
            }
            None => "None".to_owned(),
        };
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

pub fn table_key(registry: &str) -> Result<String, String> {
    ResourceLocation::read(registry)
        .map(|location| location.to_string())
        .map_err(|error| format!("the registry {registry}: {error}"))
}

pub fn name_table(registry: &str) -> Result<String, String> {
    let key = table_key(registry)?;
    let constant = constant_name::constant(&key, &key)?;
    Ok(format!("NameTable::{}", constant_name::variant(&constant)))
}

fn keyed_map(map: &KeyedMapShape) -> Result<String, String> {
    let keys: Vec<&str> = map.keys.iter().map(String::as_str).collect();
    let roots = match (map.value, keys.as_slice()) {
        (KeyedValue::Own, [COMPONENT_KEY]) => "Component",
        (KeyedValue::Predicate, [COMPONENT_KEY, PREDICATE_KEY]) => "Predicate",
        _ => return Err(format!("a keyed map with the keys {keys:?}: no roots")),
    };
    Ok(format!(
        "Shape::KeyedMap {{ roots: Roots::{roots}, max: {} }}",
        map.max.unwrap_or(u32::MAX)
    ))
}

fn field_index(fields: &[Field], name: &str) -> Result<usize, String> {
    fields
        .iter()
        .position(|field| field.name == name)
        .ok_or_else(|| format!("{name}: no such field"))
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

type Raw = Box<RawValue>;

struct ValueWriter<'f> {
    file: &'f ShapeFile,
}

impl<'f> ValueWriter<'f> {
    fn new(file: &'f ShapeFile) -> Self {
        Self { file }
    }

    fn resolve(&self, node: NodeId) -> Result<&'f Node, String> {
        match self.file.node(node)? {
            Node::Use(name) => self.resolve(self.file.named(name)?),
            other => Ok(other),
        }
    }

    fn field(&self, field: &Field, value: &RawValue, out: &mut Vec<u8>) -> Result<(), String> {
        let node = match (&field.default, self.resolve(field.shape)?) {
            (Some(_), Node::Optional(item)) => *item,
            _ => field.shape,
        };
        self.value(node, value, out)
    }

    fn value(&self, node: NodeId, value: &RawValue, out: &mut Vec<u8>) -> Result<(), String> {
        match self.resolve(node)? {
            Node::Optional(item) => {
                out.push(1);
                self.value(*item, value, out)
            }
            Node::List(list) => self.list(list, value, out),
            Node::Repeat(repeat) => {
                let items: Vec<Raw> = parse(value)?;
                if u32::try_from(items.len()) != Ok(repeat.count) {
                    return Err(format!("not {} items", repeat.count));
                }
                items
                    .iter()
                    .try_for_each(|item| self.value(repeat.item, item, out))
            }
            Node::Record { fields, bare } => self.record(fields, bare.as_deref(), value, out),
            Node::Set(item) => {
                let items: Vec<Raw> = parse(value)?;
                let mut seen = BTreeSet::new();
                if !items.iter().all(|item| seen.insert(item.get())) {
                    return Err("a set holds an element two times".to_owned());
                }
                self.items(*item, &items, out)
            }
            Node::Multimap(multimap) => self.multimap(multimap, value, out),
            Node::KeyedMap(_) => {
                let entries: BTreeMap<String, Raw> = parse(value)?;
                if !entries.is_empty() {
                    return Err("a keyed map that is not empty needs registry ids".to_owned());
                }
                var_int(0, out)
            }
            Node::SavedNbt(item) => self.value(*item, value, out),
            Node::Choice(choice) => self.choice(choice, value, out),
            leaf => self.leaf(leaf, value, out),
        }
    }

    fn leaf(&self, node: &Node, value: &RawValue, out: &mut Vec<u8>) -> Result<(), String> {
        match node {
            Node::Unit => {
                let entries: BTreeMap<String, Raw> = parse(value)?;
                if !entries.is_empty() {
                    return Err("a unit is the empty map".to_owned());
                }
            }
            Node::Bool => out.push(u8::from(parse::<bool>(value)?)),
            Node::Byte(_) => {
                let byte: u8 = parse(value)?;
                var_int(i32::from(byte), out)?;
            }
            Node::Int(range) => {
                let int: i32 = parse(value)?;
                if range.min.is_some_and(|min| int < min) || range.max.is_some_and(|max| int > max)
                {
                    return Err(format!("{int}: out of the range"));
                }
                var_int(int, out)?;
            }
            Node::FixedInt(_) => out.extend(parse::<i32>(value)?.to_be_bytes()),
            Node::Long => out.extend(parse::<i64>(value)?.to_be_bytes()),
            Node::Float(_) => out.extend(parse::<f32>(value)?.to_be_bytes()),
            Node::Double => out.extend(parse::<f64>(value)?.to_be_bytes()),
            Node::String(string) => {
                let text: String = parse(value)?;
                let max = string.max.unwrap_or(NAME_MAX);
                if text.encode_utf16().count() > usize::try_from(max).unwrap_or(usize::MAX) {
                    return Err(format!("{text}: longer than {max}"));
                }
                if let Some([first, last]) = string.chars
                    && text
                        .encode_utf16()
                        .any(|unit| !(first..=last).contains(&u32::from(unit)))
                {
                    return Err(format!("{text}: a code unit out of its range"));
                }
                string_bytes(&text, out)?;
            }
            Node::Name => {
                let text: String = parse(value)?;
                let name = ResourceLocation::read(&text).map_err(|error| error.to_string())?;
                string_bytes(&name.to_string(), out)?;
            }
            Node::Word(words) => {
                let name: String = parse(value)?;
                let word = words
                    .iter()
                    .find(|word| word.name == name)
                    .ok_or_else(|| format!("{name}: not a word of the list"))?;
                var_int(word.id, out)?;
            }
            Node::Bounds(number) => bounds(*number, value, out)?,
            _ => {
                return Err(
                    "the value writer of the generator has no form for this kind".to_owned(),
                );
            }
        }
        Ok(())
    }

    fn items(&self, item: NodeId, items: &[Raw], out: &mut Vec<u8>) -> Result<(), String> {
        var_int(
            i32::try_from(items.len()).map_err(|error| error.to_string())?,
            out,
        )?;
        items
            .iter()
            .try_for_each(|value| self.value(item, value, out))
    }

    fn list(&self, list: &ListShape, value: &RawValue, out: &mut Vec<u8>) -> Result<(), String> {
        let items: Vec<Raw> = match (parse(value), list.single) {
            (Ok(items), _) => items,
            (Err(_), Single::Bare) => vec![parse(value)?],
            (Err(error), Single::List) => return Err(error),
        };
        let count = u32::try_from(items.len()).map_err(|error| error.to_string())?;
        if list.min.is_some_and(|min| count < min) || list.max.is_some_and(|max| count > max) {
            return Err(format!("a list of {count} is out of its limits"));
        }
        self.items(list.item, &items, out)
    }

    fn multimap(
        &self,
        multimap: &MultimapShape,
        value: &RawValue,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let records: Vec<BTreeMap<String, Raw>> = parse(value)?;
        if u32::try_from(records.len()).map_or(true, |count| count > multimap.max) {
            return Err(format!("more than {} records", multimap.max));
        }
        let key = |record: &BTreeMap<String, Raw>| {
            record.get(&multimap.key).map(|key| key.get().to_owned())
        };
        let mut keys = Vec::new();
        for record in &records {
            if !keys.contains(&key(record)) {
                keys.push(key(record));
            }
        }
        let mut grouped = Vec::new();
        for group in &keys {
            for record in records.iter().filter(|record| key(record) == *group) {
                grouped.push(to_raw(record)?);
            }
        }
        self.items(multimap.item, &grouped, out)
    }

    fn record(
        &self,
        fields: &[Field],
        bare: Option<&str>,
        value: &RawValue,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let map: BTreeMap<String, Raw> = match (parse(value), bare) {
            (Ok(map), _) => map,
            (Err(_), Some(name)) => BTreeMap::from([(name.to_owned(), to_raw(value)?)]),
            (Err(error), None) => return Err(error),
        };
        if let Some(key) = map
            .keys()
            .find(|key| fields.iter().all(|field| field.name != **key))
        {
            return Err(format!("{key}: no such field"));
        }
        for field in fields {
            let given = match field.held {
                Held::Yes => map.get(&field.name),
                Held::No => None,
            };
            let value: &RawValue = match (given, &field.default) {
                (Some(value), _) | (None, Some(FieldDefault::Constant(value))) => value,
                (None, Some(FieldDefault::Field(name))) => referred(fields, &map, name)?,
                (None, None) => {
                    if !matches!(self.resolve(field.shape)?, Node::Optional(_)) {
                        return Err(format!("{}: a necessary field is absent", field.name));
                    }
                    out.push(0);
                    continue;
                }
            };
            self.field(field, value, out)
                .map_err(|error| format!("{}: {error}", field.name))?;
        }
        Ok(())
    }

    fn choice(
        &self,
        choice: &ChoiceShape,
        value: &RawValue,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        match &choice.tag {
            Tag::Word(word) => {
                let mut map: BTreeMap<String, Raw> = parse(value)?;
                let tag: String = parse(&map.remove(&word.key).ok_or("no tag")?)?;
                let index = word
                    .word
                    .iter()
                    .position(|name| *name == tag)
                    .ok_or_else(|| format!("{tag}: not a case"))?;
                let case = choice.cases.get(index).ok_or("no case for the tag")?;
                var_int(
                    i32::try_from(index).map_err(|error| error.to_string())?,
                    out,
                )?;
                self.value(*case, &to_raw(&map)?, out)
            }
            Tag::Bool(_) => {
                let order: Vec<usize> = match &choice.saved {
                    Some(order) => order.order.iter().copied().map(usize::from).collect(),
                    None => (0..choice.cases.len()).collect(),
                };
                for index in order {
                    let case = choice.cases.get(index).ok_or("no case for the order")?;
                    let mut bytes = vec![u8::try_from(index).map_err(|error| error.to_string())?];
                    if self.value(*case, value, &mut bytes).is_ok() {
                        out.extend(bytes);
                        return Ok(());
                    }
                }
                Err("no case accepts the value".to_owned())
            }
            Tag::Entry(_) => Err("the tag of the choice is a registry entry".to_owned()),
        }
    }
}

fn referred<'v>(
    fields: &'v [Field],
    map: &'v BTreeMap<String, Raw>,
    name: &str,
) -> Result<&'v RawValue, String> {
    if let Some(value) = map.get(name) {
        return Ok(value);
    }
    match fields.iter().find(|field| field.name == name) {
        Some(Field {
            default: Some(FieldDefault::Constant(value)),
            ..
        }) => Ok(value),
        _ => Err(format!(
            "{name}: the default refers to a field with no value"
        )),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    min: Option<Raw>,
    max: Option<Raw>,
}

fn bounds(number: Number, value: &RawValue, out: &mut Vec<u8>) -> Result<(), String> {
    let limits = match parse(value) {
        Ok(limits) => limits,
        Err(_) => Limits {
            min: Some(to_raw(value)?),
            max: Some(to_raw(value)?),
        },
    };
    for bound in [limits.min, limits.max] {
        let Some(bound) = bound else {
            out.push(0);
            continue;
        };
        out.push(1);
        match number {
            Number::Int => var_int(parse(&bound)?, out)?,
            Number::Double => out.extend(parse::<f64>(&bound)?.to_be_bytes()),
        }
    }
    Ok(())
}

fn parse<T: DeserializeOwned>(value: &RawValue) -> Result<T, String> {
    serde_json::from_str(value.get()).map_err(|error| format!("{}: {error}", value.get()))
}

fn to_raw<T: Serialize + ?Sized>(value: &T) -> Result<Raw, String> {
    serde_json::value::to_raw_value(value).map_err(|error| error.to_string())
}

fn var_int(value: i32, out: &mut Vec<u8>) -> Result<(), String> {
    VarInt(value).encode(out).map_err(|error| error.to_string())
}

fn string_bytes(text: &str, out: &mut Vec<u8>) -> Result<(), String> {
    var_int(
        i32::try_from(text.len()).map_err(|error| error.to_string())?,
        out,
    )?;
    out.extend(text.as_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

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
        fs::read_to_string(Path::new(env!("MCRS_WORKSPACE_ROOT")).join(path)).unwrap()
    }

    #[test]
    fn the_value_writer_gives_the_wire_form_of_each_sample_that_it_accepts() {
        let file = crate::shape_file::parse(&read(SHAPES)).unwrap();
        let samples: SampleFile =
            serde_json::from_str(&read("docs/spec/fixtures/item-component-samples.json")).unwrap();
        let writer = ValueWriter::new(&file);
        let mut written = Vec::new();
        for (kind, samples) in &samples.samples {
            let node = file.component(kind).unwrap().node;
            if matches!(writer.resolve(node).unwrap(), Node::SavedNbt(_)) {
                continue;
            }
            for sample in samples {
                let (Some(json), None) = (&sample.json, &sample.wire_source) else {
                    continue;
                };
                let mut bytes = Vec::new();
                let value: Raw = serde_json::from_str(json).unwrap();
                if writer.value(node, &value, &mut bytes).is_err() {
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
