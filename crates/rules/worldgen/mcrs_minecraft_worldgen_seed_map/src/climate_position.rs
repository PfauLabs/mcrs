use core::f64::consts::TAU;
use glam::IVec3;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::BlockPos;

const DISTANCE_WEIGHT: i64 = 4_194_304;

#[derive(Clone, Copy)]
struct Search {
    ring_spacing: u16,
    rings: u16,
}

const SEARCHES: [Search; 2] = [
    Search {
        ring_spacing: 512,
        rings: 4,
    },
    Search {
        ring_spacing: 32,
        rings: 16,
    },
];

#[must_use]
pub fn climate_position(router: &NoiseRouter) -> BlockPos {
    let mut ws = Workspace::default();
    let mut values = Vec::new();
    let mut score = |x: i32, z: i32| {
        let sample = IVec3::new(x & !3, 0, z & !3);
        let distance = router.spawn_target_distance(&mut ws, sample, &mut values)?;
        let (x, z) = (i64::from(x), i64::from(z));
        Some(
            distance
                .saturating_mul(DISTANCE_WEIGHT)
                .saturating_add((x * x).saturating_add(z * z)),
        )
    };
    let mut best = BlockPos::new(0, 0, 0);
    let Some(mut best_score) = score(best.x, best.z) else {
        return best;
    };
    for search in SEARCHES {
        let centre = best;
        for ring in 1..=search.rings {
            let radius = f64::from(search.ring_spacing) * f64::from(ring);
            let step = 1.0 / f32::from(ring);
            let mut angle = 0.0f32;
            while f64::from(angle) <= TAU {
                let (sin, cos) = f64::from(angle).sin_cos();
                let x = centre.x.wrapping_add((radius * sin) as i32);
                let z = centre.z.wrapping_add((radius * cos) as i32);
                if let Some(candidate) = score(x, z)
                    && candidate < best_score
                {
                    best_score = candidate;
                    best = BlockPos::new(x, 0, z);
                }
                angle += step;
            }
        }
    }
    best
}
