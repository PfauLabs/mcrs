#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrientationState {
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub body_yaw: f32,
}

impl OrientationState {
    #[must_use]
    pub fn same_bits(&self, other: &Self) -> bool {
        let bits = |state: &Self| {
            [state.yaw, state.pitch, state.head_yaw, state.body_yaw].map(f32::to_bits)
        };
        bits(self) == bits(other)
    }

    #[must_use]
    pub const fn facing(yaw: f32, pitch: f32) -> Self {
        Self {
            yaw,
            pitch,
            head_yaw: yaw,
            body_yaw: yaw,
        }
    }
}
