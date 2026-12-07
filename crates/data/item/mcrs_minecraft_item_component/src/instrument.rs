use crate::InlineInstrument;
use crate::RegistryValue;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Instrument(pub RegistryValue<InstrumentId, InlineInstrument>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstrumentId(pub u16);

impl EntityForm for Instrument {}
