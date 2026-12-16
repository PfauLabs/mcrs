use glam::DVec3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intents {
    pub path: Option<PathIntent>,
    pub look: Option<LookIntent>,
    pub panic: Option<Panic>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathIntent {
    Walk { target: DVec3, speed_modifier: f32 },
    Clear,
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
