use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intents {
    pub path: Option<PathIntent>,
    pub look: Option<LookIntent>,
    pub panic: Option<Panic>,
    pub target: Option<TargetIntent>,
    pub alert: Option<AlertIntent>,
    pub universal_anger: Option<UniversalAngerIntent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetIntent {
    Set(EntityUuid),
    Clear,
}

impl TargetIntent {
    #[must_use]
    pub const fn target(self) -> Option<EntityUuid> {
        match self {
            Self::Set(target) => Some(target),
            Self::Clear => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertIntent {
    pub attacker: EntityUuid,
    pub range: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniversalAngerIntent {
    pub others_within: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathIntent {
    Go(PathOrder),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PathOrder {
    pub target: PathTarget,
    pub reach: u32,
    pub length: Option<u32>,
    pub speed_modifier: f32,
}

impl PathOrder {
    #[must_use]
    pub const fn to(target: PathTarget) -> Self {
        Self {
            target,
            reach: 1,
            length: None,
            speed_modifier: 1.0,
        }
    }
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
