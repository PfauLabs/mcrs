use crate::record_method::MethodRecovery;

#[derive(Debug)]
pub struct RecordRead<T> {
    pub value: T,
    pub recovery: Option<MethodRecovery>,
}

impl<T> RecordRead<T> {
    pub(crate) fn new(value: T, recovery: Option<MethodRecovery>) -> Self {
        Self { value, recovery }
    }
}
