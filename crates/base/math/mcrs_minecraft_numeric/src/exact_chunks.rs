use core::num::NonZeroUsize;

#[derive(Clone, Debug)]
pub struct ExactChunks<'a, T> {
    rest: &'a [T],
    len: NonZeroUsize,
}

#[derive(Debug)]
pub struct ExactChunksMut<'a, T> {
    rest: &'a mut [T],
    len: NonZeroUsize,
}

#[inline]
pub fn exact_chunks<T>(slice: &[T], len: NonZeroUsize) -> ExactChunks<'_, T> {
    ExactChunks { rest: slice, len }
}

#[inline]
pub fn exact_chunks_mut<T>(slice: &mut [T], len: NonZeroUsize) -> ExactChunksMut<'_, T> {
    ExactChunksMut { rest: slice, len }
}

fn full_len(total: usize, len: NonZeroUsize) -> usize {
    total - total % len
}

impl<'a, T> ExactChunks<'a, T> {
    #[must_use]
    pub fn remainder(&self) -> &'a [T] {
        let mut items = self.rest.iter();
        if let Some(last_full) = full_len(self.rest.len(), self.len).checked_sub(1) {
            items.nth(last_full);
        }
        items.as_slice()
    }
}

impl<'a, T> ExactChunksMut<'a, T> {
    #[must_use]
    pub fn into_remainder(self) -> &'a mut [T] {
        let full = full_len(self.rest.len(), self.len);
        let mut items = self.rest.iter_mut();
        if let Some(last_full) = full.checked_sub(1) {
            items.nth(last_full);
        }
        items.into_slice()
    }
}

impl<'a, T> Iterator for ExactChunks<'a, T> {
    type Item = &'a [T];

    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        self.rest.split_off(..self.len.get())
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let count = self.rest.len() / self.len;
        (count, Some(count))
    }
}

impl<'a, T> Iterator for ExactChunksMut<'a, T> {
    type Item = &'a mut [T];

    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        self.rest.split_off_mut(..self.len.get())
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let count = self.rest.len() / self.len;
        (count, Some(count))
    }
}
