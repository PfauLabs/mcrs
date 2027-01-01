use alloc::vec::Vec;

pub trait Sink {
    fn put(&mut self, bytes: &[u8]);

    #[inline]
    fn put_prefix<const N: usize>(&mut self, bytes: &[u8; N], len: usize) {
        self.put(bytes.get(..len).unwrap_or(bytes));
    }
}

impl Sink for Vec<u8> {
    #[inline]
    fn put(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    #[inline]
    fn put_prefix<const N: usize>(&mut self, bytes: &[u8; N], len: usize) {
        if self.capacity() - self.len() >= N {
            let end = self.len() + len.min(N);
            self.extend_from_slice(bytes);
            self.truncate(end);
        } else {
            self.put(bytes.get(..len).unwrap_or(bytes));
        }
    }
}

#[cfg(feature = "bytes")]
impl Sink for bytes::BytesMut {
    #[inline]
    fn put(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    #[inline]
    fn put_prefix<const N: usize>(&mut self, bytes: &[u8; N], len: usize) {
        if self.capacity() - self.len() >= N {
            let end = self.len() + len.min(N);
            self.extend_from_slice(bytes);
            self.truncate(end);
        } else {
            self.put(bytes.get(..len).unwrap_or(bytes));
        }
    }
}
