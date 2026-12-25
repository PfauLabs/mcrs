use bevy_math::{Rect, Vec2};
use mcrs_minecraft_resource::{DEFAULT_NAMESPACE, ResourceLocationBuf};

const BOLD_GROWTH: f32 = 0.1;
const ITALIC_TOP_SHIFT: f32 = 1.0;
const ITALIC_SHEAR_SLOPE: f32 = 0.25;
const OBJECT_ATLASES: [&str; 12] = [
    "banner_patterns",
    "blocks",
    "celestials",
    "chests",
    "decorated_pot",
    "gui",
    "items",
    "map_decorations",
    "paintings",
    "particles",
    "shield_patterns",
    "shulker_boxes",
];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AtlasObject {
    pub atlas: ResourceLocationBuf,
    pub sprite: ResourceLocationBuf,
}

impl AtlasObject {
    #[must_use]
    pub fn is_known_atlas(&self) -> bool {
        self.atlas.namespace() == DEFAULT_NAMESPACE && OBJECT_ATLASES.contains(&self.atlas.path())
    }
}

#[must_use]
pub const fn object_advance(weight: Weight) -> f32 {
    match weight {
        Weight::Regular => 8.0,
        Weight::Bold => 9.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub advance: f32,
    pub offset: f32,
    pub image: Option<GlyphImage>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphImage {
    pub source: ImageSource,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageSource {
    Bitmap { source: usize, texels: Rect },
    Unifont { source: usize, columns: u32 },
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weight {
    #[default]
    Regular,
    Bold,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slant {
    #[default]
    Upright,
    Italic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphStyle {
    pub weight: Weight,
    pub slant: Slant,
}

impl GlyphImage {
    pub fn strike(&self, pen: Vec2, weight: Weight) -> Rect {
        let growth = match weight {
            Weight::Regular => 0.0,
            Weight::Bold => BOLD_GROWTH,
        };
        Rect::new(
            pen.x + self.left - growth,
            pen.y + self.top - growth,
            pen.x + self.right + growth,
            pen.y + self.bottom + growth,
        )
    }

    #[must_use]
    pub fn corners(&self, pen: Vec2, style: GlyphStyle) -> [Vec2; 4] {
        let rect = self.strike(pen, style.weight);
        let (top, bottom) = match style.slant {
            Slant::Upright => (0.0, 0.0),
            Slant::Italic => (
                ITALIC_TOP_SHIFT - ITALIC_SHEAR_SLOPE * self.top,
                ITALIC_TOP_SHIFT - ITALIC_SHEAR_SLOPE * self.bottom,
            ),
        };
        [
            Vec2::new(rect.min.x + top, rect.min.y),
            Vec2::new(rect.max.x + top, rect.min.y),
            Vec2::new(rect.max.x + bottom, rect.max.y),
            Vec2::new(rect.min.x + bottom, rect.max.y),
        ]
    }
}

pub(crate) const MISSING_ROWS: [&str; 8] = [
    "#####", "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", "#####",
];

pub(crate) const MISSING: Glyph = Glyph {
    advance: 6.0,
    offset: 1.0,
    image: Some(GlyphImage {
        source: ImageSource::Missing,
        left: 0.0,
        right: 5.0,
        top: 0.0,
        bottom: 8.0,
    }),
};

#[must_use]
pub const fn missing_glyph() -> Glyph {
    MISSING
}

pub fn missing_glyph_pixels() -> Vec<u8> {
    MISSING_ROWS
        .iter()
        .flat_map(|row| row.bytes())
        .flat_map(|cell| [255, 255, 255, if cell == b'#' { 255 } else { 0 }])
        .collect()
}

pub const MISSING_GLYPH_SIZE: (u32, u32) = (5, 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_italic_box_shears_its_top_and_bottom_edges() {
        let italic = GlyphStyle {
            weight: Weight::Regular,
            slant: Slant::Italic,
        };
        let cases = [
            (
                "standard",
                0.0,
                8.0,
                [(1.0, 0.0), (6.0, 0.0), (4.0, 8.0), (-1.0, 8.0)],
            ),
            (
                "accented",
                -3.0,
                9.0,
                [(1.75, -3.0), (6.75, -3.0), (3.75, 9.0), (-1.25, 9.0)],
            ),
        ];
        for (name, top, bottom, corners) in cases {
            let image = GlyphImage {
                source: ImageSource::Missing,
                left: 0.0,
                right: 5.0,
                top,
                bottom,
            };
            assert_eq!(
                image.corners(Vec2::ZERO, italic),
                corners.map(|(x, y)| Vec2::new(x, y)),
                "{name}"
            );
        }
    }
}
