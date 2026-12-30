#[derive(Debug)]
pub enum Backing<D> {
    None,
    ReadOnly(D),
    ReadWrite(D),
}

impl<D> Backing<D> {
    pub(crate) fn reader(&mut self) -> Option<&mut D> {
        match self {
            Self::None => None,
            Self::ReadOnly(disk) | Self::ReadWrite(disk) => Some(disk),
        }
    }

    pub(crate) fn writer(&mut self) -> Option<&mut D> {
        match self {
            Self::None | Self::ReadOnly(_) => None,
            Self::ReadWrite(disk) => Some(disk),
        }
    }
}
