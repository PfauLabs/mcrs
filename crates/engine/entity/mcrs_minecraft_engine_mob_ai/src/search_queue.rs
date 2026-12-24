use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_pathfind::MalusTable;

use crate::sensed::Sensed;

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

#[derive(Clone, Debug)]
pub(crate) struct QueuedSearch {
    pub(crate) mob: Entity,
    pub(crate) key: EntityUuid,
    pub(crate) request: SearchRequest,
    pub(crate) length: f32,
    pub(crate) nodes: usize,
    pub(crate) malus: MalusTable,
}

impl QueuedSearch {
    pub(crate) fn new(
        mob: Entity,
        sensed: Sensed<'_>,
        request: SearchRequest,
        rules: &AiRules,
    ) -> Self {
        let length = request.length.map_or_else(
            || {
                let range = sensed.attributes.value_or_default(Attribute::FollowRange);
                (range as f32).max(SHORTEST_LENGTH)
            },
            |length| length as f32,
        );
        let costs = rules.path_costs.iter();
        Self {
            mob,
            key: sensed.key,
            request,
            length,
            nodes: (length * NODES_PER_BLOCK) as usize,
            malus: MalusTable::new(costs.map(|cost| (cost.kind, cost.malus))),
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
