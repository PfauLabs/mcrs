use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::definition::schema::{BlockProperty, PropertyValue};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry};
use mcrs_minecraft_block_predicate::state_properties::{StatePropertiesPredicate, ValueMatcher};
use mcrs_minecraft_item::component::predicate::BlockPredicate;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::Registries;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::id_bits::members;
use crate::location_view::LocationView;
use crate::predicate_issue::PredicateIssue;
use crate::predicate_scratch::PredicateScratch;

#[derive(Clone, Debug, PartialEq)]
pub struct BakedBlockPredicate {
    states: Option<FixedBitSet>,
    nbt: Option<NbtCompound>,
    components: ComponentTest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComponentTest {
    Absent,
    Unmatched,
}

impl BakedBlockPredicate {
    pub fn bake(
        predicate: &BlockPredicate,
        registries: &Registries,
        definitions: &BlockDefinitions,
    ) -> Result<Self, PredicateIssue> {
        let state = predicate.state.as_ref().filter(|state| !state.is_any());
        let states = match (&predicate.blocks, state) {
            (None, None) => None,
            (blocks, state) => {
                let blocks: Vec<&BlockEntry> = match blocks {
                    Some(set) => members(set, registries, PredicateIssue::UnloadedBlockTags)?
                        .into_iter()
                        .filter_map(|block| definitions.entry(block))
                        .collect(),
                    None => definitions.blocks().iter().collect(),
                };
                let mut bits = FixedBitSet::with_capacity(definitions.state_count());
                for block in blocks {
                    let passing = (0..block.state_count)
                        .filter_map(|offset| block.state_at(offset))
                        .filter(|&id| state.is_none_or(|state| passes(state, block, id)));
                    bits.extend(passing.map(mcrs_voxel::BlockStateId::index));
                }
                Some(bits)
            }
        };
        let components = if predicate.matchers.is_empty() {
            ComponentTest::Absent
        } else {
            ComponentTest::Unmatched
        };
        Ok(BakedBlockPredicate {
            states,
            nbt: predicate.nbt.as_ref().map(|nbt| nbt.0.clone()),
            components,
        })
    }

    #[must_use]
    pub(crate) fn matches<W: LocationView>(
        &self,
        world: &W,
        pos: BlockPos,
        scratch: &mut PredicateScratch,
    ) -> bool {
        if !world.is_loaded(pos) {
            return false;
        }
        let data = &mut scratch.block_entity;
        let block_entity = match self.nbt {
            Some(_) => {
                data.child_tags.clear();
                world.block_entity_data(pos, data).then_some(&*data)
            }
            None => None,
        };
        self.matches_state(world.block_state(pos), block_entity)
    }

    #[must_use]
    pub fn matches_state(
        &self,
        state: Option<BlockStateId>,
        block_entity: Option<&NbtCompound>,
    ) -> bool {
        if let Some(states) = &self.states
            && !state.is_some_and(|state| states.contains(state.index()))
        {
            return false;
        }
        if let Some(nbt) = &self.nbt
            && !block_entity.is_some_and(|data| nbt.matches(data))
        {
            return false;
        }
        match self.components {
            ComponentTest::Absent => true,
            ComponentTest::Unmatched => false,
        }
    }
}

const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const DIRECTION_PROPERTIES: [&str; 2] = ["facing", "vertical_direction"];

fn passes(predicate: &StatePropertiesPredicate, block: &BlockEntry, state: BlockStateId) -> bool {
    predicate.0.iter().all(|(name, matcher)| {
        let Some(property) = block
            .properties
            .0
            .iter()
            .find(|property| *property.name == **name)
        else {
            return false;
        };
        let Some(value) = block.value_of(state, name) else {
            return false;
        };
        match matcher {
            ValueMatcher::Exact(text) => value.renders_to(text),
            ValueMatcher::Ranged { min, max } => {
                let Some(rank) = rank(property, value) else {
                    return false;
                };
                let limit = |text: &Option<String>| match text {
                    None => Some(None),
                    Some(text) => named_rank(property, text).map(Some),
                };
                let (Some(min), Some(max)) = (limit(min), limit(max)) else {
                    return false;
                };
                min.is_none_or(|min| min <= rank) && max.is_none_or(|max| rank <= max)
            }
        }
    })
}

fn named_rank(property: &BlockProperty, text: &str) -> Option<i64> {
    let value = property
        .values
        .iter()
        .find(|value| value.renders_to(text))?;
    rank(property, value)
}

fn rank(property: &BlockProperty, value: &PropertyValue) -> Option<i64> {
    match value {
        PropertyValue::Int(number) => Some(i64::from(*number)),
        PropertyValue::Bool(flag) => Some(i64::from(*flag)),
        PropertyValue::Str(name) => {
            let order = if DIRECTION_PROPERTIES.contains(&&*property.name) {
                DIRECTIONS
                    .iter()
                    .position(|direction| **name == **direction)
            } else {
                property.values.iter().position(|listed| listed == value)
            };
            order.and_then(|place| i64::try_from(place).ok())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_of_directions_with_another_name_keeps_its_listed_order_pred_blk_009() {
        let value = |name: &str| PropertyValue::Str(name.into());
        let property = BlockProperty {
            name: "direction".into(),
            values: vec![value("east"), value("west")],
        };
        assert!(
            rank(&property, &value("east")) < rank(&property, &value("west")),
            "the listed order puts east first"
        );
    }
}
