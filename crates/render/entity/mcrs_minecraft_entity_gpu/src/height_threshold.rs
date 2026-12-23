use crate::frame_uniform::FULL_RIG_HEIGHT;

pub const FULL_RIG_CAP: u32 = 75_000;

const MAX_HEIGHT: f32 = 16384.0;
const HEADROOM: f32 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeightThreshold {
    pixels: f32,
}

impl Default for HeightThreshold {
    fn default() -> Self {
        Self {
            pixels: FULL_RIG_HEIGHT,
        }
    }
}

impl HeightThreshold {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn pixels(self) -> f32 {
        self.pixels
    }

    pub fn update(&mut self, demand: f32) {
        if !(HEADROOM..=1.0).contains(&demand) {
            self.pixels = (self.pixels * demand.sqrt()).clamp(FULL_RIG_HEIGHT, MAX_HEIGHT);
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_entity_library::Capacities;

    use super::*;
    use crate::counts_readback::EntityFrameCounts;

    #[test]
    fn the_threshold_follows_the_resource_with_the_largest_demand() {
        let capacities = Capacities {
            full_rigs: 100,
            bones: 1600,
            faces: 9600,
        };
        let mut threshold = HeightThreshold::new();
        for (full_rigs, refused, wanted_bones, wanted_faces, pixels) in [
            (100, 300, 1600, 9600, 24.0),
            (90, 0, 400, 2400, 24.0),
            (25, 0, 400, 2400, 12.0),
            (20, 5, 6400, 2400, 24.0),
            (25, 0, 1600, 2400, 24.0),
            (20, 5, 400, 38_400, 48.0),
            (25, 0, 400, 9600, 48.0),
            (25, 0, 400, 2400, 24.0),
            (0, 0, 0, 0, FULL_RIG_HEIGHT),
        ] {
            let counts = EntityFrameCounts {
                full_rigs,
                refused,
                wanted_bones,
                wanted_faces,
                ..EntityFrameCounts::default()
            };
            threshold.update(counts.largest_demand(capacities));
            assert_eq!(threshold.pixels(), pixels, "{counts:?}");
        }
    }
}
