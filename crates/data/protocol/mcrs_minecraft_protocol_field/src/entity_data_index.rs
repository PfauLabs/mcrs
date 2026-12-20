pub const SHARED_FLAGS: u8 = 0;
pub const CUSTOM_NAME: u8 = 2;
pub const NAME_VISIBLE: u8 = 3;
pub const NO_GRAVITY: u8 = 5;
pub const POSE: u8 = 6;
pub const TICKS_FROZEN: u8 = 7;
pub const LIVING_FLAGS: u8 = 8;
pub const HEALTH: u8 = 9;
pub const SLEEPING_POSITION: u8 = 14;
pub const MOB_FLAGS: u8 = 15;
pub const BABY: u8 = 16;
pub const AGE_LOCKED: u8 = 17;
pub const PLAYER_ABSORPTION: u8 = 17;
pub const TAME_FLAGS: u8 = 18;

pub const MOB_FLAG_NO_AI: i8 = 1 << 0;
pub const MOB_FLAG_LEFT_HANDED: i8 = 1 << 1;

pub const SHARED_FLAG_SHIFT: u8 = 1 << 1;
pub const SHARED_FLAG_SPRINT: u8 = 1 << 3;

pub const ITEM_DISPLAY_CONTEXT_773: u8 = 24;
pub const COPPER_GOLEM_WEATHERING_773: u8 = 16;
pub const MANNEQUIN_PROFILE_773: u8 = 17;
pub const MANNEQUIN_IMMOVABLE_773: u8 = 18;
pub const MANNEQUIN_DESCRIPTION_773: u8 = 19;
pub const PLAYER_LEFT_SHOULDER_773: u8 = 19;
pub const PLAYER_RIGHT_SHOULDER_773: u8 = 20;

pub const BEE_ANGER_END_774: u8 = 18;
pub const WOLF_ANGER_END_774: u8 = 21;

pub const CUBE_SIZE_775: u8 = 16;
pub const CUBE_SIZE_776: u8 = 18;
pub const CUBE_REMOVED_776: [u8; 4] = [16, 17, 19, 20];

pub const CUSHION_WIDTH_INDEX: u8 = 8;
pub const CUSHION_HEIGHT_INDEX: u8 = 9;
pub const CUSHION_RESPONSE_INDEX: u8 = 10;

pub const ZOMBIE_FROSTBITE_CONVERSION_777: u8 = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexMove {
    pub from: u8,
    pub to: u8,
}

impl IndexMove {
    #[must_use]
    pub fn apply(moves: &[Self], index: u8) -> u8 {
        moves
            .iter()
            .find(|row| row.from == index)
            .map_or(index, |row| row.to)
    }
}

pub const PLAYER_MOVES_772: [IndexMove; 4] = [
    IndexMove { from: 15, to: 18 },
    IndexMove { from: 16, to: 17 },
    IndexMove { from: 17, to: 15 },
    IndexMove { from: 18, to: 16 },
];

pub const MANNEQUIN_MOVES_772: [IndexMove; 2] = [
    IndexMove { from: 15, to: 18 },
    IndexMove { from: 16, to: 17 },
];
