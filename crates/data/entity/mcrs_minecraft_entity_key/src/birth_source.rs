use mcrs_voxel::BlockPos;

use crate::EntityUuid;
use crate::entity_uuid::mix;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BirthSource {
    Command { spawn: BlockPos, source: BlockPos },
    Block(BlockPos),
    Entity(EntityUuid),
    Plugin(u64),
}

impl BirthSource {
    #[must_use]
    pub fn uuid(&self, world_seed: u64, dimension: &str, tick: u64, sequence: u32) -> EntityUuid {
        let mut lanes = Lanes::new();
        lanes.push(world_seed);
        lanes.push(dimension.len() as u64);
        for chunk in dimension.as_bytes().chunks(8) {
            let mut bytes = [0; 8];
            for (slot, byte) in bytes.iter_mut().zip(chunk) {
                *slot = *byte;
            }
            lanes.push(u64::from_le_bytes(bytes));
        }
        lanes.push(tick);
        lanes.push(self.kind());
        for word in self.words() {
            lanes.push(word);
        }
        lanes.push(u64::from(sequence));
        let Lanes { high, low } = lanes;
        let hash = u128::from(mix(high)) << 64 | u128::from(mix(low ^ high));
        EntityUuid::from_u128(hash & !(0xF << 76) & !(0x3 << 62) | 0x4 << 76 | 0x2 << 62)
    }

    pub(crate) const fn kind(&self) -> u64 {
        match self {
            Self::Command { .. } => 2,
            Self::Block(_) => 4,
            Self::Entity(_) => 5,
            Self::Plugin(_) => 6,
        }
    }

    pub(crate) fn words(&self) -> [u64; 4] {
        let [first, second] = match *self {
            Self::Command { spawn, source } => [block(spawn), block(source)],
            Self::Block(pos) => [block(pos), 0],
            Self::Entity(parent) => [parent.as_u128(), 0],
            Self::Plugin(name_hash) => [u128::from(name_hash), 0],
        };
        [
            (first >> 64) as u64,
            first as u64,
            (second >> 64) as u64,
            second as u64,
        ]
    }
}

fn block(pos: BlockPos) -> u128 {
    u128::from(pos.y.cast_unsigned()) << 64
        | u128::from(pos.z.cast_unsigned()) << 32
        | u128::from(pos.x.cast_unsigned())
}

struct Lanes {
    high: u64,
    low: u64,
}

impl Lanes {
    fn new() -> Self {
        Self {
            high: 0x243F_6A88_85A3_08D3,
            low: 0x1319_8A2E_0370_7344,
        }
    }

    fn push(&mut self, word: u64) {
        self.high = mix(self.high ^ word);
        self.low = mix(self.low ^ word.rotate_left(32)).wrapping_add(self.high);
    }
}
