use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use crate::body::{HOVERS, down_tag};

pub(crate) fn down(root: &mut NbtCompound) -> u64 {
    let mut tag = NbtTag::Compound(core::mem::replace(root, NbtCompound::new()));
    let dropped = down_tag(&HOVERS, &mut tag);
    if let NbtTag::Compound(compound) = tag {
        *root = compound;
    }
    dropped
}
