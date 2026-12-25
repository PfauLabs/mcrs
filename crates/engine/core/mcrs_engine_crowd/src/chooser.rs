use alloc::vec::Vec;
use core::iter;

use mcrs_minecraft_entity_key::EntityId;

use crate::band::{Band, Pace};
use crate::crowd_grid::{CellKey, CrowdGrid};
use crate::nearest::{Candidate, Nearest};
use crate::shown_set::{Shown, ShownSet};

const REACH_MARGIN: f64 = 8.0;

const INNER_FIFTHS: usize = 2;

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

    fn kept_at(&self, grid: &CrowdGrid, subject: EntityId) -> Option<f64> {
        let kept = f64::from(self.reach) + REACH_MARGIN;
        let offset = self.offset(grid.position(subject)?);
        let is_kept = offset.horizontal <= kept * kept && Some(subject) != self.own;
        is_kept.then_some(offset.squared)
    }
}

#[derive(Debug, Default)]
pub struct Chooser {
    nearest: Nearest,
    ranks: Vec<Option<usize>>,
    unranked: Vec<Candidate>,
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
        search(
            grid,
            viewpoint,
            &mut self.nearest,
            Nearest::offer,
            |nearest, squared| {
                nearest.offered() > limits.full_rate && nearest.is_settled_within(squared)
            },
        );
        let pace = shown.set_pace(self.nearest.offered(), limits.full_rate);
        self.rank_shown(grid, viewpoint, shown);
        self.exchange(limits, max_gains, pace, shown);

        self.dropped.clear();
        let mut ranks = self.ranks.iter().copied();
        shown.settle(&mut self.dropped, |held| {
            let rank = ranks.next().flatten()?;
            Some(pace.band(rank, Some(held.band)))
        });
        shown.admit(&self.gained);
    }

    fn rank_shown(&mut self, grid: &CrowdGrid, viewpoint: Viewpoint, shown: &ShownSet) {
        self.ranks.clear();
        self.ranks.resize(shown.as_slice().len(), None);
        let ranked = self.nearest.rank();
        for (rank, candidate) in ranked.iter().enumerate() {
            if let Some(held) = held_rank(&mut self.ranks, shown, candidate.subject) {
                *held = Some(rank);
            }
        }
        self.unranked.clear();
        for (held, rank) in shown.as_slice().iter().zip(&mut self.ranks) {
            if rank.is_none()
                && let Some(squared) = viewpoint.kept_at(grid, held.subject)
            {
                *rank = Some(ranked.len());
                self.unranked.push(Candidate::new(squared, held.subject));
            }
        }
        self.unranked.sort_unstable();
    }

    fn exchange(&mut self, limits: Limits, max_gains: usize, pace: Pace, shown: &ShownSet) {
        let inner = limits.shown.saturating_mul(INNER_FIFTHS).div_ceil(5);
        let kept = self.ranks.iter().flatten().count();
        let mut free = limits.shown.saturating_sub(kept);
        let ranked = self.nearest.ranked();
        let mut farthest_first = iter::chain(ranked, &self.unranked)
            .rev()
            .filter(|candidate| shown.slot(candidate.subject).is_some());
        self.gained.clear();
        for (rank, candidate) in ranked.iter().enumerate() {
            if self.gained.len() >= max_gains || (free == 0 && rank >= inner) {
                break;
            }
            if shown.slot(candidate.subject).is_some() {
                continue;
            }
            if free > 0 {
                free = free.saturating_sub(1);
            } else {
                let farthest = farthest_first.next();
                let Some(held) = farthest
                    .and_then(|farthest| held_rank(&mut self.ranks, shown, farthest.subject))
                else {
                    break;
                };
                *held = None;
            }
            let band = pace.band(rank, None);
            self.gained.push(Shown::new(candidate.subject, band));
        }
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
        self.gained.clear();
        self.dropped.clear();
        shown.settle(&mut self.dropped, |held| {
            viewpoint.kept_at(grid, held.subject).map(|_| Band::Near)
        });
    }
}

fn held_rank<'a>(
    ranks: &'a mut [Option<usize>],
    shown: &ShownSet,
    subject: EntityId,
) -> Option<&'a mut Option<usize>> {
    ranks.get_mut(shown.slot(subject)?)
}

fn search<F>(
    grid: &CrowdGrid,
    viewpoint: Viewpoint,
    found: &mut F,
    offer: impl Fn(&mut F, f64, EntityId),
    is_settled_within: impl Fn(&F, f64) -> bool,
) {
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
        let is_settled = is_settled_within(found, searched * searched);
        if is_settled || clearance > reach || unvisited == 0 {
            break;
        }
    }
}
