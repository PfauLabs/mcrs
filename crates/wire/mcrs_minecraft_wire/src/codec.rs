use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Write;
use std::mem::{self, MaybeUninit};
use std::slice;

#[cfg(feature = "glam")]
use glam::{DVec3, IVec3, Vec2, Vec3, Vec4};
#[cfg(feature = "resource")]
use mcrs_minecraft_resource::{ResourceKey, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
#[cfg(feature = "resource")]
use mcrs_minecraft_resource_id::Id;
#[cfg(feature = "voxel")]
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};
#[cfg(feature = "uuid")]
use uuid::Uuid;

#[cfg(any(feature = "resource", feature = "voxel"))]
use crate::Context;
#[cfg(feature = "resource")]
use crate::Error;
use crate::check_len::check_len;
use crate::take::take;
use crate::{Decode, Encode, ErrorKind, Result, VarInt};

const MAX_PREALLOC_BYTES: usize = 1024 * 1024;

pub(crate) fn cautious_capacity<T>(declared: usize, r: &[u8]) -> usize {
    declared
        .min(r.len())
        .min(MAX_PREALLOC_BYTES / size_of::<T>().max(1))
}

pub(crate) fn decode_len(r: &mut &[u8]) -> crate::Result<usize> {
    let crate::VarInt(len) = crate::Decode::decode(r)?;
    usize::try_from(len).map_err(|_| crate::ErrorKind::NegativeLength(len).into())
}

pub(crate) fn encode_len(len: usize, w: impl std::io::Write) -> crate::Result<()> {
    let max = i32::MAX as usize;
    let len = i32::try_from(len).map_err(|_| crate::ErrorKind::TooLong { len, max })?;
    crate::Encode::encode(&crate::VarInt(len), w)
}

impl Encode for bool {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        Ok(w.write_all(&[u8::from(*self)])?)
    }

    fn encode_slice(slice: &[bool], mut w: impl Write) -> Result<()> {
        // SAFETY: Bools have the same layout as u8.
        let bytes = unsafe { slice::from_raw_parts(slice.as_ptr().cast::<u8>(), slice.len()) };
        Ok(w.write_all(bytes)?)
    }
}

impl Decode<'_> for bool {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(u8::decode(r)? != 0)
    }
}

impl Encode for u8 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        Ok(w.write_all(&[*self])?)
    }

    fn encode_slice(slice: &[u8], mut w: impl Write) -> Result<()> {
        Ok(w.write_all(slice)?)
    }
}

impl Encode for i8 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        Ok(w.write_all(&self.to_be_bytes())?)
    }

    fn encode_slice(slice: &[i8], mut w: impl Write) -> Result<()> {
        // SAFETY: i8 has the same layout as u8.
        let bytes = unsafe { slice::from_raw_parts(slice.as_ptr().cast::<u8>(), slice.len()) };
        Ok(w.write_all(bytes)?)
    }
}

macro_rules! big_endian {
    ($($ty:ty),* $(,)?) => {$(
        impl Decode<'_> for $ty {
            fn decode(r: &mut &[u8]) -> Result<Self> {
                take(r).map(<$ty>::from_be_bytes)
            }
        }
    )*};
}

macro_rules! big_endian_encode {
    ($($ty:ty),* $(,)?) => {$(
        impl Encode for $ty {
            fn encode(&self, mut w: impl Write) -> Result<()> {
                Ok(w.write_all(&self.to_be_bytes())?)
            }
        }
    )*};
}

big_endian!(u8, i8, u16, i16, u32, i32, u64, i64, u128, i128, f32, f64);
big_endian_encode!(u16, i16, u32, i32, u64, i64, u128, i128, f32, f64);

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Some(t) => {
                true.encode(&mut w)?;
                t.encode(w)
            }
            None => false.encode(w),
        }
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Option<T> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(if bool::decode(r)? {
            Some(T::decode(r)?)
        } else {
            None
        })
    }
}

impl<T: Encode + ?Sized> Encode for &T {
    fn encode(&self, w: impl Write) -> Result<()> {
        (**self).encode(w)
    }
}

impl<T: Encode + ?Sized> Encode for Box<T> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_ref().encode(w)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Box<T> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        T::decode(r).map(Box::new)
    }
}

impl<B> Encode for Cow<'_, B>
where
    B: ToOwned + Encode + ?Sized,
{
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_ref().encode(w)
    }
}

impl<'a, B> Decode<'a> for Cow<'_, B>
where
    B: ToOwned + ?Sized,
    B::Owned: Decode<'a>,
{
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        B::Owned::decode(r).map(Cow::Owned)
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode(&self, w: impl Write) -> Result<()> {
        T::encode_slice(self, w)
    }
}

impl<'a, T: Decode<'a>, const N: usize> Decode<'a> for [T; N] {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        // SAFETY: an array of `MaybeUninit` needs no initialization.
        let mut data: [MaybeUninit<T>; N] = unsafe { MaybeUninit::uninit().assume_init() };

        for (i, elem) in data.iter_mut().enumerate() {
            match T::decode(r) {
                Ok(val) => {
                    elem.write(val);
                }
                Err(e) => {
                    for elem in &mut data[..i] {
                        // SAFETY: the loop wrote each element before index `i`.
                        unsafe { elem.assume_init_drop() };
                    }
                    return Err(e);
                }
            }
        }

        // SAFETY: the loop wrote all `N` elements, and `[MaybeUninit<T>; N]` has the layout of
        // `[T; N]`.
        unsafe { Ok(mem::transmute_copy(&data)) }
    }
}

impl<'a, const N: usize> Decode<'a> for &'a [u8; N] {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let Some((arr, remaining)) = r.split_first_chunk::<N>() else {
            return Err(ErrorKind::UnexpectedEnd.into());
        };
        *r = remaining;
        Ok(arr)
    }
}

impl<T: Encode> Encode for [T] {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        encode_len(self.len(), &mut w)?;
        T::encode_slice(self, w)
    }
}

impl<'a> Decode<'a> for &'a [u8] {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let len = decode_len(r)?;
        let Some((res, remaining)) = r.split_at_checked(len) else {
            return Err(ErrorKind::UnexpectedEnd.into());
        };
        *r = remaining;
        Ok(res)
    }
}

impl<'a> Decode<'a> for &'a [i8] {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let bytes = <&[u8]>::decode(r)?;

        // SAFETY: i8 and u8 have the same layout.
        let bytes = unsafe { slice::from_raw_parts(bytes.as_ptr().cast::<i8>(), bytes.len()) };

        Ok(bytes)
    }
}

impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_slice().encode(w)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Vec<T> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        decode_bounded_vec(r, usize::MAX)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Box<[T]> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Vec::decode(r)?.into_boxed_slice())
    }
}

pub(crate) fn encode_str(s: &str, max_chars: usize, mut w: impl Write) -> Result<()> {
    if s.len() > max_chars {
        check_len(s.encode_utf16().count(), max_chars)?;
    }
    encode_len(s.len(), &mut w)?;
    Ok(w.write_all(s.as_bytes())?)
}

pub(crate) fn decode_str<'a>(r: &mut &'a [u8], max_chars: usize) -> Result<&'a str> {
    let len = decode_len(r)?;
    let Some((res, remaining)) = r.split_at_checked(len) else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    let res = std::str::from_utf8(res)?;
    if res.len() > max_chars {
        check_len(res.encode_utf16().count(), max_chars)?;
    }
    *r = remaining;
    Ok(res)
}

const DEFAULT_MAX_STRING_CHARS: usize = 32767;

impl Encode for str {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_str(self, DEFAULT_MAX_STRING_CHARS, w)
    }
}

impl<'a> Decode<'a> for &'a str {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        decode_str(r, DEFAULT_MAX_STRING_CHARS)
    }
}

impl Encode for String {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_str().encode(w)
    }
}

impl Decode<'_> for String {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(<&str>::decode(r)?.into())
    }
}

impl Decode<'_> for Box<str> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(<&str>::decode(r)?.into())
    }
}

macro_rules! impl_tuple {
    ($($ty:ident $idx:tt)*) => {
        impl<$($ty: Encode,)*> Encode for ($($ty,)*) {
            fn encode(&self, mut _w: impl Write) -> Result<()> {
                $(
                    self.$idx.encode(&mut _w)?;
                )*
                Ok(())
            }
        }

        impl<'a, $($ty: Decode<'a>,)*> Decode<'a> for ($($ty,)*) {
            fn decode(_r: &mut &'a [u8]) -> Result<Self> {
                Ok(($($ty::decode(_r)?,)*))
            }
        }
    }
}

impl_tuple!();
impl_tuple!(A 0);
impl_tuple!(A 0 B 1);
impl_tuple!(A 0 B 1 C 2);
impl_tuple!(A 0 B 1 C 2 D 3);

impl<K, V> Encode for BTreeMap<K, V>
where
    K: Encode,
    V: Encode,
{
    fn encode(&self, mut w: impl Write) -> Result<()> {
        encode_len(self.len(), &mut w)?;

        for pair in self {
            pair.encode(&mut w)?;
        }

        Ok(())
    }
}

impl<'a, K, V> Decode<'a> for BTreeMap<K, V>
where
    K: Ord + Decode<'a>,
    V: Decode<'a>,
{
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let len = decode_len(r)?;

        let mut map = BTreeMap::new();

        for _ in 0..len {
            if map.insert(K::decode(r)?, V::decode(r)?).is_some() {
                return Err(ErrorKind::DuplicateKey.into());
            }
        }

        Ok(map)
    }
}

#[cfg(feature = "glam")]
impl Encode for Vec2 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.y.encode(w)
    }
}

#[cfg(feature = "glam")]
impl Decode<'_> for Vec2 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self {
            x: f32::decode(r)?,
            y: f32::decode(r)?,
        })
    }
}

#[cfg(feature = "glam")]
impl Encode for Vec3 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.y.encode(&mut w)?;
        self.z.encode(w)
    }
}

#[cfg(feature = "glam")]
impl Decode<'_> for Vec3 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self {
            x: f32::decode(r)?,
            y: f32::decode(r)?,
            z: f32::decode(r)?,
        })
    }
}

#[cfg(feature = "glam")]
impl Encode for IVec3 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.y.encode(&mut w)?;
        self.z.encode(w)
    }
}

#[cfg(feature = "glam")]
impl Decode<'_> for IVec3 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self {
            x: i32::decode(r)?,
            y: i32::decode(r)?,
            z: i32::decode(r)?,
        })
    }
}

#[cfg(feature = "glam")]
impl Encode for Vec4 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.y.encode(&mut w)?;
        self.z.encode(&mut w)?;
        self.w.encode(&mut w)
    }
}

#[cfg(feature = "glam")]
impl Decode<'_> for Vec4 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self::new(
            f32::decode(r)?,
            f32::decode(r)?,
            f32::decode(r)?,
            f32::decode(r)?,
        ))
    }
}

#[cfg(feature = "glam")]
impl Encode for DVec3 {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.y.encode(&mut w)?;
        self.z.encode(w)
    }
}

#[cfg(feature = "glam")]
impl Decode<'_> for DVec3 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self {
            x: f64::decode(r)?,
            y: f64::decode(r)?,
            z: f64::decode(r)?,
        })
    }
}

#[cfg(feature = "resource")]
const MAX_RESOURCE_CHARS: usize = 32767;

#[cfg(feature = "resource")]
impl Encode for ResourceLocation<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        check_len(self.len(), MAX_RESOURCE_CHARS)?;
        encode_len(self.len(), &mut w)?;
        w.write_all(self.namespace().as_bytes())?;
        w.write_all(b":")?;
        Ok(w.write_all(self.path().as_bytes())?)
    }
}

#[cfg(feature = "resource")]
impl<'a> Decode<'a> for ResourceLocation<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        ResourceLocation::read(<&'a str>::decode(r)?).map_err(Error::other)
    }
}

#[cfg(feature = "resource")]
impl Encode for ResourceLocationBuf {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_str().encode(w)
    }
}

#[cfg(feature = "resource")]
impl Decode<'_> for ResourceLocationBuf {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        ResourceLocationBuf::read(<&str>::decode(r)?).map_err(Error::other)
    }
}

#[cfg(feature = "resource")]
impl<T> Encode for ResourceKey<'_, T> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.location().encode(w)
    }
}

#[cfg(feature = "resource")]
impl<T> Encode for ResourceKeyBuf<T> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.location().encode(w)
    }
}

#[cfg(feature = "resource")]
impl<T> Decode<'_> for ResourceKeyBuf<T> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(ResourceKeyBuf::from_location(ResourceLocationBuf::decode(
            r,
        )?))
    }
}

#[cfg(feature = "resource")]
impl<R> Encode for Id<R> {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(i32::from(self.number())).encode(w)
    }
}

#[cfg(feature = "resource")]
impl<R> Decode<'_> for Id<R> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let VarInt(raw) = VarInt::decode(r)?;
        u16::try_from(raw)
            .ok()
            .and_then(|number| Id::checked(number, usize::from(u16::MAX) + 1))
            .with_context(|| format!("registry id {raw} is outside 0..=65535"))
    }
}

#[cfg(feature = "uuid")]
impl Encode for Uuid {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.as_u128().encode(w)
    }
}

#[cfg(feature = "uuid")]
impl Decode<'_> for Uuid {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        u128::decode(r).map(Uuid::from_u128)
    }
}

#[cfg(feature = "voxel")]
fn pack(pos: [i32; 3], bits: [u32; 3]) -> Option<u64> {
    let mut packed = 0;
    for (value, width) in pos.into_iter().zip(bits) {
        let limit = 1i64 << (width - 1);
        if !(-limit..limit).contains(&i64::from(value)) {
            return None;
        }
        packed = packed << width | (value as u64 & ((1 << width) - 1));
    }
    Some(packed)
}

#[cfg(feature = "voxel")]
fn unpack(packed: u64, bits: [u32; 3]) -> [i32; 3] {
    let mut shift = 64;
    bits.map(|width| {
        shift -= width;
        ((packed << (64 - shift - width)) as i64 >> (64 - width)) as i32
    })
}

#[cfg(feature = "voxel")]
const BLOCK_POS_BITS: [u32; 3] = [26, 26, 12];

#[cfg(feature = "voxel")]
impl Encode for BlockPos {
    fn encode(&self, w: impl Write) -> Result<()> {
        pack([self.x, self.z, self.y], BLOCK_POS_BITS)
            .with_context(|| format!("block position {self} is out of range"))?
            .encode(w)
    }
}

#[cfg(feature = "voxel")]
impl Decode<'_> for BlockPos {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let [x, z, y] = unpack(u64::decode(r)?, BLOCK_POS_BITS);
        Ok(BlockPos::new(x, y, z))
    }
}

#[cfg(feature = "voxel")]
const SECTION_POS_BITS: [u32; 3] = [22, 22, 20];

#[cfg(feature = "voxel")]
impl Encode for SectionPos {
    fn encode(&self, w: impl Write) -> Result<()> {
        pack([self.x, self.z, self.y], SECTION_POS_BITS)
            .with_context(|| format!("section position {self} is out of range"))?
            .encode(w)
    }
}

#[cfg(feature = "voxel")]
impl Decode<'_> for SectionPos {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let [x, z, y] = unpack(u64::decode(r)?, SECTION_POS_BITS);
        Ok(SectionPos::new(x, y, z))
    }
}

#[cfg(feature = "voxel")]
impl Encode for ColumnPos {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.x.encode(&mut w)?;
        self.z.encode(w)
    }
}

#[cfg(feature = "voxel")]
impl Decode<'_> for ColumnPos {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(ColumnPos {
            x: i32::decode(r)?,
            z: i32::decode(r)?,
        })
    }
}

#[cfg(feature = "voxel")]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockStateNumber(pub u16);

#[cfg(feature = "voxel")]
impl From<BlockStateId> for BlockStateNumber {
    fn from(id: BlockStateId) -> Self {
        Self(id.number())
    }
}

#[cfg(feature = "voxel")]
impl Encode for BlockStateNumber {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(i32::from(self.0)).encode(w)
    }
}

#[cfg(feature = "voxel")]
impl Decode<'_> for BlockStateNumber {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let VarInt(raw) = VarInt::decode(r)?;
        u16::try_from(raw)
            .map(BlockStateNumber)
            .ok()
            .with_context(|| format!("block state {raw} is outside 0..=65535"))
    }
}

pub(crate) fn decode_bounded_vec<'a, T: Decode<'a>>(
    r: &mut &'a [u8],
    max_len: usize,
) -> Result<Vec<T>> {
    let len = decode_len(r)?;
    check_len(len, max_len)?;

    let mut vec = Vec::with_capacity(cautious_capacity::<T>(len, r));

    for _ in 0..len {
        vec.push(T::decode(r)?);
    }

    Ok(vec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declared_length_reserves_no_more_than_the_input_left() {
        assert_eq!(cautious_capacity::<u64>(1 << 30, &[0; 10]), 10);
    }

    #[cfg(feature = "voxel")]
    #[test]
    fn a_position_packs_only_within_its_bit_widths() {
        let xzs = [
            (-33554432, true),
            (-33554433, false),
            (33554431, true),
            (33554432, false),
        ];
        let ys = [
            (-2048, true),
            (-2049, false),
            (2047, true),
            (2048, false),
            (-1, true),
        ];
        for (x, x_valid) in xzs {
            for (y, y_valid) in ys {
                for (z, z_valid) in [(0, true), (-1, true), (33554432, false)] {
                    let pos = BlockPos::new(x, y, z);
                    let mut bytes = Vec::new();
                    let encoded = pos.encode(&mut bytes);
                    assert_eq!(encoded.is_ok(), x_valid && y_valid && z_valid, "{pos}");
                    if encoded.is_ok() {
                        assert_eq!(BlockPos::decode(&mut bytes.as_slice()).unwrap(), pos);
                    }
                }
            }
        }
        let mut bytes = Vec::new();
        BlockPos::new(1, -1, 3).encode(&mut bytes).unwrap();
        assert_eq!(
            u64::decode(&mut bytes.as_slice()).unwrap(),
            1 << 38 | 3 << 12 | 0xFFF
        );
        let pos = SectionPos::new(-2097152, 524287, 2097151);
        let mut bytes = Vec::new();
        pos.encode(&mut bytes).unwrap();
        assert_eq!(SectionPos::decode(&mut bytes.as_slice()).unwrap(), pos);
        assert!(
            SectionPos::new(2097152, 0, 0)
                .encode(&mut Vec::new())
                .is_err()
        );
    }

    #[cfg(feature = "voxel")]
    #[test]
    fn column_pos_is_two_big_endian_ints_and_round_trips() {
        let pos = ColumnPos { x: 3, z: -7 };
        let mut buf = Vec::new();
        pos.encode(&mut buf).expect("encode");
        assert_eq!(
            buf,
            vec![0x00, 0x00, 0x00, 0x03, 0xFF, 0xFF, 0xFF, 0xF9],
            "wire layout must be big-endian i32 x then big-endian i32 z"
        );

        let cases = [
            ColumnPos { x: 0, z: 0 },
            ColumnPos { x: 1, z: -1 },
            ColumnPos { x: 3, z: -7 },
            ColumnPos { x: -42, z: 42 },
            ColumnPos {
                x: i32::MAX,
                z: i32::MIN,
            },
            ColumnPos {
                x: i32::MIN,
                z: i32::MAX,
            },
        ];
        for case in cases {
            let mut buf = Vec::new();
            case.encode(&mut buf).expect("encode");
            let mut slice: &[u8] = &buf;
            let decoded = ColumnPos::decode(&mut slice).expect("decode");
            assert_eq!(decoded, case, "round-trip mismatch for {case:?}");
            assert!(
                slice.is_empty(),
                "decode must consume every byte for {case:?}"
            );
        }
    }
}
