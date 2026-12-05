use mcrs_minecraft_noise::jmath::mul_add;
use mcrs_minecraft_numeric::max_f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistanceMetric {
    Euclidean,
    EuclideanSquared,
    Manhattan,
    Chebyshev,
}

impl DistanceMetric {
    #[inline]
    fn length_squared(dx: f32, dy: f32, dz: f32) -> f32 {
        mul_add(dz, dz, mul_add(dy, dy, dx * dx))
    }

    #[inline]
    pub fn compute(self, dx: f32, dy: f32, dz: f32) -> f32 {
        match self {
            Self::Euclidean => Self::length_squared(dx, dy, dz).sqrt(),
            Self::EuclideanSquared => Self::length_squared(dx, dy, dz),
            Self::Manhattan => dx.abs() + dy.abs() + dz.abs(),
            Self::Chebyshev => max_f32(max_f32(dx.abs(), dy.abs()), dz.abs()),
        }
    }
}
