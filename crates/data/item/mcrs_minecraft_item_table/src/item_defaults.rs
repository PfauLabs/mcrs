use alloc::format;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_static_registry::KeyOrder;

const NAMESPACE: &str = "minecraft:";
const REMOVED: char = '!';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultValue {
    Remove,
    VarInt(u32),
    Holder {
        registry: &'static str,
        key: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultPatch {
    pub item: Item,
    pub component: DataComponentType,
    pub value: DefaultValue,
}

impl DefaultPatch {
    #[must_use]
    fn of(table: &[Self], item: Item) -> &[Self] {
        let start = table.partition_point(|row| row.item < item);
        let end = table.partition_point(|row| row.item <= item);
        table.get(start..end).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultItems {
    Every,
    Listed(&'static [Item]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentDefaults {
    pub component: DataComponentType,
    pub items: DefaultItems,
}

impl ComponentDefaults {
    #[must_use]
    fn has(table: &[Self], component: DataComponentType, item: Item) -> bool {
        let Ok(index) = table.binary_search_by_key(&component, |row| row.component) else {
            return false;
        };
        match table.get(index).map(|row| row.items) {
            Some(DefaultItems::Every) => true,
            Some(DefaultItems::Listed(items)) => items.binary_search(&item).is_ok(),
            None => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DefaultPatches {
    pub rows: &'static [DefaultPatch],
    pub items: &'static KeyOrder<Item>,
    pub components: &'static KeyOrder<DataComponentType>,
}

impl DefaultPatches {
    #[must_use]
    pub fn of(&self, item: u32) -> &'static [DefaultPatch] {
        self.items
            .key(item)
            .map_or(&[], |item| DefaultPatch::of(self.rows, item))
    }

    #[must_use]
    pub fn component_id(&self, component: DataComponentType) -> Option<u16> {
        self.components.id_u16(component)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DefaultHistory {
    pub rows: &'static [ComponentDefaults],
    pub items: Option<&'static KeyOrder<Item>>,
    pub components: Option<&'static KeyOrder<DataComponentType>>,
    pub renamed: &'static [(&'static str, DataComponentType)],
}

impl DefaultHistory {
    #[must_use]
    pub fn has(&self, item: u32, component: u32) -> bool {
        let item = self.items.and_then(|order| order.key(item));
        let component = self.components.and_then(|order| {
            order.key(component).or_else(|| {
                let name = order.name(component)?;
                self.renamed
                    .iter()
                    .find_map(|(renamed, key)| (*renamed == name).then_some(*key))
            })
        });
        item.zip(component)
            .is_some_and(|(item, component)| ComponentDefaults::has(self.rows, component, item))
    }

    #[must_use]
    pub fn counted(&self, item: &str, key: &str) -> bool {
        let Some(removed) = key.strip_prefix(REMOVED) else {
            return true;
        };
        let item = self.item_named(item);
        let component = self.component_named(removed);
        item.zip(component)
            .is_some_and(|(item, component)| ComponentDefaults::has(self.rows, component, item))
    }

    fn item_named(&self, name: &str) -> Option<Item> {
        let name = namespaced(name);
        match self.items {
            Some(order) => order.key(order.id_of(&name)?),
            None => Item::read(&name),
        }
    }

    fn component_named(&self, name: &str) -> Option<DataComponentType> {
        let name = namespaced(name);
        match self.components {
            Some(order) => {
                let id = order.id_of(&name)?;
                order.key(id).or_else(|| {
                    self.renamed
                        .iter()
                        .find_map(|(renamed, key)| (*renamed == name).then_some(*key))
                })
            }
            None => DataComponentType::read(&name),
        }
    }
}

fn namespaced(name: &str) -> alloc::borrow::Cow<'_, str> {
    if name.contains(':') {
        alloc::borrow::Cow::Borrowed(name)
    } else {
        alloc::borrow::Cow::Owned(format!("{NAMESPACE}{name}"))
    }
}
