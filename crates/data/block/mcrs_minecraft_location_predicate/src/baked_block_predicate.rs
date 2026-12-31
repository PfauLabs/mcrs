use core::borrow::Borrow;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block::block_schema::{BlockProperty, PropertyValue};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::state_properties::{StatePropertiesPredicate, ValueMatcher};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::{
    BLOCK_PREDICATE_BLOCKS, BLOCK_PREDICATE_COMPONENTS, BLOCK_PREDICATE_NBT,
    BLOCK_PREDICATE_PREDICATES, BLOCK_PREDICATE_ROOT, BLOCK_PREDICATE_STATE, SHAPES,
};
use mcrs_minecraft_item_shape::{
    EntryKey, EntrySet, Leaf, NameIds, ShapeError, Typed, ValueRef, ValueView,
};
use mcrs_minecraft_item_shape_codec::BlockPredicateFile;
use mcrs_minecraft_nbt::{CompoundRef, NbtCompound};
use mcrs_minecraft_registries::{IdSet, Registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::Decode;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::location_issue::LocationIssue;
use crate::location_view::LocationView;

const EXACT_CASE: u32 = 1;
const RANGED_CASE: u32 = 0;
const RANGE_MIN: u8 = 0;
const RANGE_MAX: u8 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct BakedBlockPredicate {
    states: Option<StateMask>,
    nbt: Option<NbtCompound>,
    components: ComponentTest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComponentTest {
    Absent,
    Unmatched,
}

impl BakedBlockPredicate {
    pub fn read<L: NameIds>(
        file: &BlockPredicateFile,
        names: &L,
        registries: &Registries,
        definitions: &BlockDefinitions,
    ) -> Result<Self, LocationIssue> {
        let bytes = file
            .bytes(names)
            .map_err(|error| LocationIssue::UnreadableBlockPredicate(Some(error.to_string())))?;
        let value = ValueRef::at_root(&SHAPES, BLOCK_PREDICATE_ROOT, &bytes)
            .ok_or(LocationIssue::UnreadableBlockPredicate(None))?;
        Self::bake(value, registries, definitions)
    }

    fn bake(
        value: ValueRef<'_>,
        registries: &Registries,
        definitions: &BlockDefinitions,
    ) -> Result<Self, LocationIssue> {
        let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
            return Err(LocationIssue::UnreadableBlockPredicate(None));
        };
        let field = |index: u8| record.field(index).map_err(unreadable);
        let blocks = present(field(BLOCK_PREDICATE_BLOCKS)?)
            .map_err(unreadable)?
            .map(|set| block_set(set, registries, definitions))
            .transpose()?;
        let state = present(field(BLOCK_PREDICATE_STATE)?)
            .map_err(unreadable)?
            .map(state_properties)
            .transpose()
            .map_err(unreadable)?;
        let nbt = present(field(BLOCK_PREDICATE_NBT)?)
            .map_err(unreadable)?
            .map(compound)
            .transpose()
            .map_err(unreadable)?;
        let components = if is_empty(field(BLOCK_PREDICATE_COMPONENTS)?).map_err(unreadable)?
            && is_empty(field(BLOCK_PREDICATE_PREDICATES)?).map_err(unreadable)?
        {
            ComponentTest::Absent
        } else {
            ComponentTest::Unmatched
        };
        let state = state.as_ref().filter(|state| !state.is_any());
        let states = match (&blocks, state) {
            (None, None) => None,
            (blocks, state) => {
                let blocks: Vec<&BlockEntry> = match blocks {
                    Some(set) => set
                        .members(registries.tags())
                        .ok_or(LocationIssue::UnloadedBlockTags)?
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
                Some(StateMask::from(bits))
            }
        };
        Ok(BakedBlockPredicate {
            states,
            nbt,
            components,
        })
    }

    #[must_use]
    pub fn reads_block_entity(&self) -> bool {
        self.nbt.is_some() || self.components == ComponentTest::Unmatched
    }

    #[must_use]
    pub(crate) fn matches<W: LocationView>(
        &self,
        world: &W,
        pos: BlockPos,
        data: &mut NbtCompound,
    ) -> bool {
        if !world.is_loaded(pos) {
            return false;
        }
        let block_entity = match self.nbt {
            Some(_) => {
                data.clear();
                world.block_entity_data(pos, data).then(|| data.view())
            }
            None => None,
        };
        self.matches_state(world.block_state(pos), block_entity)
    }

    #[must_use]
    pub fn matches_state(
        &self,
        state: Option<BlockStateId>,
        block_entity: Option<CompoundRef<'_>>,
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

#[derive(Clone, Copy)]
pub struct CanBreak<'a>(pub ValueRef<'a>);

impl<'a> Typed<'a> for CanBreak<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::CanBreak.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        Some(Self(value))
    }
}

#[derive(Clone, Copy)]
pub struct CanPlaceOn<'a>(pub ValueRef<'a>);

impl<'a> Typed<'a> for CanPlaceOn<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::CanPlaceOn.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        Some(Self(value))
    }
}

pub fn bake_held_predicates<'a>(
    value: ValueRef<'a>,
    registries: &'a Registries,
    definitions: &'a BlockDefinitions,
) -> impl Iterator<Item = BakedBlockPredicate> + 'a {
    let elements = match ValueView::of(value) {
        Ok(ValueView::Elements(elements)) => Some(elements),
        _ => None,
    };
    elements.into_iter().flatten().filter_map(move |element| {
        let baked = BakedBlockPredicate::bake(element.ok()?, registries, definitions).ok()?;
        Some(BakedBlockPredicate {
            components: ComponentTest::Absent,
            ..baked
        })
    })
}

#[must_use]
pub fn any_predicate_matches(
    predicates: impl IntoIterator<Item = impl Borrow<BakedBlockPredicate>>,
    state: BlockStateId,
    block_entity: impl FnOnce() -> Option<NbtCompound>,
) -> bool {
    let mut read = Some(block_entity);
    let mut data = None;
    predicates.into_iter().any(|predicate| {
        let predicate = predicate.borrow();
        if predicate.reads_block_entity()
            && let Some(read) = read.take()
        {
            data = read();
        }
        predicate.matches_state(Some(state), data.as_ref().map(NbtCompound::view))
    })
}

fn present(value: ValueRef<'_>) -> Result<Option<ValueRef<'_>>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Optional(inner) => Ok(inner),
        _ => Err(ShapeError::Malformed),
    }
}

fn is_empty(value: ValueRef<'_>) -> Result<bool, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Entries(mut entries) => Ok(entries.next().is_none()),
        _ => Err(ShapeError::Malformed),
    }
}

fn unreadable(error: ShapeError) -> LocationIssue {
    LocationIssue::UnreadableBlockPredicate(Some(error.to_string()))
}

fn block_set(
    value: ValueRef<'_>,
    registries: &Registries,
    definitions: &BlockDefinitions,
) -> Result<IdSet<Block>, LocationIssue> {
    match ValueView::of(value).map_err(unreadable)? {
        ValueView::EntrySet(EntrySet::Tag(number)) => {
            let tags = registries
                .tags::<Block>()
                .ok_or(LocationIssue::UnloadedBlockTags)?;
            tags.iter()
                .find_map(|(tag, _)| (i32::try_from(tag.index()) == Ok(number)).then_some(tag))
                .map(IdSet::Tag)
                .ok_or(LocationIssue::UnreadableBlockPredicate(None))
        }
        ValueView::EntrySet(EntrySet::Ids(ids)) => {
            let count = definitions.blocks().len();
            let mut list = Vec::new();
            for id in ids {
                let id = id
                    .ok()
                    .and_then(|id| u16::try_from(id).ok())
                    .and_then(|id| Id::checked(id, count))
                    .ok_or(LocationIssue::UnreadableBlockPredicate(None))?;
                list.push(id);
            }
            Ok(IdSet::List(list.into()))
        }
        _ => Err(LocationIssue::UnreadableBlockPredicate(None)),
    }
}

fn state_properties(value: ValueRef<'_>) -> Result<StatePropertiesPredicate, ShapeError> {
    let ValueView::Entries(entries) = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    let mut properties = Vec::new();
    for entry in entries {
        let (EntryKey::Value(name), matcher) = entry? else {
            return Err(ShapeError::Malformed);
        };
        let ValueView::Leaf(Leaf::String(name)) = ValueView::of(name)? else {
            return Err(ShapeError::Malformed);
        };
        properties.push((name.to_owned(), value_matcher(matcher)?));
    }
    Ok(StatePropertiesPredicate(properties))
}

fn value_matcher(value: ValueRef<'_>) -> Result<ValueMatcher, ShapeError> {
    let ValueView::Case { index, value } = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    match (index, ValueView::of(value)?) {
        (EXACT_CASE, ValueView::Leaf(Leaf::String(text))) => {
            Ok(ValueMatcher::Exact(text.to_owned()))
        }
        (RANGED_CASE, ValueView::Record(record)) => Ok(ValueMatcher::Ranged {
            min: bound(record.field(RANGE_MIN)?)?,
            max: bound(record.field(RANGE_MAX)?)?,
        }),
        _ => Err(ShapeError::Malformed),
    }
}

fn bound(value: ValueRef<'_>) -> Result<Option<String>, ShapeError> {
    let Some(value) = present(value)? else {
        return Ok(None);
    };
    match ValueView::of(value)? {
        ValueView::Leaf(Leaf::String(text)) => Ok(Some(text.to_owned())),
        _ => Err(ShapeError::Malformed),
    }
}

fn compound(value: ValueRef<'_>) -> Result<NbtCompound, ShapeError> {
    let ValueView::Nbt(mut bytes) = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    NbtCompound::decode(&mut bytes).map_err(|_| ShapeError::Malformed)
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
