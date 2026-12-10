pub mod buried_treasure;
pub mod desert_pyramid;
pub mod end_city;
pub mod fortress;
pub mod igloo;
pub mod jungle_temple;
pub mod mineshaft;
pub mod nether_fossil;
pub mod ocean_monument;
pub mod ocean_ruin;
pub mod ruined_portal;
pub mod shipwreck;
pub mod stronghold;
pub mod swamp_hut;
pub mod woodland_mansion;

pub(crate) trait PieceWeight: Copy {
    fn weight(&self) -> i32;
    fn max_place_count(&self) -> i32;
}

#[derive(Clone, Copy)]
pub(crate) struct TableEntry<W> {
    pub weight: W,
    pub place_count: i32,
}

impl<W: PieceWeight> TableEntry<W> {
    pub fn valid(&self) -> bool {
        let max = self.weight.max_place_count();
        max == 0 || self.place_count < max
    }
}

pub(crate) struct WeightTable<W> {
    pub available: Vec<(usize, TableEntry<W>)>,
}

impl<W: PieceWeight> WeightTable<W> {
    pub fn new(weights: &[W]) -> Self {
        WeightTable {
            available: weights
                .iter()
                .map(|&weight| TableEntry {
                    weight,
                    place_count: 0,
                })
                .enumerate()
                .collect(),
        }
    }

    pub fn total_weight(&self) -> Option<i32> {
        let mut any = false;
        let mut total = 0;
        for (_, entry) in &self.available {
            let max = entry.weight.max_place_count();
            if max > 0 && entry.place_count < max {
                any = true;
            }
            total += entry.weight.weight();
        }
        any.then_some(total)
    }

    pub fn placed(&mut self, position: usize) {
        let Some((_, entry)) = self.available.get_mut(position) else {
            return;
        };
        entry.place_count += 1;
        if !entry.valid() {
            self.available.remove(position);
        }
    }
}
