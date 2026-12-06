use super::state::SelectorResult;
use mcrs_command_reader::{BoolArgument, Reader, StringArgument};

pub(crate) fn read_map(
    reader: &mut Reader<'_>,
    key: fn(&mut Reader<'_>) -> SelectorResult<()>,
    value: fn(&mut Reader<'_>) -> SelectorResult<()>,
) -> SelectorResult<bool> {
    reader.expect('{')?;
    reader.skip_whitespace();
    let mut empty = true;
    while reader.peek().is_some() && reader.peek() != Some('}') {
        empty = false;
        reader.skip_whitespace();
        key(reader)?;
        reader.skip_whitespace();
        reader.expect('=')?;
        reader.skip_whitespace();
        value(reader)?;
        reader.skip_whitespace();
        reader.accept(',');
    }
    reader.expect('}')?;
    Ok(empty)
}

pub(crate) fn read_unquoted_key(reader: &mut Reader<'_>) -> SelectorResult<()> {
    StringArgument::Word.read(reader)?;
    Ok(())
}

pub(crate) fn read_progress(reader: &mut Reader<'_>) -> SelectorResult<()> {
    let read_bool = |reader: &mut Reader<'_>| BoolArgument::read(reader).map(drop);
    if reader.peek() == Some('{') {
        read_map(reader, read_unquoted_key, read_bool).map(drop)
    } else {
        read_bool(reader)
    }
}
