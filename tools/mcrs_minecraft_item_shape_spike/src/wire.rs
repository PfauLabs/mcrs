use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::{Decode, Encode, VarInt};

use crate::names::Names;
use crate::saved;
use crate::shape::{Node, NodeId, OutOfRange, Roots, Shapes, Tag};
use crate::tree::{self, Format};
use crate::value::{V, same};

pub struct Walk<'a> {
    pub shapes: &'a Shapes,
    pub names: &'a Names,
}

type Res<T> = Result<T, String>;

fn err(error: mcrs_minecraft_wire::Error) -> String {
    format!("{error:?}")
}

fn var_int(r: &mut &[u8]) -> Res<i32> {
    VarInt::decode(r).map(|value| value.0).map_err(err)
}

fn put_var_int(w: &mut Vec<u8>, value: i32) {
    let _ = VarInt(value).encode(&mut *w);
}

fn count(r: &mut &[u8], max: Option<usize>) -> Res<usize> {
    let n = usize::try_from(var_int(r)?).map_err(|_| "negative count".to_owned())?;
    match max {
        Some(max) if n > max => Err(format!("count {n} above {max}")),
        _ => Ok(n),
    }
}

fn take<const N: usize>(r: &mut &[u8]) -> Res<[u8; N]> {
    let (head, rest) = r.split_at_checked(N).ok_or("end of input")?;
    *r = rest;
    head.try_into().map_err(|_| "end of input".to_owned())
}

fn boolean(r: &mut &[u8]) -> Res<bool> {
    match take::<1>(r)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(format!("bad boolean {other}")),
    }
}

fn nbt(r: &mut &[u8]) -> Res<NbtTag> {
    NbtTag::decode(r).map_err(err)
}

fn put_nbt(w: &mut Vec<u8>, tag: &NbtTag) -> Res<()> {
    tag.encode(&mut *w).map_err(err)
}

fn index(cases: usize, id: i32) -> Res<usize> {
    usize::try_from(id)
        .ok()
        .filter(|id| *id < cases)
        .ok_or_else(|| format!("case {id} out of range"))
}

impl Walk<'_> {
    pub fn read(&self, node: NodeId, r: &mut &[u8]) -> Res<V> {
        Ok(match self.shapes.node(node)? {
            Node::Unit => V::Unit,
            Node::Bool => V::Bool(boolean(r)?),
            Node::Byte(out_of_range) => {
                let value = var_int(r)?;
                let value = match out_of_range {
                    OutOfRange::Error => {
                        u8::try_from(value).map_err(|_| "unsigned byte out of range".to_owned())?
                    }
                    OutOfRange::Clamp => value.clamp(0, 255) as u8,
                };
                V::Byte(value as i8)
            }
            Node::Int { .. } => V::Int(var_int(r)?),
            Node::FixedInt { .. } => V::Int(i32::from_be_bytes(take(r)?)),
            Node::Long => V::Long(i64::from_be_bytes(take(r)?)),
            Node::Float { .. } => V::Float(f32::from_be_bytes(take(r)?)),
            Node::Double => V::Double(f64::from_be_bytes(take(r)?)),
            Node::Str { .. } | Node::Name => V::Str(String::decode(r).map_err(err)?),
            Node::Entry(registry) => {
                let id = var_int(r)?;
                self.names.name(registry, id)?;
                V::Id(id)
            }
            Node::Word(words) => {
                let id = var_int(r)?;
                words
                    .iter()
                    .find(|(_, word)| *word == id)
                    .ok_or_else(|| format!("word id {id} out of list"))?;
                V::Id(id)
            }
            Node::Text => V::Text(nbt(r)?),
            Node::Nbt { .. } => V::Nbt(nbt(r)?),
            Node::Position => {
                let packed = i64::from_be_bytes(take(r)?);
                V::Pos([
                    (packed >> 38) as i32,
                    (packed << 52 >> 52) as i32,
                    (packed << 26 >> 38) as i32,
                ])
            }
            Node::Bounds(_) => return Err("bounds have no wire form".into()),
            Node::Optional(inner) => V::Opt(if boolean(r)? {
                Some(Box::new(self.read(*inner, r)?))
            } else {
                None
            }),
            Node::List { item, max, .. } => {
                let n = count(r, *max)?;
                V::List((0..n).map(|_| self.read(*item, r)).collect::<Res<_>>()?)
            }
            Node::Repeat { item, count, .. } => V::List(
                (0..*count)
                    .map(|_| self.read(*item, r))
                    .collect::<Res<_>>()?,
            ),
            Node::Record { fields, .. } => {
                let mut values: Vec<V> = Vec::new();
                for (index, field) in fields.iter().enumerate() {
                    let value = match self.read(field.shape, r)? {
                        V::Opt(None) => self
                            .field_default(fields, index, &values)?
                            .unwrap_or(V::Opt(None)),
                        value => value,
                    };
                    values.push(if field.held {
                        value
                    } else {
                        saved::absent(self.shapes, field.shape)?
                    });
                }
                V::Record(values)
            }
            Node::Set(item) => {
                let n = count(r, None)?;
                let mut items: Vec<V> = Vec::new();
                for _ in 0..n {
                    let value = self.read(*item, r)?;
                    if !items.iter().any(|other| crate::value::same(other, &value)) {
                        items.push(value);
                    }
                }
                V::Set(items)
            }
            Node::Map { key, value } => {
                let n = count(r, None)?;
                V::Map(
                    (0..n)
                        .map(|_| Ok((self.read(*key, r)?, self.read(*value, r)?)))
                        .collect::<Res<_>>()?,
                )
            }
            Node::Multimap { item, key, max } => {
                let n = count(r, *max)?;
                let items = (0..n)
                    .map(|_| self.read(*item, r))
                    .collect::<Res<Vec<_>>>()?;
                V::List(saved::group(items, *key))
            }
            Node::KeyedMap { roots, max } => {
                let n = count(r, *max)?;
                let mut entries = Vec::new();
                for _ in 0..n {
                    entries.push(match roots {
                        Roots::Component => {
                            let id = var_int(r)?;
                            let (_, root) = self.shapes.type_root(id)?;
                            (false, id, self.read(root, r)?)
                        }
                        Roots::Predicate => {
                            let predicate = boolean(r)?;
                            let id = var_int(r)?;
                            let tag = nbt(r)?;
                            let value = if predicate {
                                let (_, root) = self.shapes.predicate_root(id)?;
                                self.read_saved(root, &tree::from_nbt(&tag), Format::Nbt)?
                            } else {
                                self.shapes.type_root(id)?;
                                V::Unit
                            };
                            (predicate, id, value)
                        }
                    });
                }
                V::Keyed(entries)
            }
            Node::EntryOrInline {
                registry, inline, ..
            } => match var_int(r)? {
                0 => V::Inline(Box::new(self.read(inline.ok_or("no inline case")?, r)?)),
                reference => {
                    self.names.name(registry, reference - 1)?;
                    V::Ref(reference - 1)
                }
            },
            Node::EntrySet(registry) => match var_int(r)? {
                0 => V::Tag(String::decode(r).map_err(err)?),
                n => {
                    let ids = (1..n).map(|_| var_int(r)).collect::<Res<Vec<_>>>()?;
                    for id in &ids {
                        self.names.name(registry, *id)?;
                    }
                    V::Ids(ids)
                }
            },
            Node::Choice { tag, cases, .. } => {
                let case = match tag {
                    Tag::Bool => usize::from(boolean(r)?),
                    Tag::Entry { registry, .. } => {
                        let id = var_int(r)?;
                        self.names.name(registry, id)?;
                        index(cases.len(), id)?
                    }
                    Tag::Word { words, .. } => {
                        let id = var_int(r)?;
                        let position = words
                            .iter()
                            .position(|(_, word)| *word == id)
                            .ok_or("word id out of list")?;
                        index(cases.len(), i32::try_from(position).map_err(|_| "case")?)?
                    }
                };
                V::Case(case, Box::new(self.read(cases[case], r)?))
            }
            Node::Stack => self.read_stack(r)?,
            Node::Slots { max } => {
                let n = count(r, *max)?;
                let mut slots = Vec::new();
                for _ in 0..n {
                    slots.push(V::Opt(if boolean(r)? {
                        Some(Box::new(self.read_stack(r)?))
                    } else {
                        None
                    }));
                }
                while matches!(slots.last(), Some(V::Opt(None))) {
                    slots.pop();
                }
                V::List(slots)
            }
            Node::TypedNbt(registry) => {
                let id = var_int(r)?;
                self.names.name(registry, id)?;
                V::Typed(id, nbt(r)?)
            }
            Node::SavedNbt(inner) => {
                self.read_saved(*inner, &tree::from_nbt(&nbt(r)?), Format::Nbt)?
            }
            Node::Unsaved(inner) => self.read(*inner, r)?,
            Node::Use(_) => return Err("unresolved use".into()),
        })
    }

    fn read_stack(&self, r: &mut &[u8]) -> Res<V> {
        let item = var_int(r)?;
        let count = var_int(r)?;
        if item == 0 || !(1..=99).contains(&count) {
            return Err("Item must be non-empty".into());
        }
        self.names.name("minecraft:item", item)?;
        let added = count_of(r)?;
        let removals = count_of(r)?;
        let mut set = Vec::new();
        for _ in 0..added {
            let id = var_int(r)?;
            let (_, root) = self.shapes.type_root(id)?;
            set.push((id, self.read(root, r)?));
        }
        let removed = (0..removals).map(|_| var_int(r)).collect::<Res<Vec<_>>>()?;
        Ok(V::Stack {
            item,
            count,
            set,
            removed,
        })
    }

    pub fn write(&self, node: NodeId, value: &V, w: &mut Vec<u8>) -> Res<()> {
        match (self.shapes.node(node)?, value) {
            (Node::Unit, V::Unit) => {}
            (Node::Bool, V::Bool(value)) => w.push(u8::from(*value)),
            (Node::Byte(_), V::Byte(value)) => put_var_int(w, i32::from(*value as u8)),
            (Node::Int { .. }, V::Int(value)) => put_var_int(w, *value),
            (Node::FixedInt { .. }, V::Int(value)) => w.extend(value.to_be_bytes()),
            (Node::Long, V::Long(value)) => w.extend(value.to_be_bytes()),
            (Node::Float { .. }, V::Float(value)) => w.extend(value.to_be_bytes()),
            (Node::Double, V::Double(value)) => w.extend(value.to_be_bytes()),
            (Node::Str { .. } | Node::Name, V::Str(value)) => value.encode(&mut *w).map_err(err)?,
            (Node::Entry(_) | Node::Word(_), V::Id(id)) => put_var_int(w, *id),
            (Node::Text, V::Text(tag)) | (Node::Nbt { .. }, V::Nbt(tag)) => put_nbt(w, tag)?,
            (Node::Position, V::Pos([x, y, z])) => {
                let packed = ((i64::from(*x) & 0x3FF_FFFF) << 38)
                    | ((i64::from(*z) & 0x3FF_FFFF) << 12)
                    | (i64::from(*y) & 0xFFF);
                w.extend(packed.to_be_bytes());
            }
            (Node::Optional(inner), V::Opt(value)) => match value {
                Some(value) => {
                    w.push(1);
                    self.write(*inner, value, w)?;
                }
                None => w.push(0),
            },
            (
                Node::List { item, .. } | Node::Multimap { item, .. } | Node::Set(item),
                V::List(items) | V::Set(items),
            ) => {
                put_var_int(w, len(items.len())?);
                for value in items {
                    self.write(*item, value, w)?;
                }
            }
            (Node::Repeat { item, count, .. }, V::List(items)) if items.len() == *count => {
                for value in items {
                    self.write(*item, value, w)?;
                }
            }
            (Node::Record { fields, .. }, V::Record(values)) if fields.len() == values.len() => {
                for (index, (field, value)) in fields.iter().zip(values).enumerate() {
                    let omitted = matches!(self.shapes.node(field.shape)?, Node::Optional(_))
                        && self
                            .field_default(fields, index, values)?
                            .is_some_and(|default| same(value, &default));
                    if omitted {
                        w.push(0);
                    } else {
                        self.write(field.shape, value, w)?;
                    }
                }
            }
            (Node::Map { key, value: shape }, V::Map(entries)) => {
                put_var_int(w, len(entries.len())?);
                for (key_value, value) in entries {
                    self.write(*key, key_value, w)?;
                    self.write(*shape, value, w)?;
                }
            }
            (Node::KeyedMap { roots, .. }, V::Keyed(entries)) => {
                put_var_int(w, len(entries.len())?);
                for (predicate, id, value) in entries {
                    match roots {
                        Roots::Component => {
                            put_var_int(w, *id);
                            self.write(self.shapes.type_root(*id)?.1, value, w)?;
                        }
                        Roots::Predicate => {
                            w.push(u8::from(*predicate));
                            put_var_int(w, *id);
                            let saved = if *predicate {
                                self.write_saved(self.shapes.predicate_root(*id)?.1, value)?
                            } else {
                                crate::tree::Tree::Map(Vec::new())
                            };
                            put_nbt(w, &tree::to_nbt(&saved))?;
                        }
                    }
                }
            }
            (Node::EntryOrInline { .. }, V::Ref(id)) => put_var_int(w, id + 1),
            (
                Node::EntryOrInline {
                    inline: Some(inline),
                    ..
                },
                V::Inline(value),
            ) => {
                w.push(0);
                self.write(*inline, value, w)?;
            }
            (Node::EntrySet(_), V::Tag(name)) => {
                w.push(0);
                name.encode(&mut *w).map_err(err)?;
            }
            (Node::EntrySet(_), V::Ids(ids)) => {
                put_var_int(w, len(ids.len() + 1)?);
                for id in ids {
                    put_var_int(w, *id);
                }
            }
            (Node::Choice { tag, cases, .. }, V::Case(case, value)) => {
                match tag {
                    Tag::Bool => w.push(u8::from(*case == 1)),
                    Tag::Entry { .. } => put_var_int(w, len(*case)?),
                    Tag::Word { words, .. } => put_var_int(w, words.get(*case).ok_or("case")?.1),
                }
                self.write(*cases.get(*case).ok_or("case")?, value, w)?;
            }
            (Node::Stack, stack @ V::Stack { .. }) => self.write_stack(stack, w)?,
            (Node::Slots { .. }, V::List(slots)) => {
                put_var_int(w, len(slots.len())?);
                for slot in slots {
                    match slot {
                        V::Opt(Some(stack)) => {
                            w.push(1);
                            self.write_stack(stack, w)?;
                        }
                        _ => w.push(0),
                    }
                }
            }
            (Node::TypedNbt(_), V::Typed(id, tag)) => {
                put_var_int(w, *id);
                put_nbt(w, tag)?;
            }
            (Node::SavedNbt(inner), value) => {
                put_nbt(w, &tree::to_nbt(&self.write_saved(*inner, value)?))?
            }
            (Node::Unsaved(inner), value) => self.write(*inner, value, w)?,
            (node, value) => return Err(format!("wire write: {node:?} does not take {value:?}")),
        }
        Ok(())
    }

    fn write_stack(&self, stack: &V, w: &mut Vec<u8>) -> Res<()> {
        let V::Stack {
            item,
            count,
            set,
            removed,
        } = stack
        else {
            return Err("not a stack".into());
        };
        put_var_int(w, *item);
        put_var_int(w, *count);
        put_var_int(w, len(set.len())?);
        put_var_int(w, len(removed.len())?);
        for (id, value) in set {
            put_var_int(w, *id);
            self.write(self.shapes.type_root(*id)?.1, value, w)?;
        }
        for id in removed {
            put_var_int(w, *id);
        }
        Ok(())
    }
}

fn count_of(r: &mut &[u8]) -> Res<usize> {
    count(r, None)
}

fn len(n: usize) -> Res<i32> {
    i32::try_from(n).map_err(|_| "length".to_owned())
}
