use core::fmt;

use crate::Weighted;
use mcrs_minecraft_random::Random;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    try_from = "Vec<Weighted<T>>",
    bound(deserialize = "T: Deserialize<'de>")
)]
pub struct WeightedDistribution<T> {
    pub(crate) first: Box<Weighted<T>>,
    pub(crate) rest: Vec<Weighted<T>>,
}

impl<T> WeightedDistribution<T> {
    fn iter(&self) -> impl Clone + Iterator<Item = &Weighted<T>> {
        std::iter::once(&*self.first).chain(&self.rest)
    }

    pub fn pick<R: Random>(&self, rng: &mut R) -> &T {
        &pick_weighted_by(self.iter(), |entry| entry.weight.0, rng)
            .unwrap_or(&self.first)
            .data
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyWeightedList;

impl fmt::Display for EmptyWeightedList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("weighted list must contain at least one entry with non-zero weight")
    }
}

impl core::error::Error for EmptyWeightedList {}

impl<T> TryFrom<Vec<Weighted<T>>> for WeightedDistribution<T> {
    type Error = EmptyWeightedList;

    fn try_from(entries: Vec<Weighted<T>>) -> Result<Self, Self::Error> {
        if entries.iter().map(|entry| entry.weight.0).sum::<i32>() <= 0 {
            return Err(EmptyWeightedList);
        }
        let mut entries = entries.into_iter();
        let first = entries.next().ok_or(EmptyWeightedList)?;
        Ok(Self {
            first: Box::new(first),
            rest: entries.collect(),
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
