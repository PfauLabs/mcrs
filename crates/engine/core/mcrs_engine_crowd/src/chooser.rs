use alloc::vec::Vec;

use mcrs_minecraft_entity_key::EntityId;

use crate::band::Band;
use crate::crowd_grid::{CellKey, CrowdGrid};
use crate::nearest::Nearest;
use crate::shown_set::{Shown, ShownSet};

const REACH_MARGIN: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    pub position: [f64; 3],
    pub own: Option<EntityId>,
    pub reach: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct Limits {
    pub shown: usize,
    pub full_rate: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            shown: 300,
            full_rate: 128,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Offset {
    horizontal: f64,
    squared: f64,
}

impl Viewpoint {
    fn offset(&self, [x, y, z]: [f64; 3]) -> Offset {
        let [from_x, from_y, from_z] = self.position;
        let (x, y, z) = (x - from_x, y - from_y, z - from_z);
        let horizontal = x * x + z * z;
        Offset {
            horizontal,
            squared: horizontal + y * y,
        }
    }
}

#[derive(Debug, Default)]
pub struct Chooser {
    nearest: Nearest,
    ranks: Vec<Option<usize>>,
    dropped: Vec<EntityId>,
    gained: Vec<Shown>,
}

impl Chooser {
    #[must_use]
    pub fn dropped(&self) -> &[EntityId] {
        &self.dropped
    }

    #[must_use]
    pub fn gained(&self) -> &[Shown] {
        &self.gained
    }

    pub fn choose(
        &mut self,
        grid: &CrowdGrid,
        viewpoint: Viewpoint,
        limits: Limits,
        max_gains: usize,
        shown: &mut ShownSet,
    ) {
        self.nearest.restart(limits.shown);
        let is_settled = search(
            grid,
            viewpoint,
            &mut self.nearest,
            Nearest::offer,
            |nearest, squared| {
                nearest.offered() > limits.full_rate && nearest.is_settled_within(squared)
            },
        );
        if !is_settled {
            self.offer_margin(grid, viewpoint, shown);
        }

        let in_reach = self.nearest.offered();
        let pace = shown.set_pace(in_reach, limits.full_rate);
        let everybody_fits = in_reach <= limits.shown;
        let admits =
            |rank: usize| everybody_fits || rank.saturating_mul(5) < limits.shown.saturating_mul(4);

        self.ranks.clear();
        self.ranks.resize(shown.as_slice().len(), None);
        self.gained.clear();
        for (rank, candidate) in self.nearest.rank().iter().enumerate() {
            let subject = candidate.subject;
            if let Some(slot) = shown.slot(subject) {
                if let Some(held) = self.ranks.get_mut(slot) {
                    *held = Some(rank);
                }
            } else if admits(rank) && self.gained.len() < max_gains {
                let band = pace.band(rank, None);
                self.gained.push(Shown::new(subject, band));
            }
        }

        self.dropped.clear();
        let mut ranks = self.ranks.iter().copied();
        shown.settle(&mut self.dropped, |held| {
            let rank = ranks.next().flatten()?;
            Some(pace.band(rank, Some(held.band)))
        });
        shown.admit(&self.gained);
    }

    pub fn choose_all(&mut self, grid: &CrowdGrid, viewpoint: Viewpoint, shown: &mut ShownSet) {
        self.keep_all(grid, viewpoint, shown);
        search(
            grid,
            viewpoint,
            &mut self.gained,
            |gained, _, subject| {
                if shown.slot(subject).is_none() {
                    gained.push(Shown::new(subject, Band::Near));
                }
            },
            |_, _| false,
        );
        shown.admit(&self.gained);
    }

    pub fn keep_all(&mut self, grid: &CrowdGrid, viewpoint: Viewpoint, shown: &mut ShownSet) {
        let kept = f64::from(viewpoint.reach) + REACH_MARGIN;
        self.gained.clear();
        self.dropped.clear();
        shown.settle(&mut self.dropped, |held| {
            let position = grid.position(held.subject)?;
            let is_kept = viewpoint.offset(position).horizontal <= kept * kept
                && Some(held.subject) != viewpoint.own;
            is_kept.then_some(Band::Near)
        });
    }

    fn offer_margin(&mut self, grid: &CrowdGrid, viewpoint: Viewpoint, shown: &ShownSet) {
        let reach = f64::from(viewpoint.reach);
        let kept = reach + REACH_MARGIN;
        for held in shown.as_slice() {
            let Some(position) = grid.position(held.subject) else {
                continue;
            };
            let offset = viewpoint.offset(position);
            let is_in_margin =
                offset.horizontal > reach * reach && offset.horizontal <= kept * kept;
            if is_in_margin && Some(held.subject) != viewpoint.own {
                self.nearest.offer(offset.squared, held.subject);
            }
        }
    }
}

fn search<F>(
    grid: &CrowdGrid,
    viewpoint: Viewpoint,
    found: &mut F,
    offer: impl Fn(&mut F, f64, EntityId),
    is_settled_within: impl Fn(&F, f64) -> bool,
) -> bool {
    let reach = f64::from(viewpoint.reach);
    let center = CellKey::at(viewpoint.position);
    let mut unvisited = grid.len();
    for radius in 0..i32::MAX {
        for entries in grid.ring(center, radius) {
            unvisited = unvisited.saturating_sub(entries.len());
            for entry in entries {
                let offset = viewpoint.offset(entry.position);
                if offset.horizontal <= reach * reach && Some(entry.subject) != viewpoint.own {
                    offer(found, offset.squared, entry.subject);
                }
            }
        }
        let clearance = center.clearance(radius, viewpoint.position);
        let searched = clearance.min(reach);
        if is_settled_within(found, searched * searched) {
            return true;
        }
        if clearance > reach || unvisited == 0 {
            break;
        }
    }
    false
}
