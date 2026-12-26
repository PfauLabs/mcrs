use std::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_pathfind::SearchScratch;
use mcrs_voxel::BlockPos;

#[derive(Resource, Clone, Debug, Default)]
pub struct SearchTraces {
    nodes: Vec<Node>,
    searches: Vec<TracedSearch>,
}

#[derive(Clone, Copy, Debug)]
pub struct SearchTrace<'a> {
    pub mob: Entity,
    pub target: BlockPos,
    pub open: &'a [Node],
    pub closed: &'a [Node],
}

#[derive(Clone, Debug)]
struct TracedSearch {
    mob: Entity,
    target: BlockPos,
    open: Range<usize>,
    closed: Range<usize>,
}

impl SearchTraces {
    pub fn iter(&self) -> impl Iterator<Item = SearchTrace<'_>> {
        self.searches.iter().filter_map(|search| {
            Some(SearchTrace {
                mob: search.mob,
                target: search.target,
                open: self.nodes.get(search.open.clone())?,
                closed: self.nodes.get(search.closed.clone())?,
            })
        })
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.searches.clear();
    }

    pub(crate) fn record(&mut self, mob: Entity, target: BlockPos, scratch: &SearchScratch) {
        let start = self.nodes.len();
        self.nodes.extend(scratch.open_nodes().cloned());
        let middle = self.nodes.len();
        self.nodes.extend(scratch.expanded_nodes().cloned());
        self.searches.push(TracedSearch {
            mob,
            target,
            open: start..middle,
            closed: middle..self.nodes.len(),
        });
    }

    pub(crate) fn append(&mut self, other: &mut Self) {
        let shift = self.nodes.len();
        let shifted = |range: Range<usize>| {
            range.start.saturating_add(shift)..range.end.saturating_add(shift)
        };
        self.nodes.append(&mut other.nodes);
        self.searches
            .extend(other.searches.drain(..).map(|search| TracedSearch {
                open: shifted(search.open),
                closed: shifted(search.closed),
                ..search
            }));
    }
}
