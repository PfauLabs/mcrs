pub mod slots {
    use std::ops::Range;

    pub const ARMOR_HEAD: u16 = 5;
    pub const ARMOR_CHEST: u16 = 6;
    pub const ARMOR_LEGS: u16 = 7;
    pub const ARMOR_FEET: u16 = 8;
    pub const HOTBAR: Range<u16> = 36..45;
    pub const OFFHAND: u16 = 45;

    pub const fn held(selected: u8) -> u16 {
        HOTBAR.start + selected as u16
    }
}

pub const LAST_HOTBAR_SLOT: u8 = (slots::HOTBAR.end - slots::HOTBAR.start - 1) as u8;
