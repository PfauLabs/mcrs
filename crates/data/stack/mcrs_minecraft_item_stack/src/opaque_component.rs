use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpaqueComponent {
    pub type_id: u16,
    pub value: Vec<u8>,
}
