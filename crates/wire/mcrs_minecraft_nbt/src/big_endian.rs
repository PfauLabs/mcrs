#[derive(Clone, Copy, Debug)]
pub struct BigEndian<'a, const N: usize>(&'a [[u8; N]]);

impl<'a, const N: usize> From<&'a [[u8; N]]> for BigEndian<'a, N> {
    #[inline]
    fn from(chunks: &'a [[u8; N]]) -> Self {
        Self(chunks)
    }
}

impl<'a, const N: usize> BigEndian<'a, N> {
    #[inline]
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self(bytes.as_chunks().0)
    }

    #[inline]
    pub fn len(self) -> usize {
        self.0.len()
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[inline]
    pub fn as_chunks(self) -> &'a [[u8; N]] {
        self.0
    }
}

impl<'a> BigEndian<'a, 4> {
    #[inline]
    pub fn get(self, index: usize) -> Option<i32> {
        self.0.get(index).map(|&bytes| i32::from_be_bytes(bytes))
    }

    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = i32> + 'a {
        self.0.iter().map(|&bytes| i32::from_be_bytes(bytes))
    }
}

impl<'a> BigEndian<'a, 8> {
    #[inline]
    pub fn get(self, index: usize) -> Option<i64> {
        self.0.get(index).map(|&bytes| i64::from_be_bytes(bytes))
    }

    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = i64> + 'a {
        self.0.iter().map(|&bytes| i64::from_be_bytes(bytes))
    }
}
