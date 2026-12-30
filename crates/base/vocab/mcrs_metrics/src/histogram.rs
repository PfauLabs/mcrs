#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Histogram<const N: usize> {
    bounds: [f64; N],
    counts: [u64; N],
    count: u64,
    sum: f64,
}

impl<const N: usize> Histogram<N> {
    #[must_use]
    pub const fn new(ascending_bounds: [f64; N]) -> Self {
        Self {
            bounds: ascending_bounds,
            counts: [0; N],
            count: 0,
            sum: 0.0,
        }
    }

    pub fn observe(&mut self, value: f64) {
        if let Some((_, slot)) = self
            .bounds
            .iter()
            .zip(&mut self.counts)
            .find(|(bound, _)| value <= **bound)
        {
            *slot = slot.saturating_add(1);
        }
        self.count = self.count.saturating_add(1);
        self.sum += value;
    }

    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    #[must_use]
    pub fn sum(&self) -> f64 {
        self.sum
    }

    pub(crate) fn cumulative(&self) -> impl Iterator<Item = (f64, u64)> {
        self.bounds
            .iter()
            .zip(&self.counts)
            .scan(0u64, |total, (&bound, &count)| {
                *total = total.saturating_add(count);
                Some((bound, *total))
            })
    }
}
