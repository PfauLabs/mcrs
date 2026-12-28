use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::prelude::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_path::Path;

use crate::MobBlocks;
use crate::PathBudget;
use crate::navigate_mobs::TargetParts;
use crate::path_targets::PathTargets;
use crate::search_paths::SearchBuffers;
use crate::search_paths::SearchPass;
use crate::search_paths::Tracing;
use crate::search_paths::fighter_health;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::walker::Senses;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(AskedAt)]
pub struct PathQuery {
    pub mob: Entity,
    pub order: PathOrder,
}

#[derive(Component, Clone, Debug, PartialEq)]
pub struct PathAnswer(pub Result<Path, PathFailure>);

#[derive(Component, Default)]
pub(crate) struct AskedAt(Option<u64>);

pub(crate) type Unanswered = (With<PathQuery>, Without<PathAnswer>);

pub(crate) struct DueQuery {
    since: u64,
    mob: Option<EntityUuid>,
    query: Entity,
    search: Result<QueuedSearch, PathFailure>,
}

pub(crate) fn answer_path_queries(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<Baked<Tables>>,
    budget: Res<PathBudget>,
    difficulty: Res<WorldDifficulty>,
    targets: TargetParts,
    walks: Res<SearchQueue>,
    mut queries: Query<(Entity, &PathQuery, &mut AskedAt), Without<PathAnswer>>,
    mobs: Query<Senses, With<Navigation>>,
    uuids: Query<&EntityUuid>,
    mut due: Local<Vec<DueQuery>>,
    mut buffers: Local<SearchBuffers>,
    mut commands: Commands,
    definitions: Option<Res<Blocks>>,
) {
    let (Some(view), Ok(tick)) = (world.get(*dimension), u64::try_from(time.0)) else {
        return;
    };
    let blocks = MobBlocks {
        blocks: &view,
        table: &tables.collision,
    };
    let definitions = definitions.as_ref().map(|blocks| &*blocks.0);
    let targets = PathTargets {
        index: &targets.index,
        positions: &targets.positions,
        blocks,
    };
    for (entity, query, mut asked) in &mut queries {
        let since = *asked.0.get_or_insert(tick);
        let senses = mobs.get(query.mob).ok();
        let facts = senses
            .as_ref()
            .and_then(|senses| senses.facts(definitions, &view).ok());
        let search = match facts.filter(|facts| facts.alive) {
            None => Err(PathFailure::NoNavigation),
            Some(facts) => {
                let can_update = facts.held || blocks.lets_update_path(&facts.state);
                if !blocks.is_loaded_at(facts.state.position) || !can_update {
                    continue;
                }
                targets.locate(query.order.target).map(|target| {
                    let request = SearchRequest { target, since };
                    QueuedSearch::new(query.mob, &facts, request, &query.order)
                })
            }
        };
        due.push(DueQuery {
            since,
            mob: uuids.get(query.mob).ok().copied(),
            query: entity,
            search,
        });
    }
    due.sort_unstable_by_key(|due| (due.since, due.mob, due.query));
    let searches = due.iter().filter_map(|due| due.search.as_ref().ok());
    let mut granted = walks.count_granted_after_walks(*budget, searches);
    let pass = SearchPass {
        difficulty: difficulty.difficulty(),
        tick,
        blocks: &view,
        definitions,
        tables: &tables,
        tracing: Tracing::Off,
    };
    for due in due.drain(..) {
        let answer = match due.search {
            Err(failure) => Err(failure),
            Ok(search) => {
                let Some(rest) = granted.checked_sub(1) else {
                    continue;
                };
                granted = rest;
                let Ok(senses) = mobs.get(search.mob) else {
                    continue;
                };
                let Ok(facts) = senses.facts(definitions, &view) else {
                    continue;
                };
                let fighter = fighter_health(&senses);
                pass.find(&blocks, &facts, fighter, &search, &mut buffers)
                    .then(|| buffers.path.clone())
                    .ok_or(PathFailure::NoWay)
            }
        };
        commands
            .entity(due.query)
            .try_insert((PathAnswer(answer), AskedAt::default()));
    }
}
