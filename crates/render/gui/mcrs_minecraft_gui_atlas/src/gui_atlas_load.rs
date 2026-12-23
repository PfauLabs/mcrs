use crate::gui_atlas_layout::GuiAtlasLayout;
use crate::gui_images::GuiImages;
use crate::gui_sprite_id::GuiSpriteId;
use crate::gui_texture_id::GuiTextureId;
use crate::sprite::{GuiSprite, Scaling};
use crate::stitch_request::{StitchRequest, StitchRequests};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::{IRect, IVec2, UVec2};
use bevy::prelude::*;
use mcrs_minecraft_font::{CELL, COLUMNS, Font, MISSING_GLYPH_SIZE, ROWS, missing_glyph_pixels};
use mcrs_minecraft_resource_pack::{ImageSheet, PackFiles, RgbaImage};
use std::collections::HashMap;
use wgpu_types::{Extent3d, TextureDimension, TextureFormat};

#[derive(Resource)]
pub struct GuiImageHandles {
    atlas: Handle<Image>,
    glint: Handle<Image>,
}

const GLINT: &str = "misc/enchanted_glint_item";
const SWITCHER: &str = "container/gamemode_switcher";
pub(crate) const SWITCHER_WIDTH: u32 = 125;
pub(crate) const SWITCHER_HEIGHT: u32 = 75;
pub const BLANK: &str = "blank";
pub(crate) const MISSING: &str = "missing";
pub(crate) const MISSING_GLYPH: &str = "font/missing";
pub(crate) const GLYPH_CACHE: &str = "glyph cache";

pub const GUI_TEXTURES: [&str; 24] = [
    "hud/hotbar",
    "hud/hotbar_selection",
    "hud/hotbar_offhand_left",
    "hud/food_empty",
    "hud/food_full",
    "hud/food_half",
    "hud/crosshair",
    "hud/crosshair_attack_indicator_full",
    "hud/crosshair_attack_indicator_background",
    "hud/crosshair_attack_indicator_progress",
    "container/slot_highlight_back",
    "container/slot_highlight_front",
    "container/slot/helmet",
    "container/slot/chestplate",
    "container/slot/leggings",
    "container/slot/boots",
    "container/slot/shield",
    "recipe_book/button",
    "recipe_book/button_highlighted",
    SWITCHER,
    "gamemode_switcher/slot",
    "gamemode_switcher/selection",
    GLINT,
    "icon/chat_modified",
];

fn texture_path(name: &str) -> String {
    match name {
        SWITCHER => format!("minecraft/textures/gui/{name}.png"),
        GLINT => format!("minecraft/textures/{name}.png"),
        _ => format!("minecraft/textures/gui/sprites/{name}.png"),
    }
}

pub struct GuiAtlasParts {
    pub layout: GuiAtlasLayout,
    pub atlas: Image,
    pub glint: Image,
}

#[derive(Clone, Copy)]
enum Packed {
    Named(&'static str),
    Page(usize),
}

pub fn load_gui_atlas(
    pack: &PackFiles,
    font: &Font,
    requests: &StitchRequests,
    limit: u32,
    mut commands: Commands,
) {
    let parts = build_gui_atlas(pack, font, requests, limit);
    let GuiAtlasParts {
        layout,
        atlas,
        glint,
    } = parts;
    let glyph_origin = layout.glyph_origin.as_uvec2();
    commands.insert_resource(layout);
    commands.queue(move |world: &mut World| {
        let Some(mut assets) = world.get_resource_mut::<Assets<Image>>() else {
            error!("the GUI atlas has no Assets<Image> to enter");
            return;
        };
        let handles = GuiImageHandles {
            atlas: assets.add(atlas),
            glint: assets.add(glint),
        };
        let images = GuiImages::new(handles.atlas.id(), handles.glint.id(), glyph_origin);
        world.insert_resource(handles);
        world.insert_resource(images);
    });
}

fn srgb_image(width: u32, height: u32, pixels: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn glint_image(glint: Option<RgbaImage>) -> Image {
    let filter = if glint.is_some() {
        ImageFilterMode::Linear
    } else {
        ImageFilterMode::Nearest
    };
    let RgbaImage {
        rgba,
        width,
        height,
    } = glint.unwrap_or_else(RgbaImage::missing);
    let mut image = srgb_image(width, height, rgba);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        label: Some("enchanted glint".to_owned()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: filter,
        min_filter: filter,
        ..default()
    });
    image
}

#[expect(
    clippy::too_many_lines,
    reason = "one load packs every texture in the order each placement depends on the last"
)]
pub fn build_gui_atlas(
    pack: &PackFiles,
    font: &Font,
    requests: &StitchRequests,
    limit: u32,
) -> GuiAtlasParts {
    let mut loading = Loading {
        pack,
        limit,
        images: essentials(),
        lacking: Vec::new(),
    };
    for id in GuiTextureId::ALL {
        let image = loading.read(id.name(), &format!("minecraft/{}", id.name()));
        loading.keep(id.name(), image);
    }
    let sprite_scalings = GuiSpriteId::ALL.map(|id| (id, loading.sprite(id.name())));
    let mut glint = None;
    for name in GUI_TEXTURES {
        match name {
            GLINT => glint = loading.read(name, &texture_path(name)),
            SWITCHER => {
                let extent = UVec2::new(SWITCHER_WIDTH, SWITCHER_HEIGHT);
                loading.background(name, &texture_path(name), extent);
            }
            _ => {
                loading.sprite(name);
            }
        }
    }
    for request in requests.iter() {
        match request {
            StitchRequest::Sprite { region } => {
                loading.sprite(region);
            }
            StitchRequest::Background {
                texture,
                region,
                extent,
            } => {
                let path = format!("{}/{}", texture.namespace(), texture.path());
                loading.background(region, &path, extent);
            }
        }
    }
    let Loading {
        mut images,
        mut lacking,
        ..
    } = loading;
    for (source, page) in font.bitmap_pages() {
        let (width, height) = page.size();
        images.push((
            Packed::Page(source),
            RgbaImage {
                rgba: page.pixels().to_vec(),
                width: width.get(),
                height: height.get(),
            },
        ));
    }
    let (names, images): (Vec<_>, Vec<_>) = images.into_iter().unzip();
    let ImageSheet {
        image: sheet,
        origins,
    } = ImageSheet::pack(&images, ESSENTIALS, limit);
    let mut regions = HashMap::new();
    let mut page_origins = Vec::new();
    for ((name, image), origin) in names.into_iter().zip(&images).zip(origins) {
        let min = origin.map(|(x, y)| IVec2::new(x as i32, y as i32));
        match (name, min) {
            (Packed::Named(name), Some(min)) => {
                let size = IVec2::new(image.width as i32, image.height as i32);
                regions.insert(name, IRect::from_corners(min, min + size));
            }
            (Packed::Named(name), None) => {
                error!("GUI image minecraft:{name}: the atlas has no space for it");
                lacking.push(name);
            }
            (Packed::Page(source), Some(min)) => page_origins.push((source, min)),
            (Packed::Page(source), None) => {
                error!("font page {source}: the GUI atlas has no space for it");
            }
        }
    }
    let missing_region = regions.get(MISSING).copied().unwrap_or_default();
    regions.extend(lacking.into_iter().map(|name| (name, missing_region)));
    let missing = GuiSprite::new(missing_region, Scaling::Stretch);
    let mut sprites = [missing; GuiSpriteId::ALL.len()];
    for (id, scaling) in sprite_scalings {
        let region = regions.get(id.name());
        if let (Some(slot), Some(&region), Some(scaling)) =
            (sprites.get_mut(id as usize), region, scaling)
            && region != missing_region
        {
            *slot = GuiSprite::new(region, scaling);
        }
    }
    let mut textures = [missing_region; GuiTextureId::ALL.len()];
    for id in GuiTextureId::ALL {
        if let (Some(slot), Some(&region)) = (textures.get_mut(id as usize), regions.get(id.name()))
        {
            *slot = region;
        }
    }
    let missing_glyph = regions.get(MISSING_GLYPH).copied().unwrap_or_default();
    let glyph_origin = regions
        .get(GLYPH_CACHE)
        .map_or(IVec2::ZERO, |region| region.min);
    let chat_modified = regions
        .get("icon/chat_modified")
        .copied()
        .unwrap_or_default();
    let layout = GuiAtlasLayout {
        width: sheet.width,
        height: sheet.height,
        regions,
        sprites,
        textures,
        missing,
        page_origins,
        missing_glyph,
        glyph_origin,
        chat_modified,
    };
    GuiAtlasParts {
        layout,
        atlas: srgb_image(sheet.width, sheet.height, sheet.rgba),
        glint: glint_image(glint),
    }
}

const ESSENTIALS: usize = 4;

fn essentials() -> Vec<(Packed, RgbaImage)> {
    let (cache_width, cache_height) = ((COLUMNS * CELL) as u32, (ROWS * CELL) as u32);
    let images: [(&'static str, RgbaImage); ESSENTIALS] = [
        (
            BLANK,
            RgbaImage {
                rgba: vec![255; 16],
                width: 2,
                height: 2,
            },
        ),
        (MISSING, RgbaImage::missing()),
        (
            MISSING_GLYPH,
            RgbaImage {
                rgba: missing_glyph_pixels(),
                width: MISSING_GLYPH_SIZE.0,
                height: MISSING_GLYPH_SIZE.1,
            },
        ),
        (
            GLYPH_CACHE,
            RgbaImage {
                rgba: vec![0; (cache_width * cache_height * 4) as usize],
                width: cache_width,
                height: cache_height,
            },
        ),
    ];
    images
        .map(|(name, image)| (Packed::Named(name), image))
        .into()
}

struct Loading<'a> {
    pack: &'a PackFiles,
    limit: u32,
    images: Vec<(Packed, RgbaImage)>,
    lacking: Vec<&'static str>,
}

impl Loading<'_> {
    fn read(&self, name: &str, path: &str) -> Option<RgbaImage> {
        let image = self.pack.image_within(path, self.limit);
        image
            .inspect_err(|error| error!("GUI image minecraft:{name}: {error}"))
            .ok()
    }

    fn keep(&mut self, name: &'static str, image: Option<RgbaImage>) {
        match image {
            Some(image) => self.images.push((Packed::Named(name), image)),
            None => self.lacking.push(name),
        }
    }

    fn sprite(&mut self, name: &'static str) -> Option<Scaling> {
        let path = texture_path(name);
        let metadata = self.pack.metadata(&path);
        let scaling = Scaling::read(metadata.map(|file| file.bytes.as_slice()))
            .inspect_err(|error| {
                let pack = metadata.map_or("", |file| self.pack.pack_id(file));
                error!(
                    "GUI image minecraft:{name}: the metadata of {path} in the pack {pack}: {error}"
                );
            })
            .ok();
        let image = scaling.and_then(|_| self.read(name, &path));
        let scaling = scaling.filter(|_| image.is_some());
        self.keep(name, image);
        scaling
    }

    fn background(&mut self, name: &'static str, path: &str, extent: UVec2) {
        let image = self.read(name, path).map_or_else(
            || RgbaImage::missing().resized(extent.x, extent.y),
            |image| image.canvas(extent.x, extent.y),
        );
        self.keep(name, Some(image));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate_zip;
    use mcrs_minecraft_font::FontOptions;
    use mcrs_minecraft_resource::ResourceLocation;
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_minecraft_resource_set::vanilla_source::resource_files;
    use std::sync::LazyLock;

    const GUI_FOLDERS: [&str; 4] = [
        "minecraft/font/",
        "minecraft/textures/font/",
        "minecraft/textures/gui/",
        "minecraft/textures/misc/",
    ];

    static FONT: LazyLock<Font> = LazyLock::new(|| {
        Font::load(
            ResourceSet::corpus().unwrap().files(),
            FontOptions::default(),
            inflate_zip,
        )
        .unwrap()
        .font
    });

    static GUI_FILES: LazyLock<Vec<(String, Vec<u8>)>> = LazyLock::new(|| {
        resource_files()
            .iter()
            .filter(|(path, _)| GUI_FOLDERS.iter().any(|folder| path.starts_with(folder)))
            .cloned()
            .collect()
    });

    fn a_requested_sprite_wider_than_the_limit_is_missing_and_the_core_atlas_is_kept() {
        let font = &*FONT;
        let (_, wide) = GUI_FILES
            .iter()
            .filter(|(path, _)| path.ends_with(".png"))
            .max_by_key(|(_, bytes)| RgbaImage::decode_png(bytes).map_or(0, |image| image.width))
            .unwrap();
        let limit = RgbaImage::decode_png(wide).unwrap().width - 1;
        let pack = ResourceSet::from_files(GUI_FILES.iter().cloned().chain([(
            "minecraft/textures/gui/sprites/oversized.png".to_owned(),
            wide.clone(),
        )]))
        .unwrap();
        let requests = |paths: &[&'static str]| {
            let mut requests = StitchRequests::default();
            requests.extend(paths.iter().map(|&path| {
                StitchRequest::sprite(ResourceLocation::new("minecraft", path).unwrap()).unwrap()
            }));
            requests
        };
        let GuiAtlasParts { layout: core, .. } =
            build_gui_atlas(pack.files(), font, &requests(&["hud/heart/full"]), limit);
        let GuiAtlasParts { layout: atlas, .. } = build_gui_atlas(
            pack.files(),
            font,
            &requests(&["oversized", "hud/heart/full"]),
            limit,
        );
        assert_eq!(atlas.find_region("oversized"), Some(atlas.region(MISSING)));
        assert!(atlas.find_region("hud/heart/full").is_some());
        assert_eq!((atlas.width, atlas.height), (core.width, core.height));
        for id in GuiSpriteId::ALL {
            assert_ne!(atlas.sprite(id), atlas.missing, "{}", id.name());
        }
    }

    fn every_sprite_id_is_stitched_and_a_sprite_the_pack_lacks_is_the_missing_sprite() {
        let font = &*FONT;
        let GuiAtlasParts { layout: atlas, .. } = build_gui_atlas(
            ResourceSet::corpus().unwrap().files(),
            font,
            &StitchRequests::default(),
            2048,
        );
        for id in GuiSpriteId::ALL {
            assert_ne!(atlas.sprite(id), atlas.missing, "{}", id.name());
        }
        for id in GuiTextureId::ALL {
            assert!(atlas.regions.contains_key(id.name()), "{}", id.name());
        }
        let without_button = ResourceSet::from_files(
            GUI_FILES
                .iter()
                .filter(|(path, _)| !path.contains("sprites/widget/button.png"))
                .cloned(),
        )
        .unwrap();
        let GuiAtlasParts { layout: atlas, .. } = build_gui_atlas(
            without_button.files(),
            font,
            &StitchRequests::default(),
            2048,
        );
        assert_eq!(atlas.sprite(GuiSpriteId::Button), atlas.missing);
        assert_ne!(atlas.sprite(GuiSpriteId::ButtonHighlighted), atlas.missing);
    }

    fn a_defective_gui_image_changes_only_its_own_element() {
        const HOTBAR: &str = "minecraft/textures/gui/sprites/hud/hotbar.png";
        const INVENTORY: &str = "minecraft/textures/gui/container/inventory.png";
        const GLINT_PATH: &str = "minecraft/textures/misc/enchanted_glint_item.png";
        let mut requests = StitchRequests::default();
        requests.extend(StitchRequest::background(
            ResourceLocation::new("minecraft", "textures/gui/container/inventory.png").unwrap(),
            UVec2::new(176, 166),
        ));
        let pixels = |parts: &GuiAtlasParts, region: &str| {
            let rect = parts.layout.region(region);
            let stride = parts.layout.width as usize;
            let data = parts.atlas.data.as_ref().unwrap().as_chunks::<4>().0;
            let rows = rect.min.y as usize..rect.max.y as usize;
            RgbaImage {
                rgba: rows
                    .flat_map(|y| {
                        let columns = rect.min.x as usize..rect.max.x as usize;
                        data[y * stride..][columns].as_flattened().to_vec()
                    })
                    .collect(),
                width: rect.width() as u32,
                height: rect.height() as u32,
            }
        };
        let regions = ["hud/hotbar", "container/inventory", "hud/crosshair"];
        let shown = |parts: &GuiAtlasParts| {
            (
                regions.map(|region| pixels(parts, region)),
                parts.glint.data.clone(),
                parts.glint.sampler.clone(),
            )
        };
        let build = |path: &str, file: Option<&[u8]>| {
            let kept = GUI_FILES.iter().filter(|(kept, _)| kept != path).cloned();
            let file = file.map(|bytes| (path.to_owned(), bytes.to_vec()));
            let pack = ResourceSet::from_files(kept.chain(file)).unwrap();
            build_gui_atlas(pack.files(), &FONT, &requests, 2048)
        };
        let whole = shown(&build("", None));
        let missing = RgbaImage::missing();
        for (path, file) in [
            (HOTBAR, None),
            (HOTBAR, Some(b"broken".as_slice())),
            (
                "minecraft/textures/gui/sprites/hud/hotbar.png.mcmeta",
                Some(br#"{"gui":{"scaling":[]}}"#),
            ),
            (INVENTORY, None),
            (INVENTORY, Some(b"broken")),
            (GLINT_PATH, None),
            (GLINT_PATH, Some(b"broken")),
        ] {
            let mut expected = whole.clone();
            match path {
                INVENTORY => expected.0[1] = missing.resized(176, 166),
                GLINT_PATH => {
                    expected.1 = Some(missing.rgba.clone());
                    if let ImageSampler::Descriptor(sampler) = &mut expected.2 {
                        sampler.mag_filter = ImageFilterMode::Nearest;
                        sampler.min_filter = ImageFilterMode::Nearest;
                    }
                }
                _ => expected.0[0] = missing.clone(),
            }
            assert!(shown(&build(path, file)) == expected, "{path} {file:?}");
        }
    }

    #[test]
    fn the_gui_atlas_replaces_a_missing_oversized_or_defective_image_only() {
        a_requested_sprite_wider_than_the_limit_is_missing_and_the_core_atlas_is_kept();
        every_sprite_id_is_stitched_and_a_sprite_the_pack_lacks_is_the_missing_sprite();
        a_defective_gui_image_changes_only_its_own_element();
    }
}
