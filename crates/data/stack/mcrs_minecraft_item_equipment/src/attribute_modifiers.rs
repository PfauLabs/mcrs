use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Elements;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::TextTape;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

use crate::SlotGroup;

#[derive(Clone, Copy, Debug)]
pub struct AttributeModifiers<'a> {
    source: Source<'a>,
}

#[derive(Clone, Copy, Debug)]
enum Source<'a> {
    Cursor(Elements<'a>),
    Modifiers(&'a [AttributeModifier<'a>]),
}

impl<'a> AttributeModifiers<'a> {
    #[must_use]
    pub fn new(modifiers: &'a [AttributeModifier<'a>]) -> Self {
        Self {
            source: Source::Modifiers(modifiers),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = AttributeModifier<'a>> + Clone + 'a {
        let (elements, modifiers) = match self.source {
            Source::Cursor(elements) => (Some(elements), &[][..]),
            Source::Modifiers(modifiers) => (None, modifiers),
        };
        elements
            .into_iter()
            .flatten()
            .map_while(Result::ok)
            .filter_map(AttributeModifier::read)
            .chain(modifiers.iter().copied())
    }
}

impl<'a> Typed<'a> for AttributeModifiers<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::AttributeModifiers.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Elements(elements)) => Some(Self {
                source: Source::Cursor(elements),
            }),
            _ => None,
        }
    }
}

impl Serialize for AttributeModifiers<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(None)?;
        for modifier in self.iter() {
            seq.serialize_element(&modifier)?;
        }
        seq.end()
    }
}

impl<'a> TypedWrite<'a> for AttributeModifiers<'a> {}

const TYPE: u8 = 0;
const ID: u8 = 1;
const AMOUNT: u8 = 2;
const OPERATION: u8 = 3;
const SLOT: u8 = 4;
const DISPLAY: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttributeModifier<'a> {
    pub attribute: Id<Attribute>,
    pub id: ResourceLocation<'a>,
    pub amount: f64,
    pub operation: ModifierOperation,
    pub slot: SlotGroup,
    pub display: ModifierDisplay<'a>,
}

impl<'a> AttributeModifier<'a> {
    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let Ok(ValueView::Entry(EntryRef::Id(attribute))) = ValueView::of(record.field(TYPE).ok()?)
        else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Name(name))) = ValueView::of(record.field(ID).ok()?) else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Double(amount))) = ValueView::of(record.field(AMOUNT).ok()?)
        else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Word(operation))) =
            ValueView::of(record.field(OPERATION).ok()?)
        else {
            return None;
        };
        Some(Self {
            attribute: Id::checked(u16::try_from(attribute).ok()?, Attribute::ALL.len())?,
            id: ResourceLocation::read(name).ok()?,
            amount,
            operation: ModifierOperation::try_from(u8::try_from(operation.id).ok()?).ok()?,
            slot: SlotGroup::read(record.field(SLOT).ok()?)?,
            display: ModifierDisplay::read(record.field(DISPLAY).ok()?)?,
        })
    }
}

impl Serialize for AttributeModifier<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("type", &self.attribute.number())?;
        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("amount", &self.amount)?;
        map.serialize_entry("operation", self.operation.as_str())?;
        map.serialize_entry("slot", self.slot.name())?;
        map.serialize_entry("display", &self.display)?;
        map.end()
    }
}

const OVERRIDE_TEXT: u8 = 0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ModifierDisplay<'a> {
    #[default]
    Default,
    Hidden,
    Override(TextTape<'a>),
}

impl<'a> ModifierDisplay<'a> {
    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Case { index, value }) = ValueView::of(value) else {
            return None;
        };
        match index {
            0 => Some(Self::Default),
            1 => Some(Self::Hidden),
            2 => {
                let Ok(ValueView::Record(record)) = ValueView::of(value) else {
                    return None;
                };
                match ValueView::of(record.field(OVERRIDE_TEXT).ok()?) {
                    Ok(ValueView::Leaf(Leaf::Text(text))) => Some(Self::Override(text)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

impl Serialize for ModifierDisplay<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Default => map.serialize_entry("type", "default")?,
            Self::Hidden => map.serialize_entry("type", "hidden")?,
            Self::Override(text) => {
                map.serialize_entry("type", "override")?;
                map.serialize_entry("value", text)?;
            }
        }
        map.end()
    }
}
