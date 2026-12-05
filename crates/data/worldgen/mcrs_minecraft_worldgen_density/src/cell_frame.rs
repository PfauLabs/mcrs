use std::mem;

#[repr(C)]
pub struct CellFrame {
    pub perms: *const u8,
    pub offsets: *const f64,
    pub gradients: *const f32,
    pub y_inputs: *const f32,
    pub xz_inputs: *const f32,
    pub scratch: *mut f32,
    pub out: *mut f32,
    pub y_octaves: *const u32,
    pub columns: i64,
    pub first_group: i64,
    pub end_group: i64,
    pub column_xz: *const f64,
    pub pitch: i64,
    pub octaves: *const u64,
}

impl CellFrame {
    pub(crate) const PERMS: i32 = field(mem::offset_of!(CellFrame, perms));
    pub(crate) const OFFSETS: i32 = field(mem::offset_of!(CellFrame, offsets));
    pub(crate) const GRADIENTS: i32 = field(mem::offset_of!(CellFrame, gradients));
    pub(crate) const Y_INPUTS: i32 = field(mem::offset_of!(CellFrame, y_inputs));
    pub(crate) const XZ_INPUTS: i32 = field(mem::offset_of!(CellFrame, xz_inputs));
    pub(crate) const SCRATCH: i32 = field(mem::offset_of!(CellFrame, scratch));
    pub(crate) const OUT: i32 = field(mem::offset_of!(CellFrame, out));
    pub(crate) const Y_OCTAVES: i32 = field(mem::offset_of!(CellFrame, y_octaves));
    pub(crate) const COLUMNS: i32 = field(mem::offset_of!(CellFrame, columns));
    pub(crate) const FIRST_GROUP: i32 = field(mem::offset_of!(CellFrame, first_group));
    pub(crate) const END_GROUP: i32 = field(mem::offset_of!(CellFrame, end_group));
    pub(crate) const COLUMN_XZ: i32 = field(mem::offset_of!(CellFrame, column_xz));
    pub(crate) const PITCH: i32 = field(mem::offset_of!(CellFrame, pitch));
    pub(crate) const OCTAVES: i32 = field(mem::offset_of!(CellFrame, octaves));
}

const fn field(offset: usize) -> i32 {
    offset as i32
}
