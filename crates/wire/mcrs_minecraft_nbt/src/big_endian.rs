use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

macro_rules! array {
    ($name:ident, $element:ty, $size:literal) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $name(Vec<[u8; $size]>);

        impl $name {
            #[inline]
            pub fn len(&self) -> usize {
                self.0.len()
            }

            #[inline]
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }

            #[inline]
            pub fn get(&self, index: usize) -> Option<$element> {
                self.view().get(index)
            }

            #[inline]
            pub fn iter(&self) -> impl ExactSizeIterator<Item = $element> + '_ {
                self.view().iter()
            }

            #[inline]
            pub fn view(&self) -> BigEndian<'_, $size> {
                BigEndian(&self.0)
            }

            #[inline]
            pub fn as_chunks_mut(&mut self) -> &mut [[u8; $size]] {
                &mut self.0
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for BigEndian<'_, $size> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_seq(self.iter())
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.view().serialize(serializer)
            }
        }

        impl From<BigEndian<'_, $size>> for $name {
            fn from(values: BigEndian<'_, $size>) -> Self {
                Self(values.0.to_vec())
            }
        }

        impl From<Vec<$element>> for $name {
            fn from(values: Vec<$element>) -> Self {
                values.into_iter().collect()
            }
        }

        impl From<&[$element]> for $name {
            fn from(values: &[$element]) -> Self {
                values.iter().copied().collect()
            }
        }

        impl FromIterator<$element> for $name {
            fn from_iter<T: IntoIterator<Item = $element>>(values: T) -> Self {
                Self(values.into_iter().map(<$element>::to_be_bytes).collect())
            }
        }
    };
}

array!(IntArray, i32, 4);
array!(LongArray, i64, 8);
