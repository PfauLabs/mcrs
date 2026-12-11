use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeMap;

use crate::ModifierDisplay;
use crate::SlotGroup;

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
    pub(crate) fn read(value: ValueRef<'a>) -> Option<Self> {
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
