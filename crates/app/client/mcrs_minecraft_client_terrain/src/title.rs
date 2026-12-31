use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureViewDescriptor, TextureViewDimension};
use bevy::render::renderer::RenderDevice;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use mcrs_minecraft_render::layered_image;
use mcrs_minecraft_render::texture_side;
use mcrs_minecraft_render_panorama::{CUBE_FACES, PanoramaImages, PanoramaPlugin};
use mcrs_minecraft_resource_pack::{PackError, PackFiles, RgbaImage};
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;

const FACES: [&str; 6] = [
    "minecraft/textures/gui/title/background/panorama_0.png",
    "minecraft/textures/gui/title/background/panorama_1.png",
    "minecraft/textures/gui/title/background/panorama_2.png",
    "minecraft/textures/gui/title/background/panorama_3.png",
    "minecraft/textures/gui/title/background/panorama_4.png",
    "minecraft/textures/gui/title/background/panorama_5.png",
];
const OVERLAY: &str = "minecraft/textures/gui/title/background/panorama_overlay.png";

pub struct TitlePanoramaPlugin;

impl Plugin for TitlePanoramaPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PanoramaPlugin).add_systems(
            Update,
            (
                start_load.run_if(resource_added::<ActiveResourceSet>),
                finish_load.run_if(resource_exists::<PanoramaLoad>),
            ),
        );
    }
}

#[derive(Resource)]
struct PanoramaLoad(Task<Decoded>);

struct Decoded {
    cube: Image,
    overlay: Image,
    errors: Vec<PackError>,
}

fn start_load(
    pack: Res<ActiveResourceSet>,
    device: Option<Res<RenderDevice>>,
    mut commands: Commands,
) {
    let limit = texture_side(device.as_deref());
    let pack = pack.clone();
    commands.insert_resource(PanoramaLoad(
        AsyncComputeTaskPool::get().spawn(async move { decode(pack.files(), limit) }),
    ));
}

fn finish_load(
    mut load: ResMut<PanoramaLoad>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    if let Some(decoded) = check_ready(&mut load.0) {
        commands.remove_resource::<PanoramaLoad>();
        for error in &decoded.errors {
            warn!("the title panorama shows the missing texture: {error}");
        }
        commands.insert_resource(PanoramaImages {
            cube: images.add(decoded.cube),
            overlay: images.add(decoded.overlay),
        });
    }
}

fn decode(files: &PackFiles, limit: u32) -> Decoded {
    let mut errors = Vec::new();
    let mut read = |path: &str| {
        files.image_within(path, limit).unwrap_or_else(|error| {
            errors.push(error);
            RgbaImage::missing()
        })
    };
    let cube = cube(FACES.map(&mut read));
    let RgbaImage {
        rgba,
        width,
        height,
    } = read(OVERLAY);
    Decoded {
        cube,
        overlay: layered_image((width, height), 1, rgba, ImageSampler::linear()),
        errors,
    }
}

fn cube(faces: [RgbaImage; 6]) -> Image {
    let [first, ..] = &faces;
    let side = first.width;
    let whole = faces
        .iter()
        .all(|face| (face.width, face.height) == (side, side));
    let faces = if whole {
        faces
    } else {
        std::array::from_fn(|_| RgbaImage::missing())
    };
    let [RgbaImage { width: side, .. }, ..] = faces;
    let data = CUBE_FACES
        .iter()
        .filter_map(|&face| faces.get(face))
        .flat_map(|face| face.rgba.iter().copied())
        .collect();
    let mut cube = layered_image((side, side), 6, data, ImageSampler::linear());
    cube.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    cube
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(index: usize, width: u32, height: u32) -> RgbaImage {
        RgbaImage {
            rgba: [index as u8, 0, 0, 255].repeat((width * height) as usize),
            width,
            height,
        }
    }

    #[test]
    fn cube_layers_hold_the_faces_in_cube_order() {
        let cube = cube(std::array::from_fn(|index| face(index, 1, 1)));

        let layers: Vec<u8> = cube.data.unwrap().chunks(4).map(|pixel| pixel[0]).collect();
        assert_eq!(layers, [1, 3, 4, 5, 0, 2]);
        assert_eq!(
            cube.texture_view_descriptor.unwrap().dimension,
            Some(TextureViewDimension::Cube)
        );
    }

    #[test]
    fn faces_that_are_not_square_or_differ_in_size_all_show_the_missing_texture() {
        let missing = RgbaImage::missing().rgba.repeat(6);
        for faces in [
            std::array::from_fn(|index| face(index, 2, 1)),
            std::array::from_fn(|index| face(index, 1 + index as u32 / 5, 1 + index as u32 / 5)),
        ] {
            assert!(cube(faces).data.unwrap() == missing);
        }
    }
}
