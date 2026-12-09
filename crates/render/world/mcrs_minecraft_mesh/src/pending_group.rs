use mcrs_minecraft_mesh_format::{DrawKind, Group};

pub(crate) struct PendingGroup {
    pub(crate) kind: DrawKind,
    pub(crate) group: Group,
}
