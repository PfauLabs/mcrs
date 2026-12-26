use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::definition::FluidState;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_predicate::state_properties::StatePropertiesPredicate;
use mcrs_minecraft_registries::{Named, Refs, Registries, Resolve, Resolved};
use mcrs_voxel::BlockPos;
use serde::{Deserialize, Deserializer, Serialize};

use crate::location_issue::LocationIssue;
use crate::location_view::LocationView;

#[derive(Clone, Debug, PartialEq, Resolve, Serialize)]
#[serde(bound(serialize = "M::Set<Fluid>: Serialize"))]
pub struct FluidPredicate<M: Refs = Resolved> {
    #[serde(skip_serializing_if = "Option::is_none")]
    fluids: Option<M::Set<Fluid>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<StatePropertiesPredicate>,
}

impl<'de> Deserialize<'de> for FluidPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            fluids: Option<<Named as Refs>::Set<Fluid>>,
            #[serde(default)]
            state: Option<StatePropertiesPredicate>,
        }

        let Repr { fluids, state } = Repr::deserialize(d)?;
        Ok(FluidPredicate { fluids, state })
    }
}

impl FluidPredicate {
    pub(crate) fn bake(
        &self,
        registries: &Registries,
    ) -> Result<BakedFluidPredicate, LocationIssue> {
        let fluids = self
            .fluids
            .as_ref()
            .map(|set| {
                set.members(registries.tags())
                    .map(|ids| ids.iter().map(|id| id.index()).collect())
                    .ok_or(LocationIssue::UnloadedFluidTags)
            })
            .transpose()?;
        let states = self
            .state
            .as_ref()
            .filter(|state| !state.is_any())
            .map(|state| {
                FluidStates::from_test(|level, source| {
                    state.matches_fluid(Some(&FluidState {
                        fluid: Fluid::Water.id(),
                        level,
                        source,
                    }))
                })
            });
        Ok(BakedFluidPredicate { fluids, states })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedFluidPredicate {
    fluids: Option<FixedBitSet>,
    states: Option<FluidStates>,
}

impl BakedFluidPredicate {
    #[must_use]
    pub(crate) fn matches<W: LocationView>(&self, world: &W, pos: BlockPos) -> bool {
        if !world.is_loaded(pos) {
            return false;
        }
        let Some(fluid) = world.fluid_state(pos) else {
            return false;
        };
        self.fluids
            .as_ref()
            .is_none_or(|fluids| fluids.contains(fluid.fluid.index()))
            && self.states.is_none_or(|states| states.contains(&fluid))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FluidStates(u16);

impl FluidStates {
    pub(crate) fn from_test(test: impl Fn(u8, bool) -> bool) -> Self {
        let mut bits = 0;
        for level in FluidState::LEVELS {
            for source in [false, true] {
                if let Some(bit) = Self::bit(level, source)
                    && test(level, source)
                {
                    bits |= bit;
                }
            }
        }
        FluidStates(bits)
    }

    fn contains(self, state: &FluidState) -> bool {
        state.fluid != Fluid::Empty.id()
            && Self::bit(state.level, state.source).is_some_and(|bit| self.0 & bit != 0)
    }

    fn bit(level: u8, source: bool) -> Option<u16> {
        if !FluidState::LEVELS.contains(&level) {
            return None;
        }
        let index = (level - 1) * 2 + u8::from(source);
        Some(1 << index)
    }
}
