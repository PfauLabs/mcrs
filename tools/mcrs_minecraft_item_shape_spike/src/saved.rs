use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_text::Text;

use crate::names::namespaced;
use crate::shape::{Field, FieldDefault, Node, NodeId, Number, Roots, Shapes, Tag};
use crate::tree::{self, Format, Tree};
use crate::value::{Bound, V, same};
use crate::wire::Walk;

type Res<T> = Result<T, String>;

pub fn absent(shapes: &Shapes, node: NodeId) -> Res<V> {
    match shapes.node(node)? {
        Node::Optional(_) => Ok(V::Opt(None)),
        other => Err(format!("{other:?} has no absent form")),
    }
}

pub fn group(items: Vec<V>, key: usize) -> Vec<V> {
    let mut groups: Vec<(V, Vec<V>)> = Vec::new();
    for item in items {
        let key_value = match &item {
            V::Record(fields) => fields.get(key).cloned().unwrap_or(V::Unit),
            other => other.clone(),
        };
        match groups.iter_mut().find(|(other, _)| same(other, &key_value)) {
            Some((_, members)) => members.push(item),
            None => groups.push((key_value, vec![item])),
        }
    }
    groups
        .into_iter()
        .flat_map(|(_, members)| members)
        .collect()
}

fn text(tag: &NbtTag) -> Res<Text> {
    mcrs_minecraft_nbt::from_tag::<Text>(tag.clone()).map_err(|error| format!("text: {error}"))
}

fn int_tree(tree: Tree) -> Tree {
    match tree {
        Tree::Long(value) => i32::try_from(value).map_or(Tree::Long(value), Tree::Int),
        Tree::List(items) => Tree::List(items.into_iter().map(int_tree).collect()),
        Tree::Map(entries) => Tree::Map(
            entries
                .into_iter()
                .map(|(key, value)| (key, int_tree(value)))
                .collect(),
        ),
        other => other,
    }
}

fn number(tree: &Tree) -> Res<f64> {
    tree.as_f64()
        .ok_or_else(|| format!("not a number: {tree:?}"))
}

fn to_int(tree: &Tree) -> Res<i32> {
    match tree.as_i64() {
        Some(value) => Ok(value as i32),
        None => Ok(number(tree)? as i32),
    }
}

fn string(tree: &Tree) -> Res<&str> {
    match tree {
        Tree::Str(value) => Ok(value),
        other => Err(format!("not a string: {other:?}")),
    }
}

impl Walk<'_> {
    pub(crate) fn field_default(
        &self,
        fields: &[Field],
        index: usize,
        values: &[V],
    ) -> Res<Option<V>> {
        let field = &fields[index];
        let value = match &field.default {
            FieldDefault::None => return Ok(None),
            FieldDefault::Value(json) => {
                self.read_saved(field.shape, &tree::from_json(json)?, Format::Json)?
            }
            FieldDefault::Field(other) => values
                .get(*other)
                .cloned()
                .ok_or("default field not read")?,
        };
        Ok(Some(match (self.shapes.node(field.shape)?, value) {
            (Node::Optional(_), value @ V::Opt(_)) => value,
            (Node::Optional(_), value) => V::Opt(Some(Box::new(value))),
            (_, value) => value,
        }))
    }

    fn read_record(&self, fields: &[Field], entries: &[(String, Tree)], format: Format) -> Res<V> {
        let mut values: Vec<V> = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            let found = entries
                .iter()
                .find(|(key, _)| *key == field.name)
                .map(|(_, value)| value);
            let value = match found {
                Some(tree) => self.read_saved(field.shape, tree, format)?,
                None => match self.field_default(fields, index, &values)? {
                    Some(value) => value,
                    None => absent(self.shapes, field.shape)
                        .map_err(|_| format!("missing field {}", field.name))?,
                },
            };
            values.push(if field.held {
                value
            } else {
                absent(self.shapes, field.shape)?
            });
        }
        Ok(V::Record(values))
    }

    pub fn read_saved(&self, node: NodeId, tree: &Tree, format: Format) -> Res<V> {
        Ok(match self.shapes.node(node)? {
            Node::Unit => match tree {
                Tree::Map(_) => V::Unit,
                other => return Err(format!("unit needs a map, got {other:?}")),
            },
            Node::Bool => match (tree, format) {
                (Tree::Bool(value), _) => V::Bool(*value),
                (other, Format::Nbt) => V::Bool(number(other)? != 0.0),
                (other, Format::Json) => return Err(format!("not a boolean: {other:?}")),
            },
            Node::Byte(_) => V::Byte(to_int(tree)? as i8),
            Node::Int { min, max } => {
                let value = to_int(tree)?;
                if !(*min..=*max).contains(&i64::from(value)) {
                    return Err(format!("int {value} out of range"));
                }
                V::Int(value)
            }
            Node::FixedInt { colour } => match tree.items() {
                Some(channels) if *colour && !matches!(tree, Tree::IntArray(_)) => {
                    if channels.len() != 3 {
                        return Err("a colour list has 3 numbers".into());
                    }
                    let mut colour = 0xFFu32;
                    for channel in &channels {
                        colour = (colour << 8)
                            | (((number(channel)? as f32 * 255.0) as i32) as u32 & 0xFF);
                    }
                    V::Int(colour as i32)
                }
                _ => V::Int(to_int(tree)?),
            },
            Node::Long => V::Long(match tree.as_i64() {
                Some(value) => value,
                None => number(tree)? as i64,
            }),
            Node::Float {
                min,
                min_exclusive,
                max,
            } => {
                let value = number(tree)? as f32;
                let low = min.is_none_or(|min| {
                    if *min_exclusive {
                        value > min
                    } else {
                        value >= min
                    }
                });
                if !low || max.is_some_and(|max| !(value <= max)) {
                    return Err(format!("float {value} out of range"));
                }
                V::Float(value)
            }
            Node::Double => V::Double(number(tree)?),
            Node::Str { max, chars } => {
                let value = string(tree)?;
                let units: Vec<u16> = value.encode_utf16().collect();
                if max.is_some_and(|max| units.len() > max) {
                    return Err("string too long".into());
                }
                if let Some((low, high)) = chars
                    && units
                        .iter()
                        .any(|unit| !(*low..=*high).contains(&u32::from(*unit)))
                {
                    return Err("code unit out of range".into());
                }
                V::Str(value.to_owned())
            }
            Node::Name => V::Str(namespaced(string(tree)?)),
            Node::Entry(registry) => V::Id(self.names.id(registry, string(tree)?)?),
            Node::Word(words) => {
                let name = string(tree)?;
                V::Id(
                    words
                        .iter()
                        .find(|(word, _)| word == name)
                        .ok_or_else(|| format!("unknown word {name}"))?
                        .1,
                )
            }
            Node::Text => {
                let text: Text = match format {
                    Format::Json => serde_json::from_value(tree::to_json(tree))
                        .map_err(|error| format!("text: {error}"))?,
                    Format::Nbt => self::text(&tree::to_nbt(tree))?,
                };
                V::Text(
                    mcrs_minecraft_nbt::to_nbt_tag(&text)
                        .map_err(|error| format!("text: {error}"))?,
                )
            }
            Node::Nbt { .. } => V::Nbt(self.free_nbt(tree, format)?),
            Node::Position => {
                let items = tree
                    .items()
                    .filter(|items| items.len() == 3)
                    .ok_or("a position has 3 ints")?;
                V::Pos([to_int(&items[0])?, to_int(&items[1])?, to_int(&items[2])?])
            }
            Node::Bounds(kind) => {
                let bound = |tree: &Tree| -> Res<Bound> {
                    Ok(match kind {
                        Number::Int => Bound::Int(to_int(tree)?),
                        Number::Double => Bound::Double(number(tree)?),
                    })
                };
                let (min, max) = match tree {
                    Tree::Map(_) => (
                        tree.get("min").map(bound).transpose()?,
                        tree.get("max").map(bound).transpose()?,
                    ),
                    other => (Some(bound(other)?), Some(bound(other)?)),
                };
                if let (Some(low), Some(high)) = (&min, &max)
                    && bound_value(low) > bound_value(high)
                {
                    return Err("min above max".into());
                }
                V::Bounds(min, max)
            }
            Node::Optional(inner) => V::Opt(Some(Box::new(self.read_saved(*inner, tree, format)?))),
            Node::List {
                item,
                min,
                max,
                bare,
            } => {
                let items = match tree.items() {
                    Some(items) => items,
                    None if *bare => vec![tree.clone()],
                    None => return Err(format!("not a list: {tree:?}")),
                };
                if items.len() < *min || max.is_some_and(|max| items.len() > max) {
                    return Err("list size out of range".into());
                }
                V::List(
                    items
                        .iter()
                        .map(|item_tree| self.read_saved(*item, item_tree, format))
                        .collect::<Res<_>>()?,
                )
            }
            Node::Repeat { item, count, .. } => {
                let items = tree
                    .items()
                    .filter(|items| items.len() == *count)
                    .ok_or("repeat count")?;
                V::List(
                    items
                        .iter()
                        .map(|item_tree| self.read_saved(*item, item_tree, format))
                        .collect::<Res<_>>()?,
                )
            }
            Node::Record { fields, bare } => match (tree, bare) {
                (Tree::Map(entries), _) => self.read_record(fields, entries, format)?,
                (other, Some(index)) => {
                    let name = fields[*index].name.clone();
                    self.read_record(fields, &[(name, other.clone())], format)?
                }
                (other, None) => return Err(format!("record needs a map, got {other:?}")),
            },
            Node::Set(item) => {
                let mut items: Vec<V> = Vec::new();
                for item_tree in tree.items().ok_or("set needs a list")? {
                    let value = self.read_saved(*item, &item_tree, format)?;
                    if !items.iter().any(|other| same(other, &value)) {
                        items.push(value);
                    }
                }
                V::Set(items)
            }
            Node::Map { key, value } => match tree {
                Tree::Map(entries) => V::Map(
                    entries
                        .iter()
                        .map(|(name, entry)| {
                            Ok((
                                self.read_saved(*key, &Tree::Str(name.clone()), format)?,
                                self.read_saved(*value, entry, format)?,
                            ))
                        })
                        .collect::<Res<_>>()?,
                ),
                other => return Err(format!("map needs a map, got {other:?}")),
            },
            Node::Multimap { item, key, max } => {
                let Node::Record { fields, bare } = self.shapes.node(*item)? else {
                    return Err("multimap item is not a record".into());
                };
                let key_name = fields[*key].name.clone();
                let elements: Vec<Tree> = match tree {
                    Tree::Map(entries) => {
                        let mut elements = Vec::new();
                        for (name, members) in entries {
                            for member in members.items().unwrap_or_else(|| vec![members.clone()]) {
                                let mut map = match (member, bare) {
                                    (Tree::Map(map), _) => map,
                                    (other, Some(index)) => {
                                        vec![(fields[*index].name.clone(), other)]
                                    }
                                    (other, None) => {
                                        return Err(format!("multimap member {other:?}"));
                                    }
                                };
                                map.push((key_name.clone(), Tree::Str(name.clone())));
                                elements.push(Tree::Map(map));
                            }
                        }
                        elements
                    }
                    other => other.items().ok_or("multimap needs a list or a map")?,
                };
                if max.is_some_and(|max| elements.len() > max) {
                    return Err("multimap too long".into());
                }
                let items = elements
                    .iter()
                    .map(|element| self.read_saved(*item, element, format))
                    .collect::<Res<Vec<_>>>()?;
                V::List(group(items, *key))
            }
            Node::KeyedMap { roots, max } => {
                let Tree::Map(entries) = tree else {
                    return Err("keyed map needs a map".into());
                };
                if max.is_some_and(|max| entries.len() > max) {
                    return Err("keyed map too long".into());
                }
                let mut values = Vec::new();
                for (name, entry) in entries {
                    let name = namespaced(name);
                    let predicate = match roots {
                        Roots::Predicate => self.shapes.predicate_id(&name),
                        Roots::Component => None,
                    };
                    values.push(match predicate {
                        Some(id) => (
                            true,
                            id,
                            self.read_saved(self.shapes.predicate_root(id)?.1, entry, format)?,
                        ),
                        None => {
                            let id = self
                                .shapes
                                .type_id(&name)
                                .ok_or_else(|| format!("no type {name}"))?;
                            match roots {
                                Roots::Component => (
                                    false,
                                    id,
                                    self.read_saved(self.shapes.type_root(id)?.1, entry, format)?,
                                ),
                                Roots::Predicate => (false, id, V::Unit),
                            }
                        }
                    });
                }
                V::Keyed(values)
            }
            Node::EntryOrInline {
                registry,
                inline,
                wire_only,
            } => match (tree, inline) {
                (Tree::Str(name), _) => V::Ref(self.names.id(registry, name)?),
                (other, Some(inline)) if !wire_only => {
                    V::Inline(Box::new(self.read_saved(*inline, other, format)?))
                }
                (other, _) => return Err(format!("no saved inline case: {other:?}")),
            },
            Node::EntrySet(registry) => match tree {
                Tree::Str(name) => match name.strip_prefix('#') {
                    Some(tag) => V::Tag(namespaced(tag)),
                    None => V::Ids(vec![self.names.id(registry, name)?]),
                },
                other => V::Ids(
                    other
                        .items()
                        .ok_or("entry set needs a string or a list")?
                        .iter()
                        .map(|name| self.names.id(registry, string(name)?))
                        .collect::<Res<_>>()?,
                ),
            },
            Node::Choice { tag, order, cases } => match tag {
                Tag::Bool => {
                    let mut errors = Vec::new();
                    for case in order {
                        match self.read_saved(*cases.get(*case).ok_or("case")?, tree, format) {
                            Ok(value) => return Ok(V::Case(*case, Box::new(value))),
                            Err(error) => errors.push(error),
                        }
                    }
                    return Err(format!("no case accepts the value: {errors:?}"));
                }
                Tag::Entry { key, registry } => {
                    let id = self
                        .names
                        .id(registry, string(tree.get(key).ok_or("choice key")?)?)?;
                    let case = usize::try_from(id)
                        .ok()
                        .filter(|case| *case < cases.len())
                        .ok_or("case")?;
                    V::Case(case, Box::new(self.read_saved(cases[case], tree, format)?))
                }
                Tag::Word { key, words } => {
                    let name = string(tree.get(key).ok_or("choice key")?)?;
                    let case = words
                        .iter()
                        .position(|(word, _)| word == name)
                        .ok_or("choice word")?;
                    V::Case(
                        case,
                        Box::new(self.read_saved(*cases.get(case).ok_or("case")?, tree, format)?),
                    )
                }
            },
            Node::Stack => self.read_saved_stack(tree, format)?,
            Node::Slots { max } => {
                let mut slots: Vec<V> = Vec::new();
                for slot in tree.items().ok_or("slots need a list")? {
                    let index = usize::try_from(to_int(slot.get("slot").ok_or("slot")?)?)
                        .map_err(|_| "slot")?;
                    if max.is_some_and(|max| index >= max) {
                        return Err("slot out of range".into());
                    }
                    if slots.len() <= index {
                        slots.resize(index + 1, V::Opt(None));
                    }
                    slots[index] = V::Opt(Some(Box::new(
                        self.read_saved_stack(slot.get("item").ok_or("item")?, format)?,
                    )));
                }
                V::List(slots)
            }
            Node::TypedNbt(registry) => {
                let tag = self.free_nbt(tree, format)?;
                let NbtTag::Compound(mut compound) = tag else {
                    return Err("typed NBT needs a compound".into());
                };
                let position = compound
                    .child_tags
                    .iter()
                    .position(|(key, _)| key == "id")
                    .ok_or("no id")?;
                let (_, id) = compound.child_tags.remove(position);
                let NbtTag::String(name) = id else {
                    return Err("id is not a string".into());
                };
                V::Typed(self.names.id(registry, &name)?, NbtTag::Compound(compound))
            }
            Node::SavedNbt(inner) | Node::Unsaved(inner) => {
                self.read_saved(*inner, tree, format)?
            }
            Node::Use(_) => return Err("unresolved use".into()),
        })
    }

    fn free_nbt(&self, tree: &Tree, format: Format) -> Res<NbtTag> {
        Ok(match (tree, format) {
            (Tree::Str(snbt), _) => {
                mcrs_minecraft_snbt::parse_tag(snbt).map_err(|error| format!("snbt: {error:?}"))?
            }
            (tree, Format::Json) => tree::to_nbt(&tree::json_to_nbt_tree(tree)),
            (tree, Format::Nbt) => tree::to_nbt(tree),
        })
    }

    fn read_saved_stack(&self, tree: &Tree, format: Format) -> Res<V> {
        let (item, count, components) = match tree {
            Tree::Str(name) => (name.as_str(), 1, None),
            Tree::Map(_) => (
                string(tree.get("id").ok_or("stack id")?)?,
                tree.get("count").map(to_int).transpose()?.unwrap_or(1),
                tree.get("components"),
            ),
            other => return Err(format!("stack needs a map, got {other:?}")),
        };
        let item = self.names.id("minecraft:item", item)?;
        if item == 0 || !(1..=99).contains(&count) {
            return Err("bad item or count".into());
        }
        let mut set = Vec::new();
        let mut removed = Vec::new();
        if let Some(Tree::Map(entries)) = components {
            for (key, value) in entries {
                match key.strip_prefix('!') {
                    Some(name) => removed.push(
                        self.shapes
                            .type_id(&namespaced(name))
                            .ok_or("unknown type")?,
                    ),
                    None => {
                        let id = self
                            .shapes
                            .type_id(&namespaced(key))
                            .ok_or("unknown type")?;
                        set.push((
                            id,
                            self.read_saved(self.shapes.type_root(id)?.1, value, format)?,
                        ));
                    }
                }
            }
        }
        Ok(V::Stack {
            item,
            count,
            set,
            removed,
        })
    }

    pub fn write_saved(&self, node: NodeId, value: &V) -> Res<Tree> {
        Ok(match (self.shapes.node(node)?, value) {
            (Node::Unit, V::Unit) => Tree::Map(Vec::new()),
            (Node::Bool, V::Bool(value)) => Tree::Bool(*value),
            (Node::Byte(_), V::Byte(value)) => Tree::Byte(*value),
            (Node::Int { .. } | Node::FixedInt { .. }, V::Int(value)) => Tree::Int(*value),
            (Node::Long, V::Long(value)) => Tree::Long(*value),
            (Node::Float { .. }, V::Float(value)) => Tree::Float(*value),
            (Node::Double, V::Double(value)) => Tree::Double(*value),
            (Node::Str { .. } | Node::Name, V::Str(value)) => Tree::Str(value.clone()),
            (Node::Entry(registry), V::Id(id)) => {
                Tree::Str(self.names.name(registry, *id)?.to_owned())
            }
            (Node::Word(words), V::Id(id)) => Tree::Str(
                words
                    .iter()
                    .find(|(_, word)| word == id)
                    .ok_or("word id")?
                    .0
                    .clone(),
            ),
            (Node::Text, V::Text(tag)) => int_tree(tree::from_json(
                &serde_json::to_value(text(tag)?).map_err(|error| error.to_string())?,
            )?),
            (Node::Nbt { snbt: true }, V::Nbt(tag)) => Tree::Str(mcrs_minecraft_snbt::write(tag)),
            (Node::Nbt { snbt: false }, V::Nbt(tag)) => tree::from_nbt(tag),
            (Node::Position, V::Pos(position)) => Tree::IntArray(position.to_vec()),
            (Node::Bounds(_), V::Bounds(min, max)) => {
                let bound = |bound: &Bound| match bound {
                    Bound::Int(value) => Tree::Int(*value),
                    Bound::Double(value) => Tree::Double(*value),
                };
                match (min, max) {
                    (Some(low), Some(high)) if bound_value(low) == bound_value(high) => bound(low),
                    _ => Tree::Map(
                        [("min", min), ("max", max)]
                            .into_iter()
                            .filter_map(|(name, value)| {
                                Some((name.to_owned(), bound(value.as_ref()?)))
                            })
                            .collect(),
                    ),
                }
            }
            (Node::Optional(inner), V::Opt(Some(value))) => self.write_saved(*inner, value)?,
            (Node::List { item, bare, .. }, V::List(items)) => {
                let trees = items
                    .iter()
                    .map(|value| self.write_saved(*item, value))
                    .collect::<Res<Vec<_>>>()?;
                match trees.as_slice() {
                    [single] if *bare => single.clone(),
                    _ => Tree::List(trees),
                }
            }
            (
                Node::Repeat {
                    item, int_array, ..
                },
                V::List(items),
            ) => {
                let trees = items
                    .iter()
                    .map(|value| self.write_saved(*item, value))
                    .collect::<Res<Vec<_>>>()?;
                if *int_array {
                    Tree::IntArray(trees.iter().map(to_int).collect::<Res<_>>()?)
                } else {
                    Tree::List(trees)
                }
            }
            (Node::Set(item) | Node::Multimap { item, .. }, V::Set(items) | V::List(items)) => {
                Tree::List(
                    items
                        .iter()
                        .map(|value| self.write_saved(*item, value))
                        .collect::<Res<_>>()?,
                )
            }
            (Node::Record { fields, .. }, V::Record(values)) => {
                let mut entries = Vec::new();
                for (index, (field, value)) in fields.iter().zip(values).enumerate() {
                    if !field.held || matches!(value, V::Opt(None)) {
                        continue;
                    }
                    if !field.always
                        && let Some(default) = self.field_default(fields, index, values)?
                        && same(value, &default)
                    {
                        continue;
                    }
                    entries.push((field.name.clone(), self.write_saved(field.shape, value)?));
                }
                Tree::Map(entries)
            }
            (Node::Map { key, value: shape }, V::Map(entries)) => Tree::Map(
                entries
                    .iter()
                    .map(|(key_value, value)| {
                        let Tree::Str(name) = self.write_saved(*key, key_value)? else {
                            return Err("map key is not a string".to_owned());
                        };
                        Ok((name, self.write_saved(*shape, value)?))
                    })
                    .collect::<Res<_>>()?,
            ),
            (Node::KeyedMap { .. }, V::Keyed(entries)) => Tree::Map(
                entries
                    .iter()
                    .map(|(predicate, id, value)| {
                        Ok(if *predicate {
                            let (name, root) = self.shapes.predicate_root(*id)?;
                            (name.to_owned(), self.write_saved(root, value)?)
                        } else {
                            let (name, root) = self.shapes.type_root(*id)?;
                            let tree = match value {
                                V::Unit => Tree::Map(Vec::new()),
                                value => self.write_saved(root, value)?,
                            };
                            (name.to_owned(), tree)
                        })
                    })
                    .collect::<Res<_>>()?,
            ),
            (Node::EntryOrInline { registry, .. }, V::Ref(id)) => {
                Tree::Str(self.names.name(registry, *id)?.to_owned())
            }
            (
                Node::EntryOrInline {
                    inline: Some(inline),
                    wire_only: false,
                    ..
                },
                V::Inline(value),
            ) => self.write_saved(*inline, value)?,
            (Node::EntrySet(_), V::Tag(name)) => Tree::Str(format!("#{name}")),
            (Node::EntrySet(registry), V::Ids(ids)) => {
                let names = ids
                    .iter()
                    .map(|id| Ok(Tree::Str(self.names.name(registry, *id)?.to_owned())))
                    .collect::<Res<Vec<_>>>()?;
                match names.as_slice() {
                    [single] => single.clone(),
                    _ => Tree::List(names),
                }
            }
            (Node::Choice { tag, cases, .. }, V::Case(case, value)) => {
                let tree = self.write_saved(*cases.get(*case).ok_or("case")?, value)?;
                let (key, name) = match tag {
                    Tag::Bool => return Ok(tree),
                    Tag::Entry { key, registry } => (
                        key,
                        self.names
                            .name(registry, i32::try_from(*case).map_err(|_| "case")?)?
                            .to_owned(),
                    ),
                    Tag::Word { key, words } => (key, words.get(*case).ok_or("case")?.0.clone()),
                };
                let Tree::Map(mut entries) = tree else {
                    return Err("a keyed case is not a map".into());
                };
                entries.push((key.clone(), Tree::Str(name)));
                Tree::Map(entries)
            }
            (Node::Stack, stack) => self.write_saved_stack(stack)?,
            (Node::Slots { .. }, V::List(slots)) => {
                let mut list = Vec::new();
                for (index, slot) in slots.iter().enumerate() {
                    if let V::Opt(Some(stack)) = slot {
                        list.push(Tree::Map(vec![
                            (
                                "slot".to_owned(),
                                Tree::Int(i32::try_from(index).map_err(|_| "slot")?),
                            ),
                            ("item".to_owned(), self.write_saved_stack(stack)?),
                        ]));
                    }
                }
                Tree::List(list)
            }
            (Node::TypedNbt(registry), V::Typed(id, tag)) => {
                let Tree::Map(mut entries) = tree::from_nbt(tag) else {
                    return Err("typed NBT is not a compound".into());
                };
                entries.push((
                    "id".to_owned(),
                    Tree::Str(self.names.name(registry, *id)?.to_owned()),
                ));
                Tree::Map(entries)
            }
            (Node::SavedNbt(inner), value) => self.write_saved(*inner, value)?,
            (Node::Unsaved(_), _) => return Err("the type has no saved form".into()),
            (node, value) => return Err(format!("saved write: {node:?} does not take {value:?}")),
        })
    }

    fn write_saved_stack(&self, stack: &V) -> Res<Tree> {
        let V::Stack {
            item,
            count,
            set,
            removed,
        } = stack
        else {
            return Err("not a stack".into());
        };
        let mut entries = vec![(
            "id".to_owned(),
            Tree::Str(self.names.name("minecraft:item", *item)?.to_owned()),
        )];
        if *count != 1 {
            entries.push(("count".to_owned(), Tree::Int(*count)));
        }
        let mut components = Vec::new();
        for (id, value) in set {
            let (name, root) = self.shapes.type_root(*id)?;
            if matches!(self.shapes.node(root)?, Node::Unsaved(_)) {
                continue;
            }
            components.push((name.to_owned(), self.write_saved(root, value)?));
        }
        for id in removed {
            components.push((
                format!("!{}", self.shapes.type_root(*id)?.0),
                Tree::Map(Vec::new()),
            ));
        }
        if !components.is_empty() {
            entries.push(("components".to_owned(), Tree::Map(components)));
        }
        Ok(Tree::Map(entries))
    }
}

fn bound_value(bound: &Bound) -> f64 {
    match bound {
        Bound::Int(value) => f64::from(*value),
        Bound::Double(value) => *value,
    }
}
