use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::EntrySet;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

use crate::EquippableSlot;

const SLOT: u8 = 0;
const ALLOWED_ENTITIES: u8 = 4;

#[derive(Clone, Copy, Debug)]
pub struct Equippable<'a> {
    pub slot: EquippableSlot,
    pub allowed_entities: Option<EntrySet<'a>>,
}

impl<'a> Typed<'a> for Equippable<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Equippable.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let slot = EquippableSlot::read(record.field(SLOT).ok()?)?;
        let allowed_entities = match ValueView::of(record.field(ALLOWED_ENTITIES).ok()?) {
            Ok(ValueView::Optional(None)) => None,
            Ok(ValueView::Optional(Some(set))) => match ValueView::of(set) {
                Ok(ValueView::EntrySet(set)) => Some(set),
                _ => return None,
            },
            _ => return None,
        };
        Some(Self {
            slot,
            allowed_entities,
        })
    }
}
