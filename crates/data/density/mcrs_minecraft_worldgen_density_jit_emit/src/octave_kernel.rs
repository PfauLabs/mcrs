pub(crate) const RECORD_WORDS: usize = 8;
pub(crate) const FREQUENCY: i32 = 0;
pub(crate) const PERM_OFFSET: i32 = 8;
pub(crate) const Y_OFFSET: i32 = 16;
pub(crate) const AMPLITUDE: i32 = 24;
pub(crate) const FIRST: i32 = 32;
pub(crate) const SLOT_OFFSET: i32 = 40;
pub(crate) const GUARD: i32 = 48;
pub(crate) const NOISE_OFFSET: i32 = 56;

pub(crate) const Y_ROW_WORDS: usize = 5;

pub(crate) struct OctaveRecord {
    pub(crate) frequency: f64,
    pub(crate) perm_offset: usize,
    pub(crate) y_offset: usize,
    pub(crate) amplitude: f32,
    pub(crate) first: bool,
    pub(crate) slot_offset: usize,
    pub(crate) guard: Option<i64>,
    pub(crate) noise_offset: usize,
}

impl OctaveRecord {
    pub(crate) fn words(&self) -> Option<[u64; RECORD_WORDS]> {
        Some([
            self.frequency.to_bits(),
            u64::try_from(self.perm_offset).ok()?,
            u64::try_from(self.y_offset).ok()?,
            u64::from(self.amplitude.to_bits()),
            u64::from(self.first),
            u64::try_from(self.slot_offset).ok()?,
            self.guard.unwrap_or(-1).cast_unsigned(),
            u64::try_from(self.noise_offset).ok()?,
        ])
    }
}
