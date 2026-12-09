use crate::method_recovery::MethodRecovery;

#[derive(Debug)]
#[non_exhaustive]
pub struct RecordRead<T> {
    pub value: T,
    pub recovery: Option<MethodRecovery>,
}

impl<T> RecordRead<T> {
    pub(crate) fn new(value: T, recovery: Option<MethodRecovery>) -> Self {
        Self { value, recovery }
    }
}
