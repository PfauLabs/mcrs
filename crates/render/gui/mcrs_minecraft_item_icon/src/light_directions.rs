use std::f32::consts::PI;

use glam::{EulerRot, Mat3, Vec3};
use mcrs_minecraft_model_file::model_file::GuiLight;
use mcrs_minecraft_resource_set::light_factor::LEVEL_LIGHTS;

#[must_use]
pub(crate) fn light_directions(gui_light: GuiLight) -> [Vec3; 2] {
    let base = Mat3::from_euler(EulerRot::YXZ, -PI / 8.0, PI * 3.0 / 4.0, 0.0);
    let pose = match gui_light {
        GuiLight::Front => base,
        GuiLight::Side => {
            Mat3::from_diagonal(Vec3::new(1.0, -1.0, 1.0))
                * Mat3::from_euler(EulerRot::YXZ, 1.082_104_1, 3.237_585_8, 0.0)
                * base
        }
    };
    LEVEL_LIGHTS.map(|light| pose * light.normalize())
}
