use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct MoveRules {
    pub speed_factor: f32,
    pub sprint: Lever,
    pub jump: Lever,
    pub pose: Option<Pose>,
}

impl Default for MoveRules {
    fn default() -> Self {
        Self {
            speed_factor: 1.0,
            sprint: Lever::Free,
            jump: Lever::Free,
            pose: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lever {
    #[default]
    Free,
    Forced,
    Blocked,
}
