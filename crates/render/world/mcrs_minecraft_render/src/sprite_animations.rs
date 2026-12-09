use bevy::render::renderer::RenderQueue;

use super::Animation;
use mcrs_minecraft_render_layout::AnimationFrame;

use super::words::Words;

pub(crate) const TICKS_PER_SECOND: f64 = 20.0;

const UNWRITTEN: AnimationFrame = AnimationFrame {
    layer: u32::MAX,
    next: u32::MAX,
    blend: 0.0,
    _pad_12: 0,
};

impl Animation {
    fn at(&self, ticks: f64) -> AnimationFrame {
        let count = self.count.max(1);
        let elapsed = ticks / f64::from(self.frametime.max(1));
        let step = (elapsed as u64 % u64::from(count)) as u32;
        AnimationFrame {
            layer: self.first_layer + step,
            next: self.first_layer + (step + 1) % count,
            blend: if self.interpolate != 0 {
                elapsed.fract() as f32
            } else {
                0.0
            },
            _pad_12: 0,
        }
    }
}

#[derive(Default)]
pub(crate) struct SpriteAnimations {
    animations: Vec<Animation>,
    written: Vec<AnimationFrame>,
}

impl SpriteAnimations {
    pub fn replace(&mut self, animations: &[Animation]) {
        self.animations = animations.to_vec();
        self.written = vec![UNWRITTEN; animations.len()];
    }

    pub fn advance(&mut self, ticks: f64, frames: &Words, queue: &RenderQueue) {
        let mut changed = false;
        for (animation, written) in self.animations.iter().zip(&mut self.written) {
            let frame = animation.at(ticks);
            changed |= *written != frame;
            *written = frame;
        }
        if changed {
            frames.write(0, bytemuck::cast_slice(&self.written), queue);
        }
    }
}
