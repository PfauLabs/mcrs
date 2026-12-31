use std::collections::HashMap;

use crate::sign_text_layout::SignQuad;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::math::{Rect, UVec2, Vec2};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::renderer::RenderDevice;
use mcrs_minecraft_font::{
    CELL, COLUMNS, Font, ImageSource, MISSING_GLYPH_SIZE, ROWS, SLOTS, cell_origin,
    missing_glyph_pixels,
};
use mcrs_minecraft_render::texture_side;
use mcrs_minecraft_resource_pack::{ImageSheet, RgbaImage};

pub struct TextAssetsPlugin;

impl Plugin for TextAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            build_assets
                .run_if(resource_exists::<Font>)
                .run_if(not(resource_exists::<TextAssets>)),
        );
    }
}

pub(crate) fn ensure_loaded(app: &mut App) {
    if !app.is_plugin_added::<TextAssetsPlugin>() {
        app.add_plugins(TextAssetsPlugin);
    }
}

#[derive(Resource)]
pub(crate) struct TextAssets {
    pub(crate) page: GlyphPage,
    pub(crate) image: Handle<Image>,
}

pub(crate) struct GlyphPage {
    width: u32,
    pub(crate) size: Vec2,
    bitmaps: Vec<(usize, Vec2)>,
    missing: Vec2,
    unifont: Vec2,
    cells: HashMap<char, usize>,
    pending: Vec<(usize, char)>,
}

impl GlyphPage {
    pub(crate) fn new(font: &Font, limit: u32) -> (Self, RgbaImage) {
        let (missing_width, missing_height) = MISSING_GLYPH_SIZE;
        let (cache_width, cache_height) = ((COLUMNS * CELL) as u32, (ROWS * CELL) as u32);
        let essentials = [
            RgbaImage {
                rgba: missing_glyph_pixels(),
                width: missing_width,
                height: missing_height,
            },
            RgbaImage {
                rgba: vec![0; (cache_width * cache_height * 4) as usize],
                width: cache_width,
                height: cache_height,
            },
        ];
        let required = essentials.len();
        let (sources, pages): (Vec<usize>, Vec<RgbaImage>) = font
            .bitmap_pages()
            .map(|(source, page)| {
                let (width, height) = page.size();
                let image = RgbaImage {
                    rgba: page.pixels().to_vec(),
                    width: width.get(),
                    height: height.get(),
                };
                (source, image)
            })
            .unzip();
        let images: Vec<RgbaImage> = essentials.into_iter().chain(pages).collect();
        let ImageSheet { image, origins } = ImageSheet::pack(&images, required, limit);
        let mut origins = origins
            .into_iter()
            .map(|origin| origin.map(|(x, y)| Vec2::new(x as f32, y as f32)));
        let missing = origins.next().flatten().unwrap_or_default();
        let unifont = origins.next().flatten().unwrap_or_default();
        let mut bitmaps = Vec::with_capacity(sources.len());
        for (source, origin) in sources.into_iter().zip(origins) {
            if let Some(origin) = origin {
                bitmaps.push((source, origin));
            } else {
                error!("font page {source}: the page of the world text has no space");
            }
        }
        let page = Self {
            width: image.width,
            size: Vec2::new(image.width as f32, image.height as f32),
            bitmaps,
            missing,
            unifont,
            cells: HashMap::new(),
            pending: Vec::new(),
        };
        (page, image)
    }

    fn texels(&mut self, source: ImageSource, glyph: char) -> Option<Rect> {
        let missing = (self.missing, UVec2::from(MISSING_GLYPH_SIZE).as_vec2());
        let (min, size) = match source {
            ImageSource::Bitmap { source, texels } => self
                .bitmaps
                .iter()
                .find(|(page, _)| *page == source)
                .map_or(missing, |(_, origin)| (texels.min + *origin, texels.size())),
            ImageSource::Missing => missing,
            ImageSource::Unifont { columns, .. } => {
                let cell = match self.cells.get(&glyph) {
                    Some(&cell) => cell,
                    None if self.cells.len() < SLOTS => {
                        let cell = self.cells.len();
                        self.cells.insert(glyph, cell);
                        self.pending.push((cell, glyph));
                        cell
                    }
                    None => return None,
                };
                let (x, y) = cell_origin(cell);
                (
                    self.unifont + Vec2::new(x as f32, y as f32),
                    Vec2::new(columns.min(CELL as u32) as f32, CELL as f32),
                )
            }
        };
        Some(Rect::from_corners(min, min + size))
    }

    fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    fn write_pending(&mut self, font: &Font, pixels: &mut [u8]) {
        for (cell, glyph) in self.pending.drain(..) {
            let Some(cell_pixels) = font.unifont_cell(glyph) else {
                continue;
            };
            let (x, y) = cell_origin(cell);
            let at = self.unifont.as_uvec2() + UVec2::new(x, y);
            blit(pixels, self.width, at, &cell_pixels);
        }
    }
}

fn blit(target: &mut [u8], stride: u32, at: UVec2, source: &[u8]) {
    for (line, source_row) in source.as_chunks::<{ CELL * 4 }>().0.iter().enumerate() {
        let start = ((at.y as usize + line) * stride as usize + at.x as usize) * 4;
        if let Some(target) = target.get_mut(start..start + source_row.len()) {
            target.copy_from_slice(source_row);
        }
    }
}

fn build_assets(
    font: Res<Font>,
    device: Option<Res<RenderDevice>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let (page, sheet) = GlyphPage::new(&font, texture_side(device.as_deref()));
    let mut image = Image::new(
        Extent3d {
            width: sheet.width,
            height: sheet.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        sheet.rgba,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    commands.insert_resource(TextAssets {
        page,
        image: images.add(image),
    });
}

pub(crate) fn push_triangles<V: Copy>(
    corners: [Vec3; 4],
    uv: [[f32; 2]; 4],
    vertex: impl Fn(Vec3, [f32; 2]) -> V,
    out: &mut Vec<V>,
) {
    let [corner_0, corner_1, corner_2, corner_3] = corners;
    let [uv_0, uv_1, uv_2, uv_3] = uv;
    let [a, b, c, d] = [
        vertex(corner_0, uv_0),
        vertex(corner_1, uv_1),
        vertex(corner_2, uv_2),
        vertex(corner_3, uv_3),
    ];
    out.extend([a, b, c, a, c, d]);
}

pub(crate) fn linear(argb: u32) -> [f32; 3] {
    let color = Color::srgb_u8((argb >> 16) as u8, (argb >> 8) as u8, argb as u8).to_linear();
    [color.red, color.green, color.blue]
}

pub(crate) fn lightmap_levels(light: u32) -> [f32; 2] {
    [(light & 0xFF) as f32, ((light >> 20) & 15) as f32 * 16.0]
}

impl GlyphPage {
    pub(crate) fn uv_corners(&mut self, quad: &SignQuad) -> Option<[[f32; 2]; 4]> {
        let texels = self.texels(quad.source, quad.glyph)?;
        let uv = |x: f32, y: f32| [x / self.size.x, y / self.size.y];
        let (min, max) = (texels.min, texels.max);
        Some([
            uv(min.x, min.y),
            uv(min.x, max.y),
            uv(max.x, max.y),
            uv(max.x, min.y),
        ])
    }
}

impl TextAssets {
    pub(crate) fn flush(&mut self, font: &Font, images: &mut Assets<Image>) {
        if self.page.has_pending()
            && let Some(mut image) = images.get_mut(&self.image)
            && let Some(pixels) = image.data.as_mut()
        {
            self.page.write_pending(font, pixels);
        }
    }
}
