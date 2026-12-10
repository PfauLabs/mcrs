use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Elements;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeSeq;

use crate::AttributeModifier;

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
