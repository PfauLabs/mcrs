impl From<crate::error::ReadError> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(error: crate::error::ReadError) -> Self {
        use crate::error::ReadError;
        use mcrs_minecraft_wire::ErrorKind;
        match error {
            ReadError::UnexpectedEnd => ErrorKind::UnexpectedEnd,
            ReadError::TooDeep => ErrorKind::TooDeep {
                max: crate::error::MAX_DEPTH,
            },
            ReadError::NegativeLength(length) => ErrorKind::NegativeLength(length),
            ReadError::UnknownKind(tag) => ErrorKind::UnknownTag {
                ty: "NBT kind",
                tag: tag.into(),
            },
            ReadError::EndRoot => ErrorKind::Invalid("a network NBT tag must not be TAG_End"),
            ReadError::RootKind(_) => {
                ErrorKind::Invalid("the root of a file NBT is not a compound")
            }
            ReadError::EndList(_) => ErrorKind::Invalid("a list of TAG_End has a length above 0"),
            ReadError::TooLarge => ErrorKind::Invalid("an NBT list or compound is too large"),
            ReadError::Budget => ErrorKind::Invalid("the network NBT exceeds its budget"),
        }
        .into()
    }
}

impl From<crate::error::MalformedString> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(_: crate::error::MalformedString) -> Self {
        mcrs_minecraft_wire::ErrorKind::InvalidUtf8.into()
    }
}
