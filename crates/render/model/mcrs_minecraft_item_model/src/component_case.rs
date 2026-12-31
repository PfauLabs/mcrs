use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::{InternedNames, SavedSeed};
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_nbt::Compare;
use serde::de::{DeserializeSeed, value};
use serde::{Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Fixed,
    Pending,
    Slot(u32),
}

#[derive(Debug, Clone)]
pub struct ComponentCase {
    pub saved: DataValue,
    pub component: ComponentType,
    pub wire: Option<Vec<u8>>,
    pub link: Link,
}

impl ComponentCase {
    pub(crate) fn read<L: NameIds>(
        component: DataComponentType,
        saved: DataValue,
        names: &L,
    ) -> Result<Self, SavedError> {
        let kind = ComponentType(component.id().number());
        let mut bytes = Vec::new();
        SavedSeed::new(SHAPES, kind, names, &mut bytes)
            .ok_or(SavedError::WireValueOnly(kind))?
            .deserialize(saved.as_ref().into_deserializer())
            .map_err(|_| SavedError::BadShapedValue(kind))?;
        Ok(Self {
            saved,
            component: kind,
            wire: Some(bytes),
            link: Link::Fixed,
        })
    }

    fn load(component: DataComponentType, saved: DataValue) -> Result<Self, SavedError> {
        match Self::read(component, saved.clone(), &InternedNames::default()) {
            Err(
                SavedError::UnnamedId(_) | SavedError::UnknownItem | SavedError::BadShapedValue(_),
            ) => {
                let names = InternedNames::of::<&str>([], [saved.as_ref()]);
                Self::read(component, saved, &names).map(|case| Self {
                    link: Link::Pending,
                    ..case
                })
            }
            read => read,
        }
    }

    pub(crate) fn load_all(
        component: DataComponentType,
        when: &DataValue,
    ) -> Result<Vec<Self>, SavedError> {
        let listed = when.as_ref().items().and_then(|mut items| {
            items.try_fold(Vec::new(), |mut cases, item| {
                let saved = item.read::<DataValue, value::Error>().ok()?;
                cases.push(Self::load(component, saved).ok()?);
                Some(cases)
            })
        });
        match listed {
            Some(cases) => Ok(cases),
            None => Self::load(component, when.clone()).map(|case| vec![case]),
        }
    }

    pub(crate) fn link_all<'a>(
        cases: impl Iterator<Item = &'a mut Self>,
        component: DataComponentType,
    ) -> Result<(), SavedError> {
        let mut pending: Vec<&mut Self> = cases.filter(|case| case.link == Link::Pending).collect();
        let names = InternedNames::of::<&str>([], pending.iter().map(|case| case.saved.as_ref()));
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
        let (Some(left), Some(right)) = (&self.wire, &other.wire) else {
            return false;
        };
        let left = ValueRef::new(&SHAPES, self.component, left);
        let right = ValueRef::new(&SHAPES, other.component, right);
        matches!((left, right), (Some(left), Some(right)) if ValueView::same_saved(left, right, &mut Compare::default()))
    }
}

impl Serialize for ComponentCase {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Serialize::serialize(&self.saved, s)
    }
}
