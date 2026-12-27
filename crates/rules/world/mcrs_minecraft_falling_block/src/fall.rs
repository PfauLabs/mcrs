use glam::{DVec3, IVec3};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_collision_world::block_at;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::after_move::{AfterMove, Ground, Settings, WorldHeight};
use crate::falling_block_table::{FallingBlockTable, StateFlags};
use crate::landing::{
    Landing, LandingEvent, LandingOutcome, LandingSite, Placement, Replaceable, Silence, Support,
    WaterBeside,
};
use crate::remains::{EntityDrops, ItemDrop, Remains};
use crate::target_cell::TargetCell;
use crate::water_contact::{WaterContact, WaterSweep};

const OUTSIDE_AGE: u32 = 100;
const SAMPLES_PER_BLOCK: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fall {
    pub carried: BlockStateId,
    pub item_drop: ItemDrop,
    pub at_landing: AtLanding,
    pub start: IVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AtLanding {
    Settle,
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickStart {
    Remove,
    Move,
}

impl Fall {
    #[must_use]
    pub fn begin_tick(&self) -> TickStart {
        if self.carried == BlockStateId::AIR {
            TickStart::Remove
        } else {
            TickStart::Move
        }
    }

    #[must_use]
    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "the landing check reads the ground and the water contact, the time limits read the age and the heights, and each value comes from another component"
        )
    )]
    pub fn after_move(
        &self,
        age: u32,
        settings: Settings,
        ground: Ground,
        water: WaterContact,
        cell_y: i32,
        height: WorldHeight,
        entity_drops: EntityDrops,
    ) -> AfterMove {
        if ground == Ground::OnGround || water == WaterContact::Wet {
            return AfterMove::Land;
        }
        let too_old = settings.max_age.is_some_and(|max_age| age > max_age.get());
        if too_old || (height.is_outside(cell_y) && age > OUTSIDE_AGE) {
            AfterMove::Expire(Remains::of(self.item_drop, entity_drops))
        } else {
            AfterMove::Fall
        }
    }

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
                    replaced: site.target,
                    placed,
                    concrete: table.concrete(self.carried).filter(|_| hardens),
                }),
                anvil_event: audible_anvil.then_some(LandingEvent::AnvilLand),
                silence,
            };
        }
        self.break_into_item(table, entity_drops, silence)
    }

    #[must_use]
    pub fn break_into_item(
        &self,
        table: &FallingBlockTable,
        entity_drops: EntityDrops,
        silence: Silence,
    ) -> Landing {
        let remains = Remains::of(self.item_drop, entity_drops);
        let audible_anvil =
            table.flags(self.carried).contains(StateFlags::ANVIL) && silence == Silence::Audible;
        Landing {
            outcome: LandingOutcome::Item(remains),
            anvil_event: (audible_anvil && remains == Remains::Item)
                .then_some(LandingEvent::AnvilDestroy),
            silence,
        }
    }

    #[must_use]
    pub fn target_cell(
        &self,
        table: &FallingBlockTable,
        definitions: &BlockDefinitions,
        state_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        start: DVec3,
        end: DVec3,
        velocity: DVec3,
    ) -> TargetCell {
        let cell = block_at(end);
        if !table.is_concrete_powder(self.carried) {
            return TargetCell {
                pos: cell,
                water: WaterContact::Dry,
            };
        }
        let water = if state_at(cell).is_some_and(|state| table.holds_water(state)) {
            WaterContact::Wet
        } else {
            WaterContact::Dry
        };
        let in_cell = TargetCell { pos: cell, water };
        if WaterSweep::of(velocity) == WaterSweep::Cell {
            return in_cell;
        }
        let samples = (start.distance(end) * SAMPLES_PER_BLOCK).ceil().max(1.0) as u32;
        let mut last = None;
        for sample in 0..=samples {
            let pos = block_at(start.lerp(end, f64::from(sample) / f64::from(samples)));
            if last == Some(pos) {
                continue;
            }
            last = Some(pos);
            let Some(state) = state_at(pos) else {
                continue;
            };
            if definitions
                .state(state)
                .fluid
                .is_some_and(|fluid| fluid.source)
            {
                return if table.holds_water(state) {
                    TargetCell {
                        pos,
                        water: WaterContact::Wet,
                    }
                } else {
                    in_cell
                };
            }
        }
        in_cell
    }
}
