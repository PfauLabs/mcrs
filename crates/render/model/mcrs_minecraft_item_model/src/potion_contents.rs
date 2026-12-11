use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Record;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

const POTION: u8 = 0;
const CUSTOM_COLOR: u8 = 1;
const CUSTOM_EFFECTS: u8 = 2;
const EFFECT: u8 = 0;
const AMPLIFIER: u8 = 1;
const SHOW_PARTICLES: u8 = 4;

#[derive(Clone, Copy)]
pub(crate) struct PotionContents<'a>(Record<'a>);

#[derive(Clone, Copy)]
pub(crate) struct CustomEffect {
    pub(crate) effect: u16,
    pub(crate) amplifier: u8,
    pub(crate) show_particles: bool,
}

impl<'a> Typed<'a> for PotionContents<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::PotionContents.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Record(record)) => Some(Self(record)),
            _ => None,
        }
    }
}

fn present(value: ValueRef<'_>) -> Option<ValueView<'_>> {
    match ValueView::of(value) {
        Ok(ValueView::Optional(Some(inner))) => ValueView::of(inner).ok(),
        _ => None,
    }
}

fn entry(view: ValueView<'_>) -> Option<u16> {
    match view {
        ValueView::Entry(EntryRef::Id(id)) => u16::try_from(id).ok(),
        _ => None,
    }
}

impl<'a> PotionContents<'a> {
    pub(crate) fn potion(&self) -> Option<u16> {
        entry(present(self.0.field(POTION).ok()?)?)
    }

    pub(crate) fn custom_color(&self) -> Option<i32> {
        match present(self.0.field(CUSTOM_COLOR).ok()?)? {
            ValueView::Leaf(Leaf::Int(color)) => Some(color),
            _ => None,
        }
    }

    pub(crate) fn custom_effects(&self) -> impl Iterator<Item = CustomEffect> + use<'a> {
        let elements = match self
            .0
            .field(CUSTOM_EFFECTS)
            .ok()
            .and_then(|value| ValueView::of(value).ok())
        {
            Some(ValueView::Elements(elements)) => Some(elements),
            _ => None,
        };
        elements
            .into_iter()
            .flatten()
            .filter_map(|element| custom_effect(element.ok()?))
    }
}

fn custom_effect(value: ValueRef<'_>) -> Option<CustomEffect> {
    let ValueView::Record(record) = ValueView::of(value).ok()? else {
        return None;
    };
    let field = |index| ValueView::of(record.field(index).ok()?).ok();
    let (ValueView::Entry(effect), ValueView::Leaf(Leaf::Byte(amplifier))) =
        (field(EFFECT)?, field(AMPLIFIER)?)
    else {
        return None;
    };
    let ValueView::Leaf(Leaf::Bool(show_particles)) = field(SHOW_PARTICLES)? else {
        return None;
    };
    Some(CustomEffect {
        effect: entry(ValueView::Entry(effect))?,
        amplifier,
        show_particles,
    })
}
