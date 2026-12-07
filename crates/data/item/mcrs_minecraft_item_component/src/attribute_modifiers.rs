use alloc::borrow::Cow;

use crate::AttributeModifier;
use crate::Neutral;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct AttributeModifiers {
    pub modifiers: Cow<'static, [AttributeModifier]>,
}

impl Neutral for AttributeModifiers {
    const NEUTRAL: &'static Self = &Self {
        modifiers: Cow::Borrowed(&[]),
    };
}

impl EntityForm for AttributeModifiers {
    const NEUTRAL: Option<&'static Self> = Some(<Self as Neutral>::NEUTRAL);

    fn borrow_static(&'static self) -> Self {
        Self {
            modifiers: Cow::Borrowed(&self.modifiers),
        }
    }
}
