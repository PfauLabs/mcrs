use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Record;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

const FLOATS: u8 = 0;
const FLAGS: u8 = 1;
const STRINGS: u8 = 2;
const COLORS: u8 = 3;

#[derive(Clone, Copy)]
pub(crate) struct CustomModelData<'a>(Record<'a>);

impl<'a> Typed<'a> for CustomModelData<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::CustomModelData.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Record(record)) => Some(Self(record)),
            _ => None,
        }
    }
}

impl<'a> CustomModelData<'a> {
    fn leaf(&self, field: u8, index: u32) -> Option<Leaf<'a>> {
        let ValueView::Elements(mut elements) = ValueView::of(self.0.field(field).ok()?).ok()?
        else {
            return None;
        };
        let element = elements.nth(usize::try_from(index).ok()?)?.ok()?;
        match ValueView::of(element) {
            Ok(ValueView::Leaf(leaf)) => Some(leaf),
            _ => None,
        }
    }

    pub(crate) fn flag(&self, index: u32) -> Option<bool> {
        match self.leaf(FLAGS, index)? {
            Leaf::Bool(flag) => Some(flag),
            _ => None,
        }
    }

    pub(crate) fn float(&self, index: u32) -> Option<f32> {
        match self.leaf(FLOATS, index)? {
            Leaf::Float(float) => Some(float),
            _ => None,
        }
    }

    pub(crate) fn string(&self, index: u32) -> Option<&'a str> {
        match self.leaf(STRINGS, index)? {
            Leaf::String(string) => Some(string),
            _ => None,
        }
    }

    pub(crate) fn color(&self, index: u32) -> Option<i32> {
        match self.leaf(COLORS, index)? {
            Leaf::Int(color) => Some(color),
            _ => None,
        }
    }
}
