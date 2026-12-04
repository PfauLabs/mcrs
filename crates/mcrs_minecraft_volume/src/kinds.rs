use core::fmt::Debug;

use crate::tick_kind::TickKind;

pub trait Kinds: Copy + Eq + Debug {
    type Block: TickKind;
    type Fluid: TickKind;
}
