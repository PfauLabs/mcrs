use mcrs_minecraft_item::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack::read_saved_bytes;
use mcrs_minecraft_item_stack::read_saved_component;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::de::DeserializeSeed;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::case_names::CaseNames;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Fixed,
    Pending,
    Slot(u32),
}

#[derive(Debug, Clone)]
pub struct ComponentCase {
    pub saved: NbtTag,
    pub component: ComponentType,
    pub value: Option<Builtin>,
    pub wire: Option<Vec<u8>>,
    pub link: Link,
}

impl ComponentCase {
    pub(crate) fn read<L: NameLookup>(
        component: DataComponentType,
        saved: NbtTag,
        names: &L,
    ) -> Result<Self, SavedError> {
        let kind = ComponentType(component.id().number());
        if let Some(value) = read_saved_component(component.location(), &saved, names)? {
            return Ok(Self {
                saved,
                component: kind,
                value: Some(value),
                wire: None,
                link: Link::Fixed,
            });
        }
        let mut bytes = Vec::new();
        if read_saved_bytes(kind, &saved, names, &mut bytes)?.is_none() {
            return Err(SavedError::WireValueOnly(kind));
        }
        Ok(Self {
            saved,
            component: kind,
            value: None,
            wire: Some(bytes),
            link: Link::Fixed,
        })
    }

    fn load(component: DataComponentType, saved: NbtTag) -> Result<Self, SavedError> {
        match Self::read(component, saved.clone(), &CaseNames::default()) {
            Err(
                SavedError::UnknownEntry { .. }
                | SavedError::UnknownTag { .. }
                | SavedError::UnnamedId(_)
                | SavedError::UnknownItem
                | SavedError::BadShapedValue(_),
            ) => {
                let names = CaseNames::of([&saved]);
                Self::read(component, saved, &names).map(|case| Self {
                    link: Link::Pending,
                    ..case
                })
            }
            read => read,
        }
    }

    pub(crate) fn link_all<'a>(
        cases: impl Iterator<Item = &'a mut Self>,
        component: DataComponentType,
    ) -> Result<(), SavedError> {
        let mut pending: Vec<&mut Self> = cases.filter(|case| case.link == Link::Pending).collect();
        let names = CaseNames::of(pending.iter().map(|case| &case.saved));
        for case in &mut pending {
            **case = Self {
                link: Link::Pending,
                ..Self::read(component, case.saved.clone(), &names)?
            };
        }
        Ok(())
    }
}

impl PartialEq for ComponentCase {
    fn eq(&self, other: &Self) -> bool {
        match (&self.value, &other.value) {
            (Some(value), Some(other)) => return value == other,
            (Some(_), None) | (None, Some(_)) => return false,
            (None, None) => {}
        }
        let (Some(left), Some(right)) = (&self.wire, &other.wire) else {
            return false;
        };
        let left = ValueRef::new(&SHAPES, self.component, left);
        let right = ValueRef::new(&SHAPES, other.component, right);
        matches!((left, right), (Some(left), Some(right)) if ValueView::same_saved(left, right))
    }
}

impl Serialize for ComponentCase {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Serialize::serialize(&self.saved, s)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ComponentWhenSeed(pub(crate) DataComponentType);

impl<'de> DeserializeSeed<'de> for ComponentWhenSeed {
    type Value = Vec<ComponentCase>;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let saved: NbtTag = Deserialize::deserialize(d)?;
        if let NbtTag::List(items) = &saved {
            let listed: Result<Vec<ComponentCase>, SavedError> = items
                .iter()
                .map(|item| ComponentCase::load(self.0, item.clone()))
                .collect();
            if let Ok(cases) = listed {
                return Ok(cases);
            }
        }
        ComponentCase::load(self.0, saved)
            .map(|case| vec![case])
            .map_err(D::Error::custom)
    }
}
