use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;

use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct CameraOrigin {
    pub section: IVec3,
    pub offset: Vec3,
}

impl CameraOrigin {
    pub fn of(eye: DVec3) -> Self {
        let section = (eye / SECTION_SIZE as f64).floor();
        Self {
            section: section.as_ivec3(),
            offset: (eye - section * SECTION_SIZE as f64).as_vec3(),
        }
    }

    pub fn eye(&self) -> DVec3 {
        self.section.as_dvec3() * SECTION_SIZE as f64 + self.offset.as_dvec3()
    }
}

pub fn clip_from_relative(clip_from_view: Mat4, rotation: Quat, offset: Vec3) -> Mat4 {
    clip_from_view * Mat4::from_rotation_translation(rotation, offset).inverse()
}

#[cfg(test)]
mod tests {
    use bevy::math::proj;
    use bevy::math::{DMat4, DVec3};

    use super::*;

    fn relative(origin: &CameraOrigin, block: IVec3) -> Vec3 {
        (block - origin.section * SECTION_SIZE as i32).as_vec3()
    }

    fn ndc(clip: Vec4) -> Vec2 {
        clip.xy() / clip.w
    }

    #[test]
    fn a_far_section_keeps_the_precision_an_absolute_f32_has_lost() {
        let eye = DVec3::new(30_000_000.5, 16_777_216.25, -30_000_000.5);
        let origin = CameraOrigin::of(eye);
        let far = (origin.section + IVec3::new(96, 0, -96)) * SECTION_SIZE as i32;
        let truth = (far.as_dvec3() - eye).as_vec3();

        assert_eq!(relative(&origin, far) - origin.offset, truth);
        assert_ne!(far.as_vec3() - eye.as_vec3(), truth);
    }

    #[test]
    fn the_relative_projection_survives_a_coordinate_f32_cannot_hold() {
        let eye = DVec3::new(30_000_000.9, 16_777_216.9, -30_000_000.9);
        let origin = CameraOrigin::of(eye);
        let block = (origin.section + IVec3::new(48, -4, -48)) * SECTION_SIZE as i32;
        let rotation =
            Quat::from_rotation_arc(Vec3::NEG_Z, (block.as_dvec3() - eye).normalize().as_vec3())
                * Quat::from_rotation_y(0.3);
        let clip_from_view = proj::perspective_infinite_reverse(1.4, 16.0 / 9.0, 0.05);

        let truth = ndc((clip_from_view.as_dmat4()
            * DMat4::from_rotation_translation(rotation.as_dquat(), eye).inverse()
            * block.as_dvec3().extend(1.0))
        .as_vec4());
        let relative = ndc(clip_from_relative(clip_from_view, rotation, origin.offset)
            * relative(&origin, block).extend(1.0));
        let absolute = ndc(clip_from_view
            * Mat4::from_rotation_translation(rotation, eye.as_vec3()).inverse()
            * block.as_vec3().extend(1.0));

        assert!(relative.distance(truth) < 1e-6, "{relative} {truth}");
        assert!(absolute.distance(truth) > 1e-3, "{absolute} {truth}");
    }
}
