#[cfg(feature = "glam")]
mod glam;
mod map;
mod option;
mod pointer;
mod primitive;
#[cfg(feature = "resource")]
mod resource;
mod sequence;
mod string;
mod tuple;
#[cfg(feature = "uuid")]
mod uuid;
#[cfg(feature = "voxel")]
mod voxel;

const MAX_PREALLOC_BYTES: usize = 1024 * 1024;

fn cautious_capacity<T>(declared: usize, r: &[u8]) -> usize {
    declared
        .min(r.len())
        .min(MAX_PREALLOC_BYTES / size_of::<T>().max(1))
}

fn decode_len(r: &mut &[u8]) -> crate::Result<usize> {
    let crate::VarInt(len) = crate::Decode::decode(r)?;
    usize::try_from(len).map_err(|_| crate::ErrorKind::NegativeLength(len).into())
}

pub(crate) fn encode_len(len: usize, w: impl std::io::Write) -> crate::Result<()> {
    let max = i32::MAX as usize;
    let len = i32::try_from(len).map_err(|_| crate::ErrorKind::TooLong { len, max })?;
    crate::Encode::encode(&crate::VarInt(len), w)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_declared_length_reserves_no_more_than_the_input_left() {
        assert_eq!(super::cautious_capacity::<u64>(1 << 30, &[0; 10]), 10);
    }
}
