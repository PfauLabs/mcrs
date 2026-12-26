use crate::Weighted;
use crate::weighted::total_weight;
use mcrs_minecraft_random::Random;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq)]
pub struct WeightedDistribution<T> {
    pub(crate) first: Box<Weighted<T>>,
    pub(crate) rest: Vec<Weighted<T>>,
    total: i32,
}

impl<T> WeightedDistribution<T> {
    pub(crate) fn new(entries: Vec<Weighted<T>>) -> Option<Self> {
        let total =
            total_weight(entries.iter().map(|entry| entry.weight.0)).filter(|&total| total >= 1)?;
        let mut entries = entries.into_iter();
        let first = entries.next()?;
        Some(Self {
            first: Box::new(first),
            rest: entries.collect(),
            total,
        })
    }

    #[must_use]
    pub fn total(&self) -> i32 {
        self.total
    }

    pub fn entries(&self) -> impl Clone + Iterator<Item = &Weighted<T>> {
        std::iter::once(&*self.first).chain(&self.rest)
    }

    pub fn pick<R: Random>(&self, rng: &mut R) -> &T {
        &pick_within(self.entries(), self.total, |entry| entry.weight.0, rng)
            .unwrap_or(&self.first)
            .data
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for WeightedDistribution<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<Weighted<T>>::deserialize(deserializer)?;
        Self::new(entries)
            .ok_or_else(|| D::Error::custom("the sum of the weights is outside 1..=2147483647"))
    }
}

impl<T: Serialize> Serialize for WeightedDistribution<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.entries())
    }
}

pub fn pick_weighted_by<'a, T: 'a, R: Random>(
    items: impl IntoIterator<Item = &'a T, IntoIter: Clone>,
    weight: impl Fn(&T) -> i32,
    rng: &mut R,
) -> Option<&'a T> {
    let items = items.into_iter();
    let total = total_weight(items.clone().map(&weight))?;
    pick_within(items, total, weight, rng)
}

fn pick_within<'a, T: 'a, R: Random>(
    mut items: impl Iterator<Item = &'a T>,
    total: i32,
    weight: impl Fn(&T) -> i32,
    rng: &mut R,
) -> Option<&'a T> {
    if total <= 0 {
        return None;
    }
    let mut selection = rng.next_i32_bound(total);
    items.find(|item| {
        selection -= weight(item);
        selection < 0
    })
}
