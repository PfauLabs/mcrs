use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::Compound;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(&'static str),
    List(&'static [Tag]),
    Compound(Fields),
    IntArray(&'static [i32]),
}

pub type Fields = &'static [(&'static str, Tag)];

impl Tag {
    pub(crate) fn to_nbt(self) -> mcrs_minecraft_nbt::Tag {
        match self {
            Tag::Byte(value) => mcrs_minecraft_nbt::Tag::Byte(value),
            Tag::Short(value) => mcrs_minecraft_nbt::Tag::Short(value),
            Tag::Int(value) => mcrs_minecraft_nbt::Tag::Int(value),
            Tag::Long(value) => mcrs_minecraft_nbt::Tag::Long(value),
            Tag::Float(value) => mcrs_minecraft_nbt::Tag::Float(value),
            Tag::Double(value) => mcrs_minecraft_nbt::Tag::Double(value),
            Tag::String(value) => mcrs_minecraft_nbt::Tag::from(value.to_owned()),
            Tag::List(items) => {
                mcrs_minecraft_nbt::Tag::List(items.iter().copied().map(Tag::to_nbt).collect())
            }
            Tag::Compound(fields) => mcrs_minecraft_nbt::Tag::Compound(compound(fields)),
            Tag::IntArray(ints) => mcrs_minecraft_nbt::Tag::from(ints.to_vec()),
        }
    }
}

pub fn compound(fields: &[(&str, Tag)]) -> Compound {
    Compound::from_iter(
        fields
            .iter()
            .map(|(name, tag)| ((*name).to_owned(), tag.to_nbt())),
    )
}

fn bucket(name: &str, buckets: u32) -> u32 {
    let hash = name.encode_utf16().fold(0u32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(unit.into())
    });
    (hash ^ (hash >> 16)) & (buckets - 1)
}

pub fn layered(layers: &[Fields]) -> Compound {
    let mut fields: Vec<(&str, Tag)> = Vec::new();
    for (name, tag) in layers.iter().copied().flatten() {
        match fields.iter_mut().find(|(known, _)| known == name) {
            Some(field) => field.1 = *tag,
            None => fields.push((name, *tag)),
        }
    }
    let mut buckets = 16;
    while fields.len() * 4 > buckets as usize * 3 {
        buckets *= 2;
    }
    fields.sort_by_key(|(name, _)| (bucket(name, buckets), *name));
    compound(&fields)
}

pub(super) enum BlockData {
    Jigsaw {
        name: String,
        pool: String,
        final_state: String,
        aligned: bool,
    },
    Fixed(Compound),
}

fn texts(fields: &[(&str, &str)]) -> Compound {
    Compound::from_iter(fields.iter().map(|(name, value)| {
        (
            (*name).to_owned(),
            mcrs_minecraft_nbt::Tag::from((*value).to_owned()),
        )
    }))
}

pub(super) fn chest(loot_table: &str) -> BlockData {
    BlockData::Fixed(texts(&[
        ("LootTable", loot_table),
        ("id", BlockEntityType::Chest.as_static_str()),
    ]))
}

impl BlockData {
    pub(super) fn to_nbt(&self, vertical: bool) -> Compound {
        match self {
            BlockData::Fixed(nbt) => nbt.clone(),
            BlockData::Jigsaw {
                name,
                pool,
                final_state,
                aligned,
            } => {
                let joint = if vertical && !aligned {
                    "rollable"
                } else {
                    "aligned"
                };
                texts(&[
                    ("joint", joint),
                    ("final_state", final_state),
                    ("name", name),
                    ("pool", pool),
                    ("id", BlockEntityType::Jigsaw.as_static_str()),
                    ("target", name),
                ])
            }
        }
    }
}
