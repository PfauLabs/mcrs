use crate::InlineInstrument;
use crate::RegistryValue;

#[derive(Clone, Debug, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Instrument(pub RegistryValue<InstrumentId, InlineInstrument>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstrumentId(pub u16);
