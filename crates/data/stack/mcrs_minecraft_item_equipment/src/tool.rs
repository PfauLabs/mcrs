use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

const DAMAGE_PER_BLOCK: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Tool {
    damage_per_block: i32,
}

impl Tool {
    #[must_use]
    pub const fn damage_per_block(self) -> i32 {
        self.damage_per_block
    }
}

impl<'a> Typed<'a> for Tool {
    const TYPE: ComponentType = ComponentType(DataComponentType::Tool.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Int(damage_per_block))) =
            ValueView::of(record.field(DAMAGE_PER_BLOCK).ok()?)
        else {
            return None;
        };
        Some(Self { damage_per_block })
    }
}
