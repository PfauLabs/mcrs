use core::hash::Hash;
use core::hash::Hasher;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Debug)]
pub struct EntityData {
    pub entity_type: EntityTypeId,
    data: NbtCompound,
}

impl EntityData {
    pub const TYPE_KEY: &'static str = "id";

    #[must_use]
    pub fn new(entity_type: EntityTypeId, mut data: NbtCompound) -> Self {
        data.child_tags.retain(|(key, _)| key != Self::TYPE_KEY);
        Self { entity_type, data }
    }

    #[must_use]
    pub fn data(&self) -> &NbtCompound {
        &self.data
    }
}

impl PartialEq for EntityData {
    fn eq(&self, other: &Self) -> bool {
        self.entity_type == other.entity_type && compounds_equal(&self.data, &other.data)
    }
}

impl Eq for EntityData {}

impl Hash for EntityData {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.entity_type.hash(state);
        self.data.child_tags.len().hash(state);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityTypeId(pub u16);

fn compounds_equal(left: &NbtCompound, right: &NbtCompound) -> bool {
    left.child_tags.len() == right.child_tags.len()
        && contains_each_entry(left, right)
        && contains_each_entry(right, left)
}

fn contains_each_entry(entries: &NbtCompound, within: &NbtCompound) -> bool {
    entries.child_tags.iter().all(|(key, value)| {
        within
            .child_tags
            .iter()
            .any(|(other_key, other)| key == other_key && tags_equal(value, other))
    })
}

fn tags_equal(left: &NbtTag, right: &NbtTag) -> bool {
    match (left, right) {
        (NbtTag::Compound(left), NbtTag::Compound(right)) => compounds_equal(left, right),
        (NbtTag::List(left), NbtTag::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| tags_equal(left, right))
        }
        (left, right) => left == right,
    }
}
