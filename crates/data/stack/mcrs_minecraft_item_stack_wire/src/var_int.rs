use alloc::vec::Vec;

use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use crate::WireError;

pub(crate) fn put_var_int(output: &mut Vec<u8>, value: i32) -> Result<(), WireError> {
    VarInt(value)
        .encode(output)
        .map_err(|encode_error| WireError::of_frame(&encode_error))
}

pub(crate) fn read_var_int(
    input: &mut &[u8],
    error: impl FnOnce(&mcrs_minecraft_wire::Error) -> WireError,
) -> Result<i32, WireError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|decode_error| error(&decode_error))
}

pub(crate) fn put_length(output: &mut Vec<u8>, length: usize) -> Result<(), WireError> {
    put_var_int(
        output,
        i32::try_from(length).map_err(|_| WireError::TooLong)?,
    )
}

pub(crate) fn length(input: &mut &[u8]) -> Result<usize, WireError> {
    usize::try_from(read_var_int(input, WireError::of_frame)?).map_err(|_| WireError::Malformed)
}
