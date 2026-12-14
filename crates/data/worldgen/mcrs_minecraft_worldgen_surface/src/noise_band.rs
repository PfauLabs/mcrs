use crate::condition::{CompiledCondition, Condition, NoiseDims, NoiseId};
use crate::op::Op;
use std::iter;

#[derive(Clone, Copy, Debug, PartialEq)]
struct BandEntry {
    min: f64,
    max: f64,
    on_true: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BandSpan {
    noise: NoiseId,
    dims: NoiseDims,
    first: u32,
    end: u32,
    otherwise: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct NoiseBand<'a> {
    pub(crate) noise: NoiseId,
    pub(crate) dims: NoiseDims,
    pub(crate) thresholds: BandThresholds<'a>,
}

pub(crate) struct NoiseBands {
    by_guard: Box<[Option<BandSpan>]>,
    entries: Box<[BandEntry]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BandNoise {
    noise: NoiseId,
    dims: NoiseDims,
}

impl NoiseBands {
    pub(crate) fn compile(tape: &[Op], conditions: &[CompiledCondition]) -> Self {
        let threshold_at = |pc: usize| match tape.get(pc) {
            Some(&Op::Guard { condition, skip_to }) => match conditions
                .get(condition as usize)
                .map(|compiled| &compiled.kind)
            {
                Some(&Condition::NoiseThreshold {
                    noise,
                    min,
                    max,
                    dims,
                }) => Some((
                    BandNoise { noise, dims },
                    BandEntry {
                        min: min.0,
                        max: max.0,
                        on_true: pc as u32 + 1,
                    },
                    skip_to,
                )),
                _ => None,
            },
            _ => None,
        };
        let mut by_guard = Vec::with_capacity(tape.len());
        let mut tails: Vec<Option<BandSpan>> = vec![None; tape.len()];
        let mut members = Vec::new();
        let mut entries = Vec::new();
        for pc in 0..tape.len() {
            if let Some(&Some(tail)) = tails.get(pc) {
                by_guard.push((tail.end - tail.first >= 2).then_some(tail));
                continue;
            }
            let Some((head, entry, mut next)) = threshold_at(pc) else {
                by_guard.push(None);
                continue;
            };
            let first = entries.len();
            entries.push(entry);
            members.clear();
            while let Some((noise, entry, skip_to)) = threshold_at(next as usize)
                && noise == head
            {
                members.push(next as usize);
                entries.push(entry);
                next = skip_to;
            }
            if entries.len() - first < 2 {
                entries.truncate(first);
                by_guard.push(None);
                continue;
            }
            let band = BandSpan {
                noise: head.noise,
                dims: head.dims,
                first: first as u32,
                end: entries.len() as u32,
                otherwise: next,
            };
            for (at, &member) in (band.first + 1..).zip(&members) {
                if let Some(slot @ None) = tails.get_mut(member) {
                    *slot = Some(BandSpan { first: at, ..band });
                }
            }
            by_guard.push(Some(band));
        }
        Self {
            by_guard: by_guard.into_boxed_slice(),
            entries: entries.into_boxed_slice(),
        }
    }

    #[inline]
    pub(crate) fn at(&self, pc: usize) -> Option<NoiseBand<'_>> {
        let span = self.by_guard.get(pc).copied().flatten()?;
        Some(NoiseBand {
            noise: span.noise,
            dims: span.dims,
            thresholds: BandThresholds {
                entries: self
                    .entries
                    .get(span.first as usize..span.end as usize)
                    .unwrap_or_default(),
                otherwise: span.otherwise,
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BandThresholds<'a> {
    entries: &'a [BandEntry],
    otherwise: u32,
}

impl<'a> BandThresholds<'a> {
    pub(crate) fn targets(self) -> impl Iterator<Item = usize> + 'a {
        self.entries
            .iter()
            .map(|entry| entry.on_true as usize)
            .chain(iter::once(self.otherwise as usize))
    }

    #[inline]
    pub(crate) fn select(self, value: f64) -> usize {
        self.entries
            .get(self.position(value))
            .map_or(self.otherwise, |entry| entry.on_true) as usize
    }

    #[inline]
    pub(crate) fn position(self, value: f64) -> usize {
        self.entries
            .iter()
            .position(|entry| value >= entry.min && value <= entry.max)
            .unwrap_or(self.entries.len())
    }
}
