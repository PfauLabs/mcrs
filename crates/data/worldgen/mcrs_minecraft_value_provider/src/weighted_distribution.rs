use crate::Weighted;
use mcrs_minecraft_random::Random;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq)]
pub struct WeightedDistribution<T> {
    pub(crate) first: Box<Weighted<T>>,
    pub(crate) rest: Vec<Weighted<T>>,
}

impl<T> WeightedDistribution<T> {
    pub(crate) fn new(entries: Vec<Weighted<T>>) -> Option<Self> {
        if entries.iter().map(|entry| entry.weight.0).sum::<i32>() <= 0 {
            return None;
        }
        let mut entries = entries.into_iter();
        let first = entries.next()?;
        Some(Self {
            first: Box::new(first),
            rest: entries.collect(),
        })
    }

    fn iter(&self) -> impl Clone + Iterator<Item = &Weighted<T>> {
        std::iter::once(&*self.first).chain(&self.rest)
    }

    pub fn pick<R: Random>(&self, rng: &mut R) -> &T {
        &pick_weighted_by(self.iter(), |entry| entry.weight.0, rng)
            .unwrap_or(&self.first)
            .data
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for WeightedDistribution<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<Weighted<T>>::deserialize(deserializer)?;
        Self::new(entries).ok_or_else(|| {
            D::Error::custom("weighted list must contain at least one entry with non-zero weight")
        })
    }
}

impl<T: Serialize> Serialize for WeightedDistribution<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

pub fn pick_weighted_by<'a, T: 'a, R: Random>(
    items: impl IntoIterator<Item = &'a T, IntoIter: Clone>,
    weight: impl Fn(&T) -> i32,
    rng: &mut R,
) -> Option<&'a T> {
    let mut items = items.into_iter();
    let total: i32 = items.clone().map(&weight).sum();
    if total <= 0 {
        return None;
    }
    let mut selection = rng.next_i32_bound(total);
    items.find(|item| {
        selection -= weight(item);
        selection < 0
    })
}
