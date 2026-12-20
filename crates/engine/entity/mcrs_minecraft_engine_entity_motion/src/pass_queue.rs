use bevy_utils::Parallel;

pub(crate) trait QueueList: Default + Send {
    fn len(&self) -> usize;
}

impl<T: Send> QueueList for Vec<T> {
    fn len(&self) -> usize {
        Vec::len(self)
    }
}

pub(crate) struct PassQueue<L: QueueList> {
    lists: Parallel<L>,
    queued: usize,
}

impl<L: QueueList> Default for PassQueue<L> {
    fn default() -> Self {
        Self {
            lists: Parallel::default(),
            queued: 0,
        }
    }
}

impl<L: QueueList> PassQueue<L> {
    pub(crate) fn scope(&self, fill: impl FnOnce(&mut L)) {
        self.lists.scope(fill);
    }

    pub(crate) fn recount(&mut self) {
        self.queued = self.lists.iter_mut().map(|list| list.len()).sum();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.queued == 0
    }

    pub(crate) fn drain_lists(&mut self) -> impl Iterator<Item = &mut L> {
        self.queued = 0;
        self.lists.iter_mut()
    }
}

impl<T: Send> PassQueue<Vec<T>> {
    pub(crate) fn push(&self, item: T) {
        self.scope(|list| list.push(item));
    }

    pub(crate) fn drain(&mut self) -> impl Iterator<Item = T> {
        self.drain_lists().flat_map(|list| list.drain(..))
    }
}
