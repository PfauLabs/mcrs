use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Elements;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

const SPLIT_LINES: u8 = 0;
const HIDE_TOOLTIP: u8 = 1;
const HIDDEN_COMPONENTS: u8 = 2;

#[derive(Clone, Copy)]
pub(crate) struct TooltipDisplay<'a> {
    pub(crate) split_lines: bool,
    pub(crate) hide_tooltip: bool,
    hidden: Elements<'a>,
}

impl<'a> Typed<'a> for TooltipDisplay<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::TooltipDisplay.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Bool(split_lines))) =
            ValueView::of(record.field(SPLIT_LINES).ok()?)
        else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Bool(hide_tooltip))) =
            ValueView::of(record.field(HIDE_TOOLTIP).ok()?)
        else {
            return None;
        };
        let Ok(ValueView::Elements(hidden)) = ValueView::of(record.field(HIDDEN_COMPONENTS).ok()?)
        else {
            return None;
        };
        Some(Self {
            split_lines,
            hide_tooltip,
            hidden,
        })
    }
}

impl TooltipDisplay<'_> {
    pub(crate) fn hides(self, component: ComponentType) -> bool {
        self.hidden.map_while(Result::ok).any(|value| {
            matches!(
                ValueView::of(value),
                Ok(ValueView::Entry(EntryRef::Id(id))) if id == i32::from(component.0)
            )
        })
    }
}

#[must_use]
pub fn splits_lines(stack: &ItemStack, items: &ItemTable) -> bool {
    let view = StackWithTable::new(stack, items);
    let display: Option<TooltipDisplay<'_>> = view.get();
    display.is_none_or(|display| display.split_lines)
}
