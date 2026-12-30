use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{Itself, SortedVec};

use crate::crowd_grid::CrowdGrid;

const REACH_MARGIN: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Viewpoint {
    pub(crate) position: [f64; 3],
    pub(crate) own: Option<EntityId>,
    pub(crate) reach: u32,
}

impl Viewpoint {
    fn is_within(&self, subject: EntityId, [x, _, z]: [f64; 3], range: f64) -> bool {
        let [from_x, _, from_z] = self.position;
        let (x, z) = (x - from_x, z - from_z);
        x * x + z * z <= range * range && Some(subject) != self.own
    }
}

#[derive(Debug, Default)]
pub(crate) struct ShownSet {
    subjects: SortedVec<EntityId, Itself>,
}

impl ShownSet {
    pub(crate) fn as_slice(&self) -> &[EntityId] {
        &self.subjects
    }

    pub(crate) fn contains(&self, subject: EntityId) -> bool {
        self.subjects.binary_search(&subject).is_ok()
    }

    pub(crate) fn remove(&mut self, subject: EntityId) -> bool {
        self.subjects.remove(&subject).is_some()
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(EntityId) -> bool) {
        self.subjects.retain(|&subject| keep(subject));
    }

    pub(crate) fn drop_out_of_reach(
        &mut self,
        grid: &CrowdGrid,
        viewpoint: Viewpoint,
        mut dropped: impl FnMut(EntityId),
    ) {
        let kept = f64::from(viewpoint.reach) + REACH_MARGIN;
        self.retain(|subject| {
            let position = grid.position(subject);
            let is_kept =
                position.is_some_and(|position| viewpoint.is_within(subject, position, kept));
            if !is_kept {
                dropped(subject);
            }
            is_kept
        });
    }

    pub(crate) fn gain_in_reach(
        &mut self,
        grid: &CrowdGrid,
        viewpoint: Viewpoint,
        gained: &mut Vec<EntityId>,
    ) {
        let start = gained.len();
        let reach = f64::from(viewpoint.reach);
        grid.visit_near(viewpoint.position, reach, |placed| {
            if viewpoint.is_within(placed.subject, placed.position, reach)
                && !self.contains(placed.subject)
            {
                gained.push(placed.subject);
            }
        });
        if let Some(new) = gained.get_mut(start..) {
            new.sort_unstable();
            self.subjects.extend(new.iter().copied());
        }
    }
}
