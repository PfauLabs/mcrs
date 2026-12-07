use std::collections::BTreeMap;

use serde_json::Value as Json;

pub type NodeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Int,
    Double,
}

#[derive(Clone, Debug)]
pub enum Tag {
    Bool,
    Entry {
        key: String,
        registry: String,
    },
    Word {
        key: String,
        words: Vec<(String, i32)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfRange {
    Error,
    Clamp,
}

#[derive(Clone, Debug)]
pub enum FieldDefault {
    None,
    Value(Json),
    Field(usize),
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub shape: NodeId,
    pub default: FieldDefault,
    pub always: bool,
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roots {
    Component,
    Predicate,
}

#[derive(Clone, Debug)]
pub enum Node {
    Unit,
    Bool,
    Byte(OutOfRange),
    Int {
        min: i64,
        max: i64,
    },
    FixedInt {
        colour: bool,
    },
    Long,
    Float {
        min: Option<f32>,
        min_exclusive: bool,
        max: Option<f32>,
    },
    Double,
    Str {
        max: Option<usize>,
        chars: Option<(u32, u32)>,
    },
    Name,
    Entry(String),
    Word(Vec<(String, i32)>),
    Text,
    Nbt {
        snbt: bool,
    },
    Position,
    Bounds(Number),
    Optional(NodeId),
    List {
        item: NodeId,
        min: usize,
        max: Option<usize>,
        bare: bool,
    },
    Repeat {
        item: NodeId,
        count: usize,
        int_array: bool,
    },
    Record {
        fields: Vec<Field>,
        bare: Option<usize>,
    },
    Set(NodeId),
    Map {
        key: NodeId,
        value: NodeId,
    },
    Multimap {
        item: NodeId,
        key: usize,
        max: Option<usize>,
    },
    KeyedMap {
        roots: Roots,
        max: Option<usize>,
    },
    EntryOrInline {
        registry: String,
        inline: Option<NodeId>,
        wire_only: bool,
    },
    EntrySet(String),
    Choice {
        tag: Tag,
        order: Vec<usize>,
        cases: Vec<NodeId>,
    },
    Stack,
    Slots {
        max: Option<usize>,
    },
    TypedNbt(String),
    SavedNbt(NodeId),
    Unsaved(NodeId),
    Use(NodeId),
}

#[derive(Debug, Default)]
pub struct Shapes {
    pub nodes: Vec<Node>,
    pub types: Vec<(String, NodeId)>,
    pub predicates: Vec<(String, NodeId)>,
    pub kinds: BTreeMap<String, usize>,
    pending: Vec<(NodeId, String)>,
}

impl Shapes {
    pub fn node(&self, id: NodeId) -> Result<&Node, String> {
        match self.nodes.get(id) {
            Some(Node::Use(next)) => self.node(*next),
            Some(node) => Ok(node),
            None => Err(format!("no node {id}")),
        }
    }

    pub fn type_root(&self, id: i32) -> Result<(&str, NodeId), String> {
        root(&self.types, id)
    }

    pub fn predicate_root(&self, id: i32) -> Result<(&str, NodeId), String> {
        root(&self.predicates, id)
    }

    pub fn type_id(&self, name: &str) -> Option<i32> {
        index_of(&self.types, name)
    }

    pub fn predicate_id(&self, name: &str) -> Option<i32> {
        index_of(&self.predicates, name)
    }

    pub fn parse(file: &Json, types: &[String], predicates: &[String]) -> Result<Self, String> {
        let mut shapes = Shapes::default();
        let named = file.get("nodes").and_then(Json::as_object);
        let mut ids = BTreeMap::new();
        for (name, _) in named.into_iter().flatten() {
            ids.insert(name.clone(), shapes.nodes.len());
            shapes.nodes.push(Node::Unit);
        }
        for (name, shape) in named.into_iter().flatten() {
            let node = shapes.parse_node(shape, &ids)?;
            shapes.nodes[ids[name]] = Node::Use(node);
        }
        for (section, names, target) in [("types", types, 0), ("predicates", predicates, 1)] {
            let map = file.get(section).and_then(Json::as_object).ok_or(section)?;
            let mut roots = Vec::new();
            for name in names {
                let shape = map
                    .get(name)
                    .ok_or_else(|| format!("{section}: no shape for {name}"))?;
                roots.push((name.clone(), shapes.parse_node(shape, &ids)?));
            }
            if let Some(extra) = map.keys().find(|key| !names.contains(key)) {
                return Err(format!("{section}: {extra} names no registry entry"));
            }
            if target == 0 {
                shapes.types = roots;
            } else {
                shapes.predicates = roots;
            }
        }
        for (id, key_name) in core::mem::take(&mut shapes.pending) {
            let Some(Node::Multimap { item, .. }) = shapes.nodes.get(id) else {
                return Err("multimap node moved".into());
            };
            let position = match shapes.node(*item)? {
                Node::Record { fields, .. } => {
                    fields.iter().position(|field| field.name == key_name)
                }
                _ => None,
            };
            if let (Some(position), Some(Node::Multimap { key, .. })) =
                (position, shapes.nodes.get_mut(id))
            {
                *key = position;
            } else {
                return Err("multimap key names no field".into());
            }
        }
        Ok(shapes)
    }

    fn count(&mut self, kind: &str) {
        *self.kinds.entry(kind.to_owned()).or_default() += 1;
    }

    fn counted(&mut self, kind: &str) -> bool {
        self.count(kind);
        true
    }

    fn push(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn parse_node(
        &mut self,
        shape: &Json,
        ids: &BTreeMap<String, NodeId>,
    ) -> Result<NodeId, String> {
        if let Some(word) = shape.as_str() {
            self.count(word);
            let node = match word {
                "unit" => Node::Unit,
                "bool" => Node::Bool,
                "byte" => Node::Byte(OutOfRange::Error),
                "long" => Node::Long,
                "double" => Node::Double,
                "name" => Node::Name,
                "text" => Node::Text,
                "nbt" => Node::Nbt { snbt: false },
                "position" => Node::Position,
                "stack" => Node::Stack,
                "fixed_int" => Node::FixedInt { colour: false },
                other => return Err(format!("unknown shape word {other}")),
            };
            return Ok(self.push(node));
        }
        let object = shape
            .as_object()
            .ok_or_else(|| format!("bad shape {shape}"))?;
        let bare = object.get("bare").and_then(Json::as_str);
        if bare.is_some() {
            self.count("bare");
        }
        let unsaved = match object.get("saved") {
            None => false,
            Some(Json::String(word)) if word == "none" => self.counted("saved:none"),
            Some(other) => return Err(format!("bad saved attribute {other}")),
        };
        let (kind, body) = object
            .iter()
            .find(|(key, _)| !matches!(key.as_str(), "bare" | "saved"))
            .ok_or_else(|| format!("empty shape {shape}"))?;
        self.count(kind);
        let node = match kind.as_str() {
            "unit" => Node::Unit,
            "byte" => Node::Byte(match body.get("wire").and_then(Json::as_str) {
                Some("clamp") => OutOfRange::Clamp,
                None => OutOfRange::Error,
                Some(other) => return Err(format!("bad byte wire attribute {other}")),
            }),
            "use" => {
                let name = body.as_str().ok_or("use")?;
                Node::Use(*ids.get(name).ok_or_else(|| format!("no node {name}"))?)
            }
            "int" => Node::Int {
                min: body
                    .get("min")
                    .and_then(Json::as_i64)
                    .unwrap_or(i64::from(i32::MIN)),
                max: body
                    .get("max")
                    .and_then(Json::as_i64)
                    .unwrap_or(i64::from(i32::MAX)),
            },
            "fixed_int" => Node::FixedInt {
                colour: body.as_str() == Some("colour"),
            },
            "float" => Node::Float {
                min: body
                    .get("min")
                    .and_then(Json::as_f64)
                    .map(|value| value as f32),
                min_exclusive: body
                    .get("min_exclusive")
                    .and_then(Json::as_bool)
                    .unwrap_or(false),
                max: body
                    .get("max")
                    .and_then(Json::as_f64)
                    .map(|value| value as f32),
            },
            "string" => Node::Str {
                max: body
                    .get("max")
                    .and_then(Json::as_u64)
                    .map(|value| value as usize),
                chars: body
                    .get("chars")
                    .and_then(Json::as_array)
                    .and_then(|range| {
                        Some((
                            range.first()?.as_u64()? as u32,
                            range.get(1)?.as_u64()? as u32,
                        ))
                    }),
            },
            "entry" => Node::Entry(registry(body)?),
            "entry_set" => Node::EntrySet(registry(body)?),
            "typed_nbt" => Node::TypedNbt(registry(body)?),
            "word" => Node::Word(words(body)?),
            "nbt" => Node::Nbt {
                snbt: body.get("saved").and_then(Json::as_str) == Some("snbt"),
            },
            "bounds" => Node::Bounds(if body.as_str() == Some("double") {
                Number::Double
            } else {
                Number::Int
            }),
            "optional" => Node::Optional(self.parse_node(body, ids)?),
            "saved_nbt" => Node::SavedNbt(self.parse_node(body, ids)?),
            "set" => Node::Set(self.parse_node(body.get("item").ok_or("set item")?, ids)?),
            "list" => Node::List {
                item: self.parse_node(body.get("item").ok_or("list item")?, ids)?,
                min: body.get("min").and_then(Json::as_u64).unwrap_or(0) as usize,
                max: limit(body),
                bare: body.get("single").and_then(Json::as_str) == Some("bare")
                    && self.counted("single:bare"),
            },
            "repeat" => Node::Repeat {
                item: self.parse_node(body.get("item").ok_or("repeat item")?, ids)?,
                count: body
                    .get("count")
                    .and_then(Json::as_u64)
                    .ok_or("repeat count")? as usize,
                int_array: body.get("saved").and_then(Json::as_str) == Some("int_array"),
            },
            "map" => Node::Map {
                key: self.parse_node(body.get("key").ok_or("map key")?, ids)?,
                value: self.parse_node(body.get("value").ok_or("map value")?, ids)?,
            },
            "multimap" => {
                let item = self.parse_node(body.get("item").ok_or("multimap item")?, ids)?;
                let key_name = body
                    .get("key")
                    .and_then(Json::as_str)
                    .ok_or("multimap key")?;
                self.pending.push((self.nodes.len(), key_name.to_owned()));
                Node::Multimap {
                    item,
                    key: 0,
                    max: limit(body),
                }
            }
            "keyed_map" => Node::KeyedMap {
                roots: if body.get("value").and_then(Json::as_str) == Some("predicate") {
                    Roots::Predicate
                } else {
                    Roots::Component
                },
                max: limit(body),
            },
            "entry_or_inline" => Node::EntryOrInline {
                registry: registry(body.get("registry").ok_or("registry")?)?,
                inline: match body.get("inline") {
                    None | Some(Json::Null) => None,
                    Some(inline) => Some(self.parse_node(inline, ids)?),
                },
                wire_only: body.get("saved").and_then(Json::as_str) == Some("wire_only"),
            },
            "choice" => {
                let tag = match body.get("tag") {
                    Some(Json::String(word)) if word == "bool" => Tag::Bool,
                    Some(tag) => {
                        let key = tag
                            .get("key")
                            .and_then(Json::as_str)
                            .ok_or("tag key")?
                            .to_owned();
                        match (tag.get("entry"), tag.get("word")) {
                            (Some(entry), _) => Tag::Entry {
                                key,
                                registry: registry(entry)?,
                            },
                            (_, Some(list)) => Tag::Word {
                                key,
                                words: words(list)?,
                            },
                            _ => return Err(format!("bad tag {tag}")),
                        }
                    }
                    None => return Err("choice tag".into()),
                };
                let mut cases = Vec::new();
                for case in body.get("cases").and_then(Json::as_array).ok_or("cases")? {
                    cases.push(self.parse_node(case, ids)?);
                }
                let order = match body.pointer("/saved/order").and_then(Json::as_array) {
                    Some(order) => order
                        .iter()
                        .filter_map(Json::as_u64)
                        .map(|index| index as usize)
                        .collect(),
                    None => (0..cases.len()).collect(),
                };
                Node::Choice { tag, order, cases }
            }
            "slots" => Node::Slots { max: limit(body) },
            "record" => {
                let mut fields: Vec<Field> = Vec::new();
                for field in body.as_array().ok_or("record fields")? {
                    let name = field
                        .get("name")
                        .and_then(Json::as_str)
                        .ok_or("field name")?
                        .to_owned();
                    let shape = self.parse_node(field.get("shape").ok_or("field shape")?, ids)?;
                    let default = match field.get("default") {
                        None => FieldDefault::None,
                        Some(Json::Object(map)) if map.len() == 1 && map.contains_key("field") => {
                            let other = map["field"].as_str().ok_or("default field")?;
                            FieldDefault::Field(
                                fields
                                    .iter()
                                    .position(|field| field.name == other)
                                    .ok_or("default field")?,
                            )
                        }
                        Some(value) => FieldDefault::Value(value.clone()),
                    };
                    if field.get("default").is_some() {
                        self.count("default");
                    }
                    let always = field.get("write").and_then(Json::as_str) == Some("always");
                    let held = field.get("held").and_then(Json::as_str) != Some("no");
                    if always {
                        self.count("write:always");
                    }
                    if !held {
                        self.count("held:no");
                    }
                    fields.push(Field {
                        name,
                        shape,
                        default,
                        always,
                        held,
                    });
                }
                let bare = match bare {
                    Some(name) => Some(
                        fields
                            .iter()
                            .position(|field| field.name == name)
                            .ok_or("bare field")?,
                    ),
                    None => None,
                };
                Node::Record { fields, bare }
            }
            other => return Err(format!("unknown kind {other}")),
        };
        let node = self.push(node);
        Ok(if unsaved {
            self.push(Node::Unsaved(node))
        } else {
            node
        })
    }
}

fn root(roots: &[(String, NodeId)], id: i32) -> Result<(&str, NodeId), String> {
    usize::try_from(id)
        .ok()
        .and_then(|index| roots.get(index))
        .map(|(name, node)| (name.as_str(), *node))
        .ok_or_else(|| format!("no root {id}"))
}

fn index_of(roots: &[(String, NodeId)], name: &str) -> Option<i32> {
    roots
        .iter()
        .position(|(root, _)| root == name)
        .and_then(|index| i32::try_from(index).ok())
}

fn limit(body: &Json) -> Option<usize> {
    body.get("max")
        .and_then(Json::as_u64)
        .map(|value| value as usize)
}

fn registry(body: &Json) -> Result<String, String> {
    let name = body
        .as_str()
        .ok_or_else(|| format!("bad registry {body}"))?;
    Ok(if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    })
}

fn words(body: &Json) -> Result<Vec<(String, i32)>, String> {
    match body {
        Json::Array(list) => Ok(list
            .iter()
            .enumerate()
            .filter_map(|(index, word)| {
                Some((word.as_str()?.to_owned(), i32::try_from(index).ok()?))
            })
            .collect()),
        Json::Object(map) => Ok(map
            .iter()
            .filter_map(|(word, id)| Some((word.clone(), i32::try_from(id.as_i64()?).ok()?)))
            .collect()),
        other => Err(format!("bad word list {other}")),
    }
}
