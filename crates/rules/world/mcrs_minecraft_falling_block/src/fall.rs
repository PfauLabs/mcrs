use glam::{DVec3, IVec3};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_collision_world::{block_at, cells_on_segment, segment_hits};
use mcrs_minecraft_core::fluid_surface_height;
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

const OUTSIDE_AGE: i32 = 100;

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
    pub fn after_move(
        &self,
        age: i32,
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
        let too_old = settings
            .max_age
            .is_some_and(|max_age| i64::from(age) > i64::from(max_age.get()));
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
        let delta = end - start;
        let stop = cells_on_segment(start, end).find(|&pos| {
            let Some(state) = state_at(pos) else {
                return false;
            };
            let relative = start - pos.as_ivec3().as_dvec3();
            let data = definitions.state(state);
            definitions.shape(data.collision_shape).iter().any(|solid| {
                segment_hits(relative, delta, solid.min.as_dvec3(), solid.max.as_dvec3())
            }) || data
                .fluid
                .filter(|fluid| fluid.source)
                .is_some_and(|fluid| {
                    let same_above = state_at(pos + IVec3::Y).is_some_and(|above| {
                        definitions.state(above).fluid.is_some()
                            && table.holds_water(above) == table.holds_water(state)
                    });
                    let top = f64::from(fluid_surface_height(fluid.level, same_above));
                    segment_hits(relative, delta, DVec3::ZERO, DVec3::new(1.0, top, 1.0))
                })
        });
        match stop {
            Some(pos) if state_at(pos).is_some_and(|state| table.holds_water(state)) => {
                TargetCell {
                    pos,
                    water: WaterContact::Wet,
                }
            }
            _ => in_cell,
        }
    }
}
