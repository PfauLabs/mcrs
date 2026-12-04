use crate::block::BlockLookup;
use mcrs_minecraft_command::Lookup;
use mcrs_minecraft_command_argument::TimeLookup;

pub trait VanillaLookup: Lookup + BlockLookup + TimeLookup {}

impl<T: Lookup + BlockLookup + TimeLookup> VanillaLookup for T {}
