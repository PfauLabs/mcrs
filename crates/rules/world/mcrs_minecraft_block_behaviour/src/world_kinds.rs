use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::Kinds;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldKinds;

impl Kinds for WorldKinds {
    type Block = Id<Block>;
    type Fluid = Id<Fluid>;
}
