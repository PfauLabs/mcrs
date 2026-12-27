use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_mob_view::PathOrder;

use crate::walker::WalkerFacts;

const SHORTEST_LENGTH: f32 = 16.0;
const NODES_PER_BLOCK: f32 = 16.0;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathBudget {
    pub nodes_per_tick: usize,
}

impl Default for PathBudget {
    fn default() -> Self {
        Self {
            nodes_per_tick: 16_384,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct QueuedSearch {
    pub(crate) mob: Entity,
    pub(crate) key: EntityUuid,
    pub(crate) request: SearchRequest,
    pub(crate) reach: u32,
    pub(crate) length: f32,
    pub(crate) nodes: usize,
}

impl QueuedSearch {
    pub(crate) fn new(
        mob: Entity,
        walker: &WalkerFacts<'_>,
        request: SearchRequest,
        order: &PathOrder,
    ) -> Self {
        let length = order.length.map_or_else(
            || (walker.follow_range as f32).max(SHORTEST_LENGTH),
            |length| {
                let range = Attribute::FollowRange.definition().range;
                range.clamp(f64::from(length)) as f32
            },
        );
        Self {
            mob,
            key: walker.key,
            request,
            reach: order.reach,
            length,
            nodes: (length * NODES_PER_BLOCK) as usize,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct SearchQueue(pub(crate) Vec<QueuedSearch>);

impl SearchQueue {
    pub(crate) fn sort_and_count_granted(&mut self, budget: PathBudget) -> usize {
        self.0
            .sort_unstable_by_key(|search| (search.request.since, search.key));
        let mut left = budget.nodes_per_tick;
        self.0
            .iter()
            .enumerate()
            .take_while(|(index, search)| {
                let rest = left.checked_sub(search.nodes);
                left = rest.unwrap_or(0);
                rest.is_some() || *index == 0
            })
            .count()
    }
}

pub(crate) fn searches_wait(queue: Res<SearchQueue>) -> bool {
    !queue.0.is_empty()
}
