use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intents {
    pub path: Option<PathIntent>,
    pub look: Option<LookIntent>,
    pub panic: Option<Panic>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathIntent {
    Navigate(PathOrder),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathOrder {
    pub target: PathTarget,
    pub reach: u32,
    pub length: Option<u32>,
    pub speed_modifier: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathTarget {
    Block(BlockPos),
    Entity(EntityUuid),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LookIntent {
    At {
        point: DVec3,
        turn_speed: Option<f32>,
        pitch_limit: Option<f32>,
        hold: u8,
    },
    Around {
        cos: f32,
        sin: f32,
    },
    EndAround,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Panic {
    #[default]
    Calm,
    Panicking,
}
