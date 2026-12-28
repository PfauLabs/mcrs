use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::ParamSet;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_section::SectionSearch;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_entity::Target;
use mcrs_minecraft_item_entity::merge_box;
use mcrs_minecraft_item_entity::merge_target;
use mcrs_minecraft_item_stack::Count;
use rustc_hash::FxHashSet;

use crate::Owner;
use crate::max_count::max_count;
use crate::step_items::Stepped;

pub(crate) const ITEM_SIZE: f32 = 0.25;

#[derive(Resource, Debug, Default)]
pub(crate) struct Merged(FxHashSet<Entity>);

#[derive(Resource, Debug, Default)]
pub(crate) struct MergePairs(Vec<Pair>);

pub(crate) fn merge_items(
    mut commands: Commands,
    stepped: Res<Stepped>,
    search: SectionSearch,
    items: Query<(&EntityUuid, &Transform), (With<ItemEntity>, With<MotionId>)>,
    mut pairs: ResMut<MergePairs>,
    mut near: Local<Vec<(EntityUuid, Entity)>>,
) {
    pairs.0.clear();
    let half = f64::from(ITEM_SIZE) / 2.0;
    let size = DVec3::new(half, f64::from(ITEM_SIZE), half);
    let above = DVec3::new(half, 0.0, half);
    for (index, item) in stepped.0.iter().enumerate() {
        if !item.merges {
            continue;
        }
        let Ok((_, transform)) = items.get(item.stack) else {
            continue;
        };
        let reach = merge_box(Aabb::of_entity(transform.translation, ITEM_SIZE, ITEM_SIZE));
        near.clear();
        search.entities_of_sections_in(reach.min - size, reach.max + above, |stack| {
            if let Ok((&key, placed)) = items.get(stack)
                && reach.intersects(&Aabb::of_entity(placed.translation, ITEM_SIZE, ITEM_SIZE))
            {
                near.push((key, stack));
            }
        });
        near.sort_unstable();
        for &found in &*near {
            let Ok(other_index) = stepped
                .0
                .binary_search_by_key(&found, |other| (other.key, other.stack))
            else {
                continue;
            };
            let Some(other) = stepped.0.get(other_index) else {
                continue;
            };
            let queued_by_other = other.merges && other_index < index;
            if other_index == index || queued_by_other {
                continue;
            }
            pairs.0.push(Pair {
                first: item.stack,
                second: other.stack,
            });
        }
    }
    if !pairs.0.is_empty() {
        commands.queue(|world: &mut World| {
            if let Err(error) = world.run_system_cached(merge_pairs) {
                tracing::error!(%error, "the merge of item entities did not run");
            }
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    first: Entity,
    second: Entity,
}

fn merge_pairs(
    mut pairs: ResMut<MergePairs>,
    mut commands: Commands,
    mut items: Query<(&mut ItemEntity, Option<&Owner>), With<Dropped>>,
    mut stacks: ParamSet<(Stacks, Query<&mut Count>)>,
    mut merged: ResMut<Merged>,
) {
    merged.0.clear();
    for pair in pairs.0.drain(..) {
        if merged.0.contains(&pair.first) || merged.0.contains(&pair.second) {
            continue;
        }
        let Ok([(first, first_owner), (second, second_owner)]) =
            items.get_many([pair.first, pair.second])
        else {
            continue;
        };
        let (first, second) = (*first, *second);
        let reader = stacks.p0();
        let (Some(first_count), Some(second_count)) =
            (reader.count(pair.first), reader.count(pair.second))
        else {
            continue;
        };
        let (first_count, second_count) = (first_count.get(), second_count.get());
        let max = max_count(&reader, pair.first);
        let total = u16::from(first_count) + u16::from(second_count);
        let merges = first_owner == second_owner
            && first.can_merge(first_count, max)
            && second.can_merge(second_count, max)
            && total <= u16::from(max)
            && reader.mergeable(pair.first, pair.second);
        let Some(total) = u8::try_from(total).ok().and_then(Count::new) else {
            continue;
        };
        if !merges {
            continue;
        }
        let (target, source, absorbed) = match merge_target(first_count, second_count) {
            Target::First => (pair.first, pair.second, second),
            Target::Second => (pair.second, pair.first, first),
        };
        if let Ok(mut count) = stacks.p1().get_mut(target) {
            count.set_if_neq(total);
        }
        if let Ok((mut item, _)) = items.get_mut(target) {
            item.absorb(absorbed);
        }
        merged.0.extend([target, source]);
        commands.entity(source).despawn();
    }
}
