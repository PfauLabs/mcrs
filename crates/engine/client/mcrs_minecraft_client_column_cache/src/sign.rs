use mcrs_minecraft_block::definition::Blocks;
use mcrs_voxel::BlockStateId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignFamily {
    Standing,
    Hanging,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignMount {
    Ground,
    Wall,
    Ceiling,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignBlock {
    pub family: SignFamily,
    pub mount: SignMount,
    pub angle: f32,
}

pub fn family_and_mount(path: &str) -> Option<(SignFamily, SignMount)> {
    if path.ends_with("_wall_hanging_sign") {
        Some((SignFamily::Hanging, SignMount::Wall))
    } else if path.ends_with("_hanging_sign") {
        Some((SignFamily::Hanging, SignMount::Ceiling))
    } else if path.ends_with("_wall_sign") {
        Some((SignFamily::Standing, SignMount::Wall))
    } else if path.ends_with("_sign") {
        Some((SignFamily::Standing, SignMount::Ground))
    } else {
        None
    }
}

pub fn yaw_of(facing: &str) -> Option<f32> {
    match facing {
        "south" => Some(0.0),
        "west" => Some(90.0),
        "north" => Some(180.0),
        "east" => Some(270.0),
        _ => None,
    }
}

pub fn sign_block(blocks: &Blocks, state: BlockStateId) -> Option<SignBlock> {
    let entry = blocks.owner(state)?;
    let (family, mount) = family_and_mount(entry.identifier.path())?;
    let text = |property: &str| Some(entry.value_of(state, property)?.to_text());
    let angle = match mount {
        SignMount::Wall => yaw_of(&text("facing")?)?,
        SignMount::Ground | SignMount::Ceiling => {
            f32::from(text("rotation")?.parse::<u8>().ok()?) * 22.5
        }
    };
    Some(SignBlock {
        family,
        mount,
        angle,
    })
}
