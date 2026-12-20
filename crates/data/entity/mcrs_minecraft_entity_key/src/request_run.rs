use alloc::vec::Vec;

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
    pub fn groups<E: Copy + Ord>(
        &mut self,
        requests: impl IntoIterator<Item = T>,
        target: impl Fn(&T) -> E + Copy,
    ) -> impl Iterator<Item = (E, impl DoubleEndedIterator<Item = &T> + Clone)> {
        self.queued.clear();
        self.queued.extend(
            requests
                .into_iter()
                .enumerate()
                .map(|(arrival, request)| Queued { arrival, request }),
        );
        self.queued
            .sort_unstable_by_key(|queued| (target(&queued.request), queued.arrival));
        self.queued
            .chunk_by(move |left, right| target(&left.request) == target(&right.request))
            .filter_map(move |group| {
                let first = target(&group.first()?.request);
                Some((first, group.iter().map(|queued| &queued.request)))
            })
    }
}
