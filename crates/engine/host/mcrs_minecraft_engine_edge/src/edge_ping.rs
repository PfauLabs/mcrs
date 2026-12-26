const KIND_MASK: i32 = !0xFFFF;

const SCENERY: i32 = 0x5CE4_0000;

const PROBE: i32 = 0x5CE5_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgePing {
    Scenery,
    Probe,
}

impl EdgePing {
    pub(crate) fn of(id: i32) -> Option<Self> {
        match id & KIND_MASK {
            SCENERY => Some(Self::Scenery),
            PROBE => Some(Self::Probe),
            _ => None,
        }
    }

    pub(crate) fn id(self, tick: u32) -> i32 {
        let kind = match self {
            Self::Scenery => SCENERY,
            Self::Probe => PROBE,
        };
        kind | (tick.cast_signed() & !KIND_MASK)
    }
}

pub(crate) fn ping_tick(id: i32, now: u32) -> u32 {
    let age = now.wrapping_sub(id.cast_unsigned()) & (!KIND_MASK).cast_unsigned();
    now.wrapping_sub(age)
}
