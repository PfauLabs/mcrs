use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

#[derive(Clone, Copy)]
pub(crate) struct AttackRange {
    pub(crate) min_reach: f32,
    pub(crate) max_reach: f32,
    pub(crate) min_creative_reach: f32,
    pub(crate) max_creative_reach: f32,
    pub(crate) hitbox_margin: f32,
}

impl<'a> Typed<'a> for AttackRange {
    const TYPE: ComponentType = ComponentType(DataComponentType::AttackRange.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let ValueView::Record(record) = ValueView::of(value).ok()? else {
            return None;
        };
        let float = |index| match ValueView::of(record.field(index).ok()?) {
            Ok(ValueView::Leaf(Leaf::Float(float))) => Some(float),
            _ => None,
        };
        Some(Self {
            min_reach: float(0)?,
            max_reach: float(1)?,
            min_creative_reach: float(2)?,
            max_creative_reach: float(3)?,
            hitbox_margin: float(4)?,
        })
    }
}
