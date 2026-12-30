pub const SHARED_FLAGS: u8 = 0;
pub const AIR_SUPPLY: u8 = 1;
pub const CUSTOM_NAME: u8 = 2;
pub const NAME_VISIBLE: u8 = 3;
pub const NO_GRAVITY: u8 = 5;
pub const POSE: u8 = 6;
pub const TICKS_FROZEN: u8 = 7;
pub const LIVING_FLAGS: u8 = 8;
pub const HEALTH: u8 = 9;
pub const SLEEPING_POSITION: u8 = 14;
pub const PLAYER_MAIN_ARM: u8 = 15;
pub const PLAYER_SKIN_PARTS: u8 = 16;
pub const MOB_FLAGS: u8 = 15;
pub const CLIMB_FLAGS: u8 = 16;
pub const BABY: u8 = 16;
pub const AGE_LOCKED: u8 = 17;
pub const PLAYER_ABSORPTION: u8 = 17;
pub const TAME_FLAGS: u8 = 18;
pub const PIGLIN_BABY: u8 = 17;
pub const PIG_VARIANT: u8 = 19;
pub const SHEEP_WOOL: u8 = 18;
pub const FROG_VARIANT: u8 = 18;
pub const PHANTOM_SIZE: u8 = 16;
pub const CUBE_SIZE: u8 = 18;
pub const HORSE_FLAGS: u8 = 18;
pub const CAMEL_LAST_POSE_TICK: u8 = 20;
pub const SHULKER_ATTACH_FACE: u8 = 16;
pub const SHULKER_PEEK: u8 = 17;
pub const POLAR_BEAR_STANDING: u8 = 18;
pub const PUFFERFISH_STATE: u8 = 17;
pub const SALMON_SIZE: u8 = 17;
pub const SNIFFER_STATE: u8 = 18;
pub const WOLF_ANGER_END: u8 = 22;

pub const MOB_FLAG_NO_AI: i8 = 1 << 0;
pub const MOB_FLAG_LEFT_HANDED: i8 = 1 << 1;
pub const CLIMB_FLAG: u8 = 1 << 0;

pub const SHEEP_WOOL_SHEARED: i8 = 1 << 4;

pub const DISPLAY_INTERPOLATION_START: u8 = 8;
pub const DISPLAY_INTERPOLATION_DURATION: u8 = 9;
pub const DISPLAY_TELEPORT_DURATION: u8 = 10;
pub const DISPLAY_TRANSLATION: u8 = 11;
pub const DISPLAY_SCALE: u8 = 12;
pub const DISPLAY_LEFT_ROTATION: u8 = 13;
pub const DISPLAY_RIGHT_ROTATION: u8 = 14;
pub const DISPLAY_BILLBOARD: u8 = 15;
pub const DISPLAY_BRIGHTNESS: u8 = 16;
pub const DISPLAY_VIEW_RANGE: u8 = 17;
pub const DISPLAY_SHADOW_RADIUS: u8 = 18;
pub const DISPLAY_SHADOW_STRENGTH: u8 = 19;
pub const DISPLAY_CULLING_WIDTH: u8 = 20;
pub const DISPLAY_CULLING_HEIGHT: u8 = 21;
pub const DISPLAY_OUTLINE_COLOR: u8 = 22;
pub const BLOCK_DISPLAY_BLOCK: u8 = 23;
pub const ITEM_DISPLAY_ITEM: u8 = 23;
pub const ITEM_DISPLAY_CONTEXT: u8 = 24;
pub const TEXT_DISPLAY_TEXT: u8 = 23;
pub const TEXT_DISPLAY_LINE_WIDTH: u8 = 24;
pub const TEXT_DISPLAY_BACKGROUND: u8 = 25;
pub const TEXT_DISPLAY_OPACITY: u8 = 26;
pub const TEXT_DISPLAY_FLAGS: u8 = 27;

pub const INTERACTION_WIDTH: u8 = 8;
pub const INTERACTION_HEIGHT: u8 = 9;
pub const INTERACTION_RESPONSE: u8 = 10;
pub const ITEM_FRAME_FRONT: u8 = 8;
pub const ITEM_FRAME_ITEM: u8 = 9;
pub const ITEM_FRAME_ROTATION: u8 = 10;
pub const ARMOR_STAND_FLAGS: u8 = 15;
pub const ARMOR_STAND_HEAD: u8 = 16;
pub const ARMOR_STAND_BODY: u8 = 17;
pub const ARMOR_STAND_LEFT_ARM: u8 = 18;
pub const ARMOR_STAND_RIGHT_ARM: u8 = 19;
pub const ARMOR_STAND_LEFT_LEG: u8 = 20;
pub const ARMOR_STAND_RIGHT_LEG: u8 = 21;

pub const ARMOR_STAND_FLAG_SMALL: u8 = 1 << 0;
pub const ARMOR_STAND_FLAG_ARMS: u8 = 1 << 2;
pub const ARMOR_STAND_FLAG_NO_BASE_PLATE: u8 = 1 << 3;
pub const ARMOR_STAND_FLAG_MARKER: u8 = 1 << 4;

pub const SHARED_FLAG_ON_FIRE: u8 = 1 << 0;
pub const SHARED_FLAG_SHIFT: u8 = 1 << 1;
pub const SHARED_FLAG_SPRINT: u8 = 1 << 3;
pub const SHARED_FLAG_SWIMMING: u8 = 1 << 4;
pub const SHARED_FLAG_INVISIBLE: u8 = 1 << 5;
pub const SHARED_FLAG_GLOWING: u8 = 1 << 6;
pub const SHARED_FLAG_FALL_FLYING: u8 = 1 << 7;

pub const LIVING_FLAG_USING_ITEM: u8 = 1 << 0;
pub const LIVING_FLAG_SPIN_ATTACK: u8 = 1 << 2;

pub const TAME_FLAG_SITTING: u8 = 1 << 0;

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
