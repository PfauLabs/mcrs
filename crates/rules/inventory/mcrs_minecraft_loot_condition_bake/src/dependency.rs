use crate::member_kind::MemberKind;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Dependency {
    pub(crate) kind: MemberKind,
    pub(crate) index: usize,
    pub(crate) steps: usize,
}
