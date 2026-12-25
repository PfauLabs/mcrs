use std::collections::BTreeMap;

use mcrs_engine_crowd::{Band, Limits, Shown, Viewpoint};
use mcrs_minecraft_entity_key::EntityId;

#[derive(Debug, Default)]
pub struct Oracle {
    pub shown: BTreeMap<EntityId, Band>,
    by_rank: bool,
}

#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub shown: Vec<Shown>,
    pub dropped: Vec<EntityId>,
    pub gained: Vec<Shown>,
}

impl Oracle {
    pub fn choose(
        &mut self,
        crowd: &BTreeMap<EntityId, [f64; 3]>,
        viewpoint: Viewpoint,
        limits: Limits,
        max_gains: usize,
    ) -> Outcome {
        let reach = f64::from(viewpoint.reach);
        let [from_x, from_y, from_z] = viewpoint.position;
        let mut order = Vec::new();
        let mut outside = Vec::new();
        for (&subject, &[x, y, z]) in crowd {
            let [x, y, z] = [x - from_x, y - from_y, z - from_z];
            let horizontal = x * x + z * z;
            let entry = (horizontal + y * y, subject);
            if viewpoint.own == Some(subject) {
                continue;
            }
            if horizontal <= reach * reach {
                order.push(entry);
            } else if horizontal <= (reach + 8.0) * (reach + 8.0) {
                outside.push(entry);
            }
        }
        let by_distance =
            |a: &(f64, EntityId), b: &(f64, EntityId)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        order.sort_by(by_distance);

        let count = order.len();
        if count > limits.full_rate {
            self.by_rank = true;
        } else if (count as f64) < limits.full_rate as f64 * 0.875 {
            self.by_rank = false;
        }

        let mut beyond = order.split_off(order.len().min(limits.shown));
        beyond.append(&mut outside);
        beyond.sort_by(by_distance);
        let ranked = order.len();
        let mut kept: Vec<EntityId> = order
            .iter()
            .chain(&beyond)
            .map(|&(_, subject)| subject)
            .filter(|subject| self.shown.contains_key(subject))
            .collect();
        let mut ranks: BTreeMap<EntityId, usize> = BTreeMap::new();
        for (rank, &(_, subject)) in order.iter().enumerate() {
            ranks.insert(subject, rank);
        }

        let mut gains = Vec::new();
        for (rank, &(_, subject)) in order.iter().enumerate() {
            let is_full = kept.len() + gains.len() >= limits.shown;
            if self.shown.contains_key(&subject) || gains.len() == max_gains {
                continue;
            }
            if is_full {
                if rank * 5 >= limits.shown * 2 {
                    continue;
                }
                kept.pop();
            }
            gains.push(subject);
        }

        let mut next = BTreeMap::new();
        let mut gained = Vec::new();
        for &subject in kept.iter().chain(&gains) {
            let held = self.shown.get(&subject).copied();
            let rank = ranks.get(&subject).copied().unwrap_or(ranked);
            let band = if self.by_rank {
                band(rank, held)
            } else {
                Band::Near
            };
            next.insert(subject, band);
            if held.is_none() {
                gained.push(Shown::new(subject, band));
            }
        }
        let dropped = self
            .shown
            .keys()
            .filter(|subject| !next.contains_key(subject))
            .copied()
            .collect();
        self.shown = next;
        Outcome {
            shown: self
                .shown
                .iter()
                .map(|(&subject, &band)| Shown::new(subject, band))
                .collect(),
            dropped,
            gained,
        }
    }
}

fn band(rank: usize, held: Option<Band>) -> Band {
    let [middle_from, far_from] = match held {
        None => [32, 96],
        Some(Band::Near) => [36, 108],
        Some(Band::Middle) => [28, 108],
        Some(Band::Far) => [28, 84],
    };
    match rank {
        rank if rank < middle_from => Band::Near,
        rank if rank < far_from => Band::Middle,
        _ => Band::Far,
    }
}
