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
        for (&subject, &[x, y, z]) in crowd {
            let [x, y, z] = [x - from_x, y - from_y, z - from_z];
            let allowed = if self.shown.contains_key(&subject) {
                reach + 8.0
            } else {
                reach
            };
            if x * x + z * z <= allowed * allowed && viewpoint.own != Some(subject) {
                order.push((x * x + z * z + y * y, subject));
            }
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

        let count = order.len();
        if count > limits.full_rate {
            self.by_rank = true;
        } else if (count as f64) < limits.full_rate as f64 * 0.875 {
            self.by_rank = false;
        }

        let mut next = BTreeMap::new();
        let mut gained = Vec::new();
        for (rank, (_, subject)) in order.into_iter().enumerate() {
            let held = self.shown.get(&subject).copied();
            let band = if self.by_rank {
                band(rank, held)
            } else {
                Band::Near
            };
            let is_admitted = count <= limits.shown || (rank as f64) < limits.shown as f64 * 0.8;
            if held.is_some() && rank < limits.shown {
                next.insert(subject, band);
            } else if held.is_none() && is_admitted && gained.len() < max_gains {
                gained.push(Shown::new(subject, band));
                next.insert(subject, band);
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
