use fixedbitset::FixedBitSet;
use mcrs_minecraft_item_shape::{Bounds, EntrySet, Leaf, ShapeError, ValueRef, ValueView};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;

use crate::predicate_issue::PredicateIssue;

const UNREADABLE: PredicateIssue = PredicateIssue::UnreadableItemPredicate(None);

pub(crate) fn present(value: ValueRef<'_>) -> Result<Option<ValueRef<'_>>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Optional(inner) => Ok(inner),
        _ => Err(ShapeError::Malformed),
    }
}

pub(crate) fn int_bounds(value: ValueRef<'_>) -> Result<MinMaxBounds<i32>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Leaf(Leaf::Bounds(Bounds::Int { min, max })) => Ok(MinMaxBounds { min, max }),
        _ => Err(ShapeError::Malformed),
    }
}

pub(crate) fn double_bounds(value: ValueRef<'_>) -> Result<MinMaxBounds<f64>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Leaf(Leaf::Bounds(Bounds::Double { min, max })) => Ok(MinMaxBounds { min, max }),
        _ => Err(ShapeError::Malformed),
    }
}

pub(crate) fn id_bits<R: Registered>(
    value: ValueRef<'_>,
    registries: &Registries,
    unloaded: PredicateIssue,
) -> Result<FixedBitSet, PredicateIssue> {
    match ValueView::of(value).map_err(unreadable)? {
        ValueView::EntrySet(EntrySet::Tag(number)) => {
            let tags = registries.tags::<R>().ok_or(unloaded)?;
            let Some(tag) = tags
                .iter()
                .find_map(|(tag, _)| (i32::try_from(tag.index()) == Ok(number)).then_some(tag))
            else {
                return Ok(FixedBitSet::new());
            };
            Ok(tags
                .members(tag)
                .map(mcrs_minecraft_resource_id::Id::index)
                .collect())
        }
        ValueView::EntrySet(EntrySet::Ids(ids)) => ids
            .map(|id| {
                id.ok()
                    .and_then(|id| usize::try_from(id).ok())
                    .ok_or(UNREADABLE)
            })
            .collect(),
        _ => Err(UNREADABLE),
    }
}

pub(crate) fn unreadable(error: ShapeError) -> PredicateIssue {
    PredicateIssue::UnreadableItemPredicate(Some(error.to_string()))
}
