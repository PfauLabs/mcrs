use alloc::vec::Vec;
use core::num::NonZeroU8;

use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Entries;
use mcrs_minecraft_item_shape::EntryKey;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_resource_id::Id;

const ID_CAPACITY: usize = 1 << u16::BITS;

#[derive(Clone, Copy)]
pub(crate) struct ListedEnchantments<'a>(Entries<'a>);

impl<'a> Typed<'a> for ListedEnchantments<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Enchantments.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Entries(entries)) => Some(Self(entries)),
            _ => None,
        }
    }
}

impl ListedEnchantments<'_> {
    pub(crate) fn levels(self) -> Vec<(Id<Enchantment>, NonZeroU8)> {
        let mut levels: Vec<(Id<Enchantment>, NonZeroU8)> = Vec::new();
        for (key, value) in self.0.map_while(Result::ok) {
            let Some(entry) = read_entry(key, value) else {
                continue;
            };
            match levels.iter_mut().find(|(id, _)| *id == entry.0) {
                Some(held) => held.1 = entry.1,
                None => levels.push(entry),
            }
        }
        levels.sort_by_key(|(id, _)| *id);
        levels
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0
            .map_while(Result::ok)
            .all(|(key, value)| read_entry(key, value).is_none())
    }
}

fn read_entry(key: EntryKey<'_>, value: ValueRef<'_>) -> Option<(Id<Enchantment>, NonZeroU8)> {
    let EntryKey::Value(key) = key else {
        return None;
    };
    let Ok(ValueView::Entry(EntryRef::Id(id))) = ValueView::of(key) else {
        return None;
    };
    let Ok(ValueView::Leaf(Leaf::Int(level))) = ValueView::of(value) else {
        return None;
    };
    Some((
        Id::checked(u16::try_from(id).ok()?, ID_CAPACITY)?,
        NonZeroU8::new(u8::try_from(level).ok()?)?,
    ))
}
