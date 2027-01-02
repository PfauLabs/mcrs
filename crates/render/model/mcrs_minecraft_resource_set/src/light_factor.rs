use bevy::math::Vec3;

pub const LEVEL_LIGHTS: [Vec3; 2] = [Vec3::new(0.2, 1.0, -0.7), Vec3::new(-0.2, 1.0, 0.7)];

#[must_use]
pub fn light_factor(normal: Vec3, lights: [Vec3; 2]) -> f32 {
    let [first, second] = lights;
    let diffuse = normal.dot(first).max(0.0) + normal.dot(second).max(0.0);
    (diffuse * 0.6 + 0.4).min(1.0)
}
