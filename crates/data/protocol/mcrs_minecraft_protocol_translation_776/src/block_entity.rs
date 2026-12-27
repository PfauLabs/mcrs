use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use crate::body::{HOVERS, Way, down_tag, walk_compound};

pub(crate) fn down(root: &mut NbtCompound) -> u64 {
    let mut tag = NbtTag::Compound(core::mem::replace(root, NbtCompound::new()));
    let dropped = down_tag(&HOVERS, &mut tag);
    if let NbtTag::Compound(compound) = tag {
        *root = compound;
    }
    dropped
}

pub(crate) fn up(root: &mut NbtCompound) {
    walk_compound(root, Way::Up);
    let mut tag = NbtTag::Compound(core::mem::replace(root, NbtCompound::new()));
    HOVERS.up_forms(&mut tag);
    if let NbtTag::Compound(compound) = tag {
        *root = compound;
    }
}
