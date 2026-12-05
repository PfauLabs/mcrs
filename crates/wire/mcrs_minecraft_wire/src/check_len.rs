pub(crate) fn check_len(len: usize, max: usize) -> crate::Result<()> {
    if len > max {
        return Err(crate::ErrorKind::TooLong { len, max }.into());
    }
    Ok(())
}
