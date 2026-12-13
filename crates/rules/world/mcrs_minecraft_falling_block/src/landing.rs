use crate::fall::{AtLanding, Fall};
use crate::falling_block_table::{FallingBlockTable, StateFlags};
use crate::remains::{EntityDrops, Remains};
use crate::target_cell::TargetCell;
use crate::water_contact::WaterContact;
use glam::IVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Silence {
    Audible,
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    pub outcome: LandingOutcome,
    pub anvil_event: Option<LandingEvent>,
    pub silence: Silence,
}

impl Landing {
    #[must_use = "the host sends each event of a landing"]
    pub fn events(&self) -> impl Iterator<Item = LandingEvent> {
        let block_break =
            matches!(self.outcome, LandingOutcome::Break).then_some(match self.silence {
                Silence::Audible => LandingEvent::BlockBreak,
                Silence::Silent => LandingEvent::SilentBlockBreak,
            });
        block_break.into_iter().chain(self.anvil_event)
    }
}

impl Fall {
    #[must_use]
    pub fn land(
        &self,
        table: &FallingBlockTable,
        site: &LandingSite,
        entity_drops: EntityDrops,
        silence: Silence,
    ) -> Landing {
        if table.flags(site.target).contains(StateFlags::MOVING_PISTON) {
            return Landing {
                outcome: LandingOutcome::Wait,
                anvil_event: None,
                silence,
            };
        }
        let audible_anvil =
            table.flags(self.carried).contains(StateFlags::ANVIL) && silence == Silence::Audible;
        if self.at_landing == AtLanding::Break {
            return Landing {
                outcome: LandingOutcome::Break,
                anvil_event: audible_anvil.then_some(LandingEvent::AnvilDestroy),
                silence,
            };
        }
        let rests = !table.is_free(site.below) || site.water_contact == WaterContact::Wet;
        if site.replaceable == Replaceable::Replaceable && site.support == Support::Stays && rests {
            let target = table.flags(site.target);
            let placed = if target.contains(StateFlags::WATER_SOURCE) {
                table.wet(self.carried)
            } else {
                self.carried
            };
            let hardens = target.contains(StateFlags::HOLDS_WATER)
                || site.water_beside == WaterBeside::Present;
            return Landing {
                outcome: LandingOutcome::Place(Placement {
                    placed,
                    concrete: table.concrete(self.carried).filter(|_| hardens),
                }),
                anvil_event: audible_anvil.then_some(LandingEvent::AnvilLand),
                silence,
            };
        }
        let remains = Remains::of(self.item_drop, entity_drops);
        Landing {
            outcome: LandingOutcome::Item(remains),
            anvil_event: (audible_anvil && remains == Remains::Item)
                .then_some(LandingEvent::AnvilDestroy),
            silence,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LandingEvent {
    BlockBreak,
    SilentBlockBreak,
    AnvilLand,
    AnvilDestroy,
}

impl LandingEvent {
    #[must_use]
    pub fn id(self) -> i32 {
        match self {
            Self::BlockBreak => 2001,
            Self::SilentBlockBreak => 2014,
            Self::AnvilLand => 1031,
            Self::AnvilDestroy => 1029,
        }
    }
}

const WATER_SIDES: [IVec3; 5] = [IVec3::Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Replaceable {
    Replaceable,
    Occupied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Support {
    Stays,
    Fails,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaterBeside {
    Absent,
    Present,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LandingSite {
    pub target: BlockStateId,
    pub below: BlockStateId,
    pub replaceable: Replaceable,
    pub support: Support,
    pub water_contact: WaterContact,
    pub water_beside: WaterBeside,
}

impl LandingSite {
    #[must_use]
    pub fn read(
        table: &FallingBlockTable,
        definitions: &BlockDefinitions,
        state_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        cell: TargetCell,
        replaceable: impl FnOnce(BlockStateId) -> Replaceable,
    ) -> Option<Self> {
        let target = state_at(cell.pos)?;
        let below = state_at(cell.pos - IVec3::Y)?;
        let open_water = |offset: IVec3| {
            state_at(cell.pos + offset).is_some_and(|state| {
                table.holds_water(state)
                    && definitions
                        .shape(definitions.state(state).collision_shape)
                        .is_empty()
            })
        };
        let water_beside = if WATER_SIDES.into_iter().any(open_water) {
            WaterBeside::Present
        } else {
            WaterBeside::Absent
        };
        Some(Self {
            target,
            below,
            replaceable: replaceable(target),
            support: Support::Stays,
            water_contact: cell.water,
            water_beside,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandingOutcome {
    Wait,
    Break,
    Place(Placement),
    Item(Remains),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub placed: BlockStateId,
    pub concrete: Option<BlockStateId>,
}
