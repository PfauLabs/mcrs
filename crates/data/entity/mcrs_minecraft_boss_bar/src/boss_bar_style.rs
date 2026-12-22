use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Encode, Decode)]
pub enum BossBarStyle {
    Progress,
    Notched6,
    Notched10,
    Notched12,
    Notched20,
}
