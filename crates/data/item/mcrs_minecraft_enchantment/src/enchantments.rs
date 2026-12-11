use core::num::NonZeroU8;

use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Entries;
use mcrs_minecraft_item_shape::EntryKey;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_resource_id::Id;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeMap;

const ID_CAPACITY: usize = 1 << u16::BITS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EnchantmentLevel {
    pub enchantment: Id<Enchantment>,
    pub level: NonZeroU8,
}

#[derive(Clone, Copy, Debug)]
pub struct Enchantments<'a> {
    source: Source<'a>,
}

#[derive(Clone, Copy, Debug)]
enum Source<'a> {
    Cursor(Entries<'a>),
    Levels(&'a [EnchantmentLevel]),
}

impl<'a> Enchantments<'a> {
    #[must_use]
    pub fn new(levels: &'a [EnchantmentLevel]) -> Option<Self> {
        levels
            .is_sorted_by(|left, right| left.enchantment < right.enchantment)
            .then_some(Self {
                source: Source::Levels(levels),
            })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.listed().next().is_none()
    }

    #[must_use]
    pub fn level(&self, enchantment: Id<Enchantment>) -> Option<NonZeroU8> {
        self.listed()
            .filter(|entry| entry.enchantment == enchantment)
            .last()
            .map(|entry| entry.level)
    }

    pub fn iter(&self) -> impl Iterator<Item = EnchantmentLevel> + 'a {
        let all = *self;
        all.listed()
            .enumerate()
            .filter(move |(index, entry)| {
                all.listed()
                    .skip(index.saturating_add(1))
                    .all(|later| later.enchantment != entry.enchantment)
            })
            .map(|(_, entry)| entry)
    }

    fn listed(self) -> impl Iterator<Item = EnchantmentLevel> + 'a {
        let (entries, levels) = match self.source {
            Source::Cursor(entries) => (Some(entries), &[][..]),
            Source::Levels(levels) => (None, levels),
        };
        entries
            .into_iter()
            .flatten()
            .map_while(Result::ok)
            .filter_map(|(key, value)| read_entry(key, value))
            .chain(levels.iter().copied())
    }
}

fn read_entry(key: EntryKey<'_>, value: ValueRef<'_>) -> Option<EnchantmentLevel> {
    let EntryKey::Value(key) = key else {
        return None;
    };
    let Ok(ValueView::Entry(EntryRef::Id(id))) = ValueView::of(key) else {
        return None;
    };
    let Ok(ValueView::Leaf(Leaf::Int(level))) = ValueView::of(value) else {
        return None;
    };
    Some(EnchantmentLevel {
        enchantment: Id::checked(u16::try_from(id).ok()?, ID_CAPACITY)?,
        level: NonZeroU8::new(u8::try_from(level).ok()?)?,
    })
}

impl<'a> Typed<'a> for Enchantments<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Enchantments.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Entries(entries)) => Some(Self {
                source: Source::Cursor(entries),
            }),
            _ => None,
        }
    }
}

impl Serialize for Enchantments<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for entry in self.iter() {
            map.serialize_entry(&entry.enchantment.number(), &entry.level.get())?;
        }
        map.end()
    }
}

impl<'a> TypedWrite<'a> for Enchantments<'a> {}
