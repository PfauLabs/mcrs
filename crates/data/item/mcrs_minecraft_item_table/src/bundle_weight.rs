use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::StackRef;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::Prototypes;

use crate::stack_with_table::StackWithTable;

const LIMIT: u128 = i32::MAX as u128;

const REFUSED: [Item; 18] = [
    Item::Air,
    Item::ShulkerBox,
    Item::WhiteShulkerBox,
    Item::OrangeShulkerBox,
    Item::MagentaShulkerBox,
    Item::LightBlueShulkerBox,
    Item::YellowShulkerBox,
    Item::LimeShulkerBox,
    Item::PinkShulkerBox,
    Item::GrayShulkerBox,
    Item::LightGrayShulkerBox,
    Item::CyanShulkerBox,
    Item::PurpleShulkerBox,
    Item::BlueShulkerBox,
    Item::BrownShulkerBox,
    Item::GreenShulkerBox,
    Item::RedShulkerBox,
    Item::BlackShulkerBox,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BundleWeight {
    numerator: u32,
    denominator: u32,
}

impl BundleWeight {
    pub const ZERO: Self = Self {
        numerator: 0,
        denominator: 1,
    };

    #[must_use]
    pub fn new(numerator: u32, denominator: u32) -> Option<Self> {
        Self::reduced(u128::from(numerator), u128::from(denominator))
    }

    #[must_use]
    pub fn numerator(self) -> u32 {
        self.numerator
    }

    #[must_use]
    pub fn denominator(self) -> u32 {
        self.denominator
    }

    #[must_use]
    pub fn times(self, count: u32) -> Option<Self> {
        Self::reduced(
            u128::from(self.numerator) * u128::from(count),
            u128::from(self.denominator),
        )
    }

    #[must_use]
    pub fn plus(self, other: Self) -> Option<Self> {
        let (a, b) = (u128::from(self.numerator), u128::from(self.denominator));
        let (c, d) = (u128::from(other.numerator), u128::from(other.denominator));
        Self::reduced(a * d + c * b, b * d)
    }

    fn reduced(numerator: u128, denominator: u128) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        let divisor = gcd(numerator, denominator);
        let (numerator, denominator) = (numerator / divisor, denominator / divisor);
        if numerator > LIMIT || denominator > LIMIT {
            return None;
        }
        Some(Self {
            numerator: u32::try_from(numerator).ok()?,
            denominator: u32::try_from(denominator).ok()?,
        })
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[must_use]
pub fn item_weight<P: Prototypes + ?Sized>(view: &StackWithTable<'_, P>) -> Option<BundleWeight> {
    if Values::value(view, component(DataComponentType::BundleContents)).is_some() {
        return contents_weight(view)?.plus(BundleWeight::new(1, 16)?);
    }
    if has_bees(view) {
        return BundleWeight::new(1, 1);
    }
    let max: Option<MaxStackSize> = Holds::get(view);
    BundleWeight::new(1, u32::from(MaxStackSize::capacity(max)))
}

#[must_use]
pub fn fits_in_bundle<P: Prototypes + ?Sized>(view: &StackWithTable<'_, P>) -> bool {
    let kind = view.kind().0;
    !REFUSED.iter().any(|item| item.id().number() == kind) && item_weight(view).is_some()
}

#[must_use]
pub fn contents_weight<P: Prototypes + ?Sized>(
    view: &StackWithTable<'_, P>,
) -> Option<BundleWeight> {
    let mut total = BundleWeight::ZERO;
    for stack in held_stacks(view, DataComponentType::BundleContents) {
        let entry = StackWithTable::of_stored(stack, view.table())?;
        total = total.plus(item_weight(&entry)?.times(entry.count())?)?;
    }
    Some(total)
}

pub(crate) fn component(kind: DataComponentType) -> ComponentType {
    ComponentType(kind.id().number())
}

pub(crate) fn held_stacks<'v, P: Prototypes + ?Sized>(
    view: &'v StackWithTable<'_, P>,
    kind: DataComponentType,
) -> impl Iterator<Item = StackRef<'v>> + 'v {
    let elements = match Values::value(view, component(kind)).map(ValueView::of) {
        Some(Ok(ValueView::Elements(elements))) => Some(elements),
        _ => None,
    };
    elements
        .into_iter()
        .flatten()
        .filter_map(|element| stack_in(element.ok()?))
}

fn stack_in(value: ValueRef<'_>) -> Option<StackRef<'_>> {
    match ValueView::of(value).ok()? {
        ValueView::Stack(stack) => Some(stack),
        ValueView::Optional(inner) => stack_in(inner?),
        ValueView::Record(record) => record
            .fields()
            .filter_map(Result::ok)
            .find_map(|field| stack_in(field.value())),
        _ => None,
    }
}

fn has_bees<P: Prototypes + ?Sized>(view: &StackWithTable<'_, P>) -> bool {
    match Values::value(view, component(DataComponentType::Bees)).map(ValueView::of) {
        Some(Ok(ValueView::Elements(bees))) => bees.len() > 0,
        _ => false,
    }
}
