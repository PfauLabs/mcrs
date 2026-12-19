use alloc::vec::Vec;

use crate::WriterKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestOrder {
    Keyed(WriterKey),
    Arrival,
}

#[derive(Clone, Debug)]
pub struct RequestRun<T> {
    queued: Vec<Queued<T>>,
}

#[derive(Clone, Debug)]
struct Queued<T> {
    arrival: usize,
    request: T,
}

impl<T> Default for RequestRun<T> {
    fn default() -> Self {
        Self { queued: Vec::new() }
    }
}

impl<T> RequestRun<T> {
    pub fn groups<E: Copy + Ord, O: Ord>(
        &mut self,
        requests: impl IntoIterator<Item = T>,
        key: impl Fn(&T) -> (E, O) + Copy,
    ) -> impl Iterator<Item = (E, impl DoubleEndedIterator<Item = &T> + Clone)> {
        self.queued.clear();
        self.queued.extend(
            requests
                .into_iter()
                .enumerate()
                .map(|(arrival, request)| Queued { arrival, request }),
        );
        self.queued
            .sort_unstable_by_key(|queued| (key(&queued.request), queued.arrival));
        self.queued
            .chunk_by(move |left, right| key(&left.request).0 == key(&right.request).0)
            .filter_map(move |group| {
                let target = key(&group.first()?.request).0;
                Some((target, group.iter().map(|queued| &queued.request)))
            })
    }
}
