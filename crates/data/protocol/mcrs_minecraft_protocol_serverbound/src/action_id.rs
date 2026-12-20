use mcrs_minecraft_protocol_field::player::PlayerAction;

pub const INTERACT_774: i32 = 0;
pub const ATTACK_774: i32 = 1;
pub const INTERACT_AT_774: i32 = 2;

pub const DROP_STACK_776: i32 = 3;
pub const DROP_ITEM_776: i32 = 4;
pub const LAST_ACTION_776: i32 = 6;
pub const SIGN_BACK_776: i32 = 0;
pub const SIGN_FRONT_776: i32 = 1;

pub const SWAP_ITEM_WITH_OFFHAND_777: i32 = 7;
pub const STAB_777: i32 = 8;

pub const SWAP_ITEM_WITH_OFFHAND_778: i32 = PlayerAction::SwapItemWithOffhand as i32;
pub const STAB_778: i32 = PlayerAction::Stab as i32;
