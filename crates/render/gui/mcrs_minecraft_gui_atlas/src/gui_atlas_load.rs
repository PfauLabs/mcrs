use crate::gui_atlas_layout::GuiAtlasLayout;
use crate::gui_images::GuiImages;
use crate::gui_sprite_id::GuiSpriteId;
use crate::gui_texture_id::{GuiTextureId, TitleArt};
use crate::sprite::{GuiSprite, Scaling};
use crate::stitch_request::{StitchRequest, StitchRequests};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use mcrs_minecraft_font::{CELL, COLUMNS, Font, MISSING_GLYPH_SIZE, ROWS, missing_glyph_pixels};
use mcrs_minecraft_resource::{DEFAULT_NAMESPACE, ResourceLocation, rl};
use mcrs_minecraft_resource_pack::{ImageSheet, RgbaImage};
use mcrs_minecraft_resource_set::atlas_notice::AtlasNotice;
use mcrs_minecraft_resource_set::atlas_sources::{AtlasSources, AtlasSprite, SpriteMetadata};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use std::collections::HashMap;
use wgpu_types::{Extent3d, TextureDimension, TextureFormat};

#[derive(Resource)]
pub struct GuiImageHandles {
    atlas: Handle<Image>,
    glint: Handle<Image>,
}

const GUI_ATLAS: ResourceLocation<'static> = rl!("minecraft:gui");
const GLINT: &str = "misc/enchanted_glint_item";
pub const BLANK: &str = "blank";
pub(crate) const MISSING: &str = "missing";
pub(crate) const MISSING_GLYPH: &str = "font/missing";
pub(crate) const GLYPH_CACHE: &str = "glyph cache";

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
    pack: &ResourceSet,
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

pub fn build_gui_atlas(
    pack: &ResourceSet,
    font: &Font,
    requests: &StitchRequests,
    limit: u32,
) -> GuiAtlasParts {
    let mut loading = Loading::new(pack, limit);
    let title_art = TitleArt::of(pack);
    for id in GuiTextureId::ALL {
        loading.texture(id.name(), &id.path(title_art));
    }
    let sprite_scalings = GuiSpriteId::ALL.map(|id| (id, loading.sprite(id.name())));
    let glint = loading.read(&format!("minecraft/textures/{GLINT}.png"));
    for request in requests.iter() {
        loading.request(request);
    }
    for notice in &loading.notices {
        warn!("{notice}");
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
    let layout = GuiAtlasLayout {
        width: sheet.width,
        height: sheet.height,
        regions,
        sprites,
        textures,
        title_art,
        missing,
        page_origins,
        missing_glyph,
        glyph_origin,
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
    pack: &'a ResourceSet,
    atlas: AtlasSources,
    notices: Vec<AtlasNotice>,
    limit: u32,
    images: Vec<(Packed, RgbaImage)>,
    lacking: Vec<&'static str>,
}

impl<'a> Loading<'a> {
    fn new(pack: &'a ResourceSet, limit: u32) -> Self {
        let mut notices = Vec::new();
        let atlas = AtlasSources::load(pack, GUI_ATLAS, &mut notices);
        Self {
            pack,
            atlas,
            notices,
            limit,
            images: essentials(),
            lacking: Vec::new(),
        }
    }

    fn request(&mut self, request: StitchRequest) {
        match request {
            StitchRequest::Sprite { region } => {
                self.sprite(region);
            }
            StitchRequest::Background { region } => {
                self.texture(region, &format!("minecraft/{region}"));
            }
        }
    }

    fn read(&self, path: &str) -> Option<RgbaImage> {
        let image = self.pack.files().image_within(path, self.limit);
        image
            .inspect_err(|error| error!("GUI image {path}: {error}"))
            .ok()
    }

    fn keep(&mut self, name: &'static str, image: Option<RgbaImage>) {
        match image {
            Some(image) => self.images.push((Packed::Named(name), image)),
            None => self.lacking.push(name),
        }
    }

    fn texture(&mut self, name: &'static str, path: &str) {
        let image = self.read(path);
        self.keep(name, image);
    }

    fn sprite(&mut self, name: &'static str) -> Option<Scaling> {
        let (image, scaling) = self.read_sprite(name).unzip();
        self.keep(name, image);
        scaling
    }

    fn read_sprite(&mut self, name: &str) -> Option<(RgbaImage, Scaling)> {
        let location = ResourceLocation::new(DEFAULT_NAMESPACE, name)
            .inspect_err(|error| error!("GUI image minecraft:{name}: {error}"))
            .ok()?;
        let AtlasSprite { image, metadata } = self
            .atlas
            .sprite(self.pack, location, self.limit, &mut self.notices)
            .inspect_err(|error| error!("GUI image minecraft:{name}: {error}"))
            .ok()?;
        let Some(SpriteMetadata { path, pack, bytes }) = metadata else {
            return Some((image, Scaling::Stretch));
        };
        let scaling = Scaling::read(bytes)
            .inspect_err(|error| {
                error!(
                    "GUI image minecraft:{name}: the metadata of {path} in the pack {pack}: {error}"
                );
            })
            .ok()?;
        Some((image, scaling))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate_zip;
    use mcrs_minecraft_font::FontOptions;
    use mcrs_minecraft_resource_set::vanilla_source::resource_files;
    use std::sync::LazyLock;

    const GUI_FOLDERS: [&str; 5] = [
        "minecraft/atlases/",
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
            build_gui_atlas(&pack, font, &requests(&["hud/heart/full"]), limit);
        let GuiAtlasParts { layout: atlas, .. } = build_gui_atlas(
            &pack,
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
            ResourceSet::corpus().unwrap(),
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
        let GuiAtlasParts { layout: atlas, .. } =
            build_gui_atlas(&without_button, font, &StitchRequests::default(), 2048);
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
        ));
        requests.extend(["hud/hotbar", "hud/crosshair"]);
        let regions = [
            "hud/hotbar",
            "textures/gui/container/inventory.png",
            "hud/crosshair",
        ];
        let shown = |parts: &GuiAtlasParts| {
            (
                regions.map(|region| region_pixels(parts, region)),
                parts.glint.data.clone(),
                parts.glint.sampler.clone(),
            )
        };
        let build = |path: &str, file: Option<&[u8]>| {
            let kept = GUI_FILES.iter().filter(|(kept, _)| kept != path).cloned();
            let file = file.map(|bytes| (path.to_owned(), bytes.to_vec()));
            let pack = ResourceSet::from_files(kept.chain(file)).unwrap();
            build_gui_atlas(&pack, &FONT, &requests, 2048)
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
                INVENTORY => expected.0[1] = missing.clone(),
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

    #[test]
    fn only_a_pack_with_the_game_logo_selects_the_game_title_art() {
        use mcrs_minecraft_resource_pack::{PackContents, PackFiles};

        const LOGO: &str = "assets/minecraft/textures/gui/title/minecraft.png";
        const EDITION: &str = "assets/minecraft/textures/gui/title/edition.png";
        let files = |path: &str| (path.to_owned(), Vec::new());
        for (in_pack, expected) in [
            (None, TitleArt::Mcrs),
            (Some(LOGO), TitleArt::Game),
            (Some(EDITION), TitleArt::Mcrs),
        ] {
            let packs = in_pack.map(|path| PackContents {
                id: "pack".to_owned(),
                files: vec![files(path)],
            });
            let stacked = PackFiles::from_packs(
                vec![files(LOGO), files(EDITION)],
                packs.into_iter().collect(),
            );
            let pack = ResourceSet::from(stacked.files);
            assert_eq!(TitleArt::of(&pack), expected, "{in_pack:?}");
        }
    }

    fn region_pixels(parts: &GuiAtlasParts, region: &str) -> RgbaImage {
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
    }

    fn shipped_gui_bytes(target: &str) -> Vec<u8> {
        GUI_FILES
            .iter()
            .find(|(path, _)| path == target)
            .map(|(_, bytes)| bytes.clone())
            .unwrap()
    }

    fn gui_overlay_pack() -> (
        mcrs_minecraft_resource_pack::PackContents,
        mcrs_minecraft_resource_pack::PackContents,
        [RgbaImage; 4],
    ) {
        use mcrs_minecraft_resource_pack::PackContents;

        let heart = shipped_gui_bytes("minecraft/textures/gui/sprites/hud/heart/full.png");
        let food = shipped_gui_bytes("minecraft/textures/gui/sprites/hud/food_full.png");
        let panorama = shipped_gui_bytes("minecraft/textures/gui/title/background/panorama_0.png");
        let vanilla_inv = shipped_gui_bytes("minecraft/textures/gui/container/inventory.png");
        let images = [
            RgbaImage::decode_png(&heart).unwrap(),
            RgbaImage::decode_png(&food).unwrap(),
            RgbaImage::decode_png(&panorama).unwrap(),
            RgbaImage::decode_png(&vanilla_inv).unwrap(),
        ];
        let broken = PackContents {
            id: "broken".to_owned(),
            files: vec![(
                "assets/minecraft/atlases/gui.json".to_owned(),
                br#"{"sources":[{"type":"no"}]}"#.to_vec(),
            )],
        };
        let overlay = PackContents {
            id: "overlay".to_owned(),
            files: vec![
                (
                    "assets/minecraft/atlases/gui.json".to_owned(),
                    br#"{"sources":[{"type":"single","resource":"gui/sprites/custom_cross","sprite":"hud/crosshair"},{"type":"single","resource":"gui/sprites/custom_cross","sprite":"icon/language"},{"type":"filter","pattern":{"path":"^hud/hotbar$"}},{"type":"unstitch","resource":"gui/sheet","divisor_x":9,"divisor_y":9,"regions":[{"sprite":"unstitched/tile","x":1,"y":2,"width":4,"height":3},{"sprite":"icon/accessibility","x":0,"y":0,"width":5,"height":5}]}]}"#.to_vec(),
                ),
                (
                    "assets/minecraft/textures/gui/sprites/custom_cross.png".to_owned(),
                    heart,
                ),
                (
                    "assets/minecraft/textures/gui/sprites/custom_cross.png.mcmeta".to_owned(),
                    br#"{"gui":{"scaling":{"type":"nine_slice","width":9,"height":9,"border":2}}}"#
                        .to_vec(),
                ),
                ("assets/minecraft/textures/gui/sheet.png".to_owned(), food),
                (
                    "assets/minecraft/textures/gui/sheet.png.mcmeta".to_owned(),
                    br#"{"gui":{"scaling":{"type":"tile","width":9,"height":9}}}"#.to_vec(),
                ),
                (
                    "assets/minecraft/textures/gui/container/inventory.png".to_owned(),
                    panorama,
                ),
                (
                    "assets/minecraft/textures/gui/container/gamemode_switcher.png".to_owned(),
                    vanilla_inv,
                ),
            ],
        };
        (broken, overlay, images)
    }

    #[test]
    fn build_gui_atlas_honours_gui_json_and_packs_full_scaled_backgrounds() {
        use crate::sprite::Border;
        use mcrs_minecraft_resource_pack::{PackFiles, StackedFiles};

        let (broken, overlay, [heart_img, food_img, panorama_img, vanilla_inv_img]) =
            gui_overlay_pack();
        assert_eq!((panorama_img.width, panorama_img.height), (1024, 1024));
        assert_eq!((vanilla_inv_img.width, vanilla_inv_img.height), (256, 256));
        let base: Vec<(String, Vec<u8>)> = GUI_FILES
            .iter()
            .map(|(path, bytes)| (format!("assets/{path}"), bytes.clone()))
            .collect();
        let mut requests = StitchRequests::default();
        requests.extend(StitchRequest::sprite(rl!("minecraft:unstitched/tile")));
        requests.extend(StitchRequest::background(rl!(
            "minecraft:textures/gui/container/inventory.png"
        )));
        requests.extend(StitchRequest::background(rl!(
            "minecraft:textures/gui/container/gamemode_switcher.png"
        )));
        requests.extend(["hud/hotbar", "hud/hotbar_selection", "hud/crosshair"]);

        let StackedFiles {
            files: broken_files,
            diagnostics,
        } = PackFiles::from_packs(base.clone(), vec![broken.clone()]);
        assert_eq!(diagnostics, []);
        let broken_parts =
            build_gui_atlas(&ResourceSet::from(broken_files), &FONT, &requests, 2048);
        let missing = broken_parts.layout.region(MISSING);
        assert_ne!(broken_parts.layout.find_region("hud/hotbar"), Some(missing));
        assert_ne!(
            broken_parts.layout.find_region("hud/crosshair"),
            Some(missing)
        );

        let StackedFiles { files, diagnostics } =
            PackFiles::from_packs(base, vec![broken, overlay]);
        assert_eq!(diagnostics, []);
        let parts = build_gui_atlas(&ResourceSet::from(files), &FONT, &requests, 2048);
        let missing = parts.layout.region(MISSING);
        assert_eq!(region_pixels(&parts, "hud/crosshair"), heart_img);
        assert_eq!(region_pixels(&parts, "icon/language"), heart_img);
        assert_eq!(
            parts.layout.sprite(GuiSpriteId::IconLanguage).scaling(),
            Scaling::NineSlice {
                size: IVec2::new(9, 9),
                border: Border::splat(2),
                stretch_inner: false,
            }
        );
        assert_eq!(
            parts
                .layout
                .sprite(GuiSpriteId::IconAccessibility)
                .scaling(),
            Scaling::Stretch
        );
        assert_eq!(parts.layout.find_region("hud/hotbar"), Some(missing));
        assert_ne!(
            parts.layout.find_region("hud/hotbar_selection"),
            Some(missing)
        );
        let food_rows = food_img.rgba.as_chunks::<4>().0;
        let expected_tile = RgbaImage {
            rgba: (2..5)
                .flat_map(|y| {
                    food_rows[y * food_img.width as usize + 1..][..4]
                        .as_flattened()
                        .to_vec()
                })
                .collect(),
            width: 4,
            height: 3,
        };
        assert_eq!(region_pixels(&parts, "unstitched/tile"), expected_tile);
        assert_eq!(
            region_pixels(&parts, "textures/gui/container/inventory.png"),
            panorama_img
        );
        assert_eq!(
            region_pixels(&parts, "textures/gui/container/gamemode_switcher.png"),
            vanilla_inv_img
        );
    }
}
