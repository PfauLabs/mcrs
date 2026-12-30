use mcrs_minecraft_core::{Direction, Rotation};
use mcrs_voxel::BlockStateId;

use crate::block_schema::PropertyValue;
use crate::definition::BlockEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChestType {
    Single,
    Left,
    Right,
}

impl ChestType {
    pub const ALL: [ChestType; 3] = [ChestType::Single, ChestType::Left, ChestType::Right];

    pub const fn name(self) -> &'static str {
        match self {
            ChestType::Single => "single",
            ChestType::Left => "left",
            ChestType::Right => "right",
        }
    }

    pub const fn other(self) -> Self {
        match self {
            ChestType::Single => ChestType::Single,
            ChestType::Left => ChestType::Right,
            ChestType::Right => ChestType::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chest {
    pub facing: Direction,
    pub kind: ChestType,
}

impl Chest {
    pub fn of(entry: &BlockEntry, state: BlockStateId) -> Option<Self> {
        let text = |property| match entry.value_of(state, property)? {
            PropertyValue::Str(value) => Some(value),
            _ => None,
        };
        let facing = Direction::from_name(text("facing")?)?;
        let own = text("type")?;
        let kind = ChestType::ALL
            .into_iter()
            .find(|kind| kind.name() == &**own)?;
        ChestType::ALL
            .into_iter()
            .all(|kind| entry.with_text(state, "type", kind.name()).is_some())
            .then_some(Self { facing, kind })
    }

    pub fn partner_direction(self) -> Option<Direction> {
        let clockwise = Rotation::Clockwise90.rotate(self.facing);
        match self.kind {
            ChestType::Single => None,
            ChestType::Left => Some(clockwise),
            ChestType::Right => Some(clockwise.opposite()),
        }
    }
}
