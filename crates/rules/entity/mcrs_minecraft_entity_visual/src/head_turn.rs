use mcrs_minecraft_trig as trig;

const HEAD_TURN_TICKS: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeadTurn {
    target: f32,
    ticks_left: u8,
}

impl HeadTurn {
    pub fn start(&mut self, target: f32) {
        self.start_within(target, HEAD_TURN_TICKS);
    }

    pub fn start_within(&mut self, target: f32, ticks: u8) {
        self.target = target;
        self.ticks_left = ticks;
    }

    pub(crate) fn step(&mut self, head_yaw: f32) -> f32 {
        if self.ticks_left == 0 {
            return head_yaw;
        }
        let next =
            head_yaw + trig::wrap_degrees(self.target - head_yaw) / f32::from(self.ticks_left);
        self.ticks_left -= 1;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_reaches_the_target_in_three_equal_ticks() {
        let mut turn = HeadTurn::default();
        turn.start(-150.0);
        let mut head = 150.0;
        let mut seen = Vec::new();
        for _ in 0..4 {
            head = turn.step(head);
            seen.push(trig::wrap_degrees(head));
        }
        let expected = [170.0, -170.0, -150.0, -150.0];
        for (seen, expected) in seen.iter().zip(expected) {
            assert!((seen - expected).abs() < 1e-4, "{seen} != {expected}");
        }
    }
}
