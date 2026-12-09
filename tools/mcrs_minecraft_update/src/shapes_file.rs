use std::collections::BTreeMap;
use std::fmt::Write as _;

use mcrs_minecraft_reports::registries::{Report, ordered};

use crate::shape_file::{
    ArrayForm, COMPONENT_TYPE, ChoiceShape, Field, FieldDefault, FloatRange, Held, InlineForm,
    IntForm, KeyedMapShape, KeyedValue, NbtForm, Node, NodeId, Number, OutOfRange, PREDICATE_TYPE,
    SHAPES, ShapeFile, Single, Tag, Write,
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
         use crate::shape::{ArrayForm, CharRange, Field, FieldDefault, FloatRange, InlineForm, IntForm, \
         NbtForm, NodeId, Number, OutOfRange, Roots, Shape, Single, Tag};\n\
         use crate::shape_table::ShapeTable;\n\n",
    );
    let _ = writeln!(out, "static NODES: [Shape; {}] = [", nodes.len());
    for node in nodes {
        let _ = writeln!(out, "    {node},");
    }
    out.push_str("];\n\n");
    let roots = |out: &mut String, name: &str, kind: &str, ids: &[usize]| {
        let _ = writeln!(out, "static {name}: [NodeId; {kind}::ALL.len()] = [");
        for id in ids {
            let _ = writeln!(out, "    NodeId({id}),");
        }
        out.push_str("];\n\n");
    };
    roots(&mut out, "COMPONENTS", "DataComponentType", components);
    roots(
        &mut out,
        "PREDICATES",
        "DataComponentPredicateType",
        predicates,
    );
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
            Node::Entry(registry) => format!("Shape::Entry({registry:?})"),
            Node::Word(ids) => format!("Shape::Word(&{ids:?})"),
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
                "Shape::EntryOrInline {{ registry: {:?}, inline: {}, saved: InlineForm::{} }}",
                entry.registry,
                match &entry.inline {
                    Some(inline) => format!("Some({})", self.id(*inline)?),
                    None => "None".to_owned(),
                },
                match entry.saved {
                    InlineForm::Both => "Both",
                    InlineForm::WireOnly => "WireOnly",
                }
            ),
            Node::EntrySet(registry) => format!("Shape::EntrySet({registry:?})"),
            Node::Choice(choice) => self.choice(choice)?,
            Node::Stack => "Shape::Stack".to_owned(),
            Node::Slots(slots) => format!("Shape::Slots {{ max: {} }}", slots.max),
            Node::TypedNbt(registry) => format!("Shape::TypedNbt({registry:?})"),
            Node::SavedNbt(item) => format!("Shape::SavedNbt({})", self.id(*item)?),
            Node::Use(name) => return Err(format!("a named node is a use of {name}")),
        })
    }

    fn record(&mut self, record: &'f [Field], bare: Option<&str>) -> Result<String, String> {
        let mut fields = String::new();
        for field in record {
            let default = match &field.default {
                None => "FieldDefault::Absent".to_owned(),
                Some(FieldDefault::Constant) => "FieldDefault::Constant".to_owned(),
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
                    "Tag::Entry {{ key: {:?}, registry: {:?} }}",
                    entry.key, entry.entry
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
