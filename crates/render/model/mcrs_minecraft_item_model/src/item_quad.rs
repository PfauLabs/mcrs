use bevy::math::{DVec3, Vec3};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_model_file::face_bake::{self, VariantTransform};
use mcrs_minecraft_model_file::face_bake_error::FaceBakeError;
use mcrs_minecraft_model_file::model_file::{Element, FaceEntry};

use mcrs_minecraft_resource_set::sprite_atlas::SpriteAtlas;

#[derive(Debug, Clone)]
pub struct ItemQuad {
    pub positions: [Vec3; 4],
    pub uvs: [[f32; 2]; 4],
    pub dir: Direction,
    pub normal: Vec3,
    pub sprite: u16,
    pub atlas: SpriteAtlas,
    pub tint: Option<u32>,
}

pub(crate) fn element_quads(
    element: Element,
    sprite: u16,
    atlas: SpriteAtlas,
) -> Result<Vec<ItemQuad>, FaceBakeError> {
    let faces = face_bake::bake_elements(&[element], VariantTransform::default())?;
    Ok(faces
        .into_iter()
        .map(|face| ItemQuad {
            positions: face.positions,
            uvs: face.uvs,
            dir: face.direction,
            normal: face.direction.normal().as_vec3(),
            sprite,
            atlas,
            tint: face.tint,
        })
        .collect())
}

pub(crate) fn plain_element(from: DVec3, to: DVec3, faces: [Option<FaceEntry>; 6]) -> Element {
    Element {
        from,
        to,
        rotation: None,
        faces,
        shade_direction_override: None,
        light_emission: 0,
    }
}
