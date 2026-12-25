use mcrs_minecraft_data_value::data_value;
use std::fmt;
use std::num::NonZero;

use bevy::math::{IRect, IVec2, Rect};
use mcrs_minecraft_codec::ObjectOnly;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Border {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Border {
    pub fn splat(border: i32) -> Self {
        Self {
            left: border,
            top: border,
            right: border,
            bottom: border,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaling {
    Stretch,
    Tile {
        size: IVec2,
    },
    NineSlice {
        size: IVec2,
        border: Border,
        stretch_inner: bool,
    },
}

#[data_value(refuse_null)]
#[derive(Deserialize)]
struct Meta {
    gui: Option<ObjectOnly<GuiSection>>,
}

#[derive(Deserialize)]
struct GuiSection {
    scaling: Option<ObjectOnly<ScalingRepr>>,
}

#[data_value]
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ScalingRepr {
    Stretch,
    Tile {
        width: u32,
        height: u32,
    },
    NineSlice {
        width: u32,
        height: u32,
        border: BorderRepr,
        #[serde(default)]
        stretch_inner: bool,
    },
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum BorderRepr {
    Uniform(NonZero<u32>),
    Sides(Border),
}

#[derive(Debug)]
pub enum ScalingError {
    Json(serde_json::Error),
    TooLarge(u32),
    EmptySize,
    NegativeBorder,
    BorderTooWide,
}

impl fmt::Display for ScalingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "{error}"),
            Self::TooLarge(value) => write!(f, "{value} is too large"),
            Self::EmptySize => f.write_str("the width and the height must be greater than 0"),
            Self::NegativeBorder => f.write_str("a side of the border is less than 0"),
            Self::BorderTooWide => f.write_str("the border is as wide or as high as the sprite"),
        }
    }
}

impl std::error::Error for ScalingError {}

fn int(value: u32) -> Result<i32, ScalingError> {
    i32::try_from(value).map_err(|_| ScalingError::TooLarge(value))
}

fn size(width: u32, height: u32) -> Result<IVec2, ScalingError> {
    let size = IVec2::new(int(width)?, int(height)?);
    if size.min_element() <= 0 {
        return Err(ScalingError::EmptySize);
    }
    Ok(size)
}

impl Scaling {
    pub fn read(mcmeta: Option<&[u8]>) -> Result<Self, ScalingError> {
        let Some(bytes) = mcmeta else {
            return Ok(Self::Stretch);
        };
        let ObjectOnly(meta): ObjectOnly<Meta> =
            serde_json::from_slice(bytes).map_err(ScalingError::Json)?;
        let Some(ObjectOnly(scaling)) = meta.gui.and_then(|ObjectOnly(gui)| gui.scaling) else {
            return Ok(Self::Stretch);
        };
        Ok(match scaling {
            ScalingRepr::Stretch => Self::Stretch,
            ScalingRepr::Tile { width, height } => Self::Tile {
                size: size(width, height)?,
            },
            ScalingRepr::NineSlice {
                width,
                height,
                border,
                stretch_inner,
            } => {
                let size = size(width, height)?;
                let border = match border {
                    BorderRepr::Uniform(side) => Border::splat(int(side.get())?),
                    BorderRepr::Sides(sides) => sides,
                };
                let sides = [border.left, border.top, border.right, border.bottom];
                if sides.iter().any(|&side| side < 0) {
                    return Err(ScalingError::NegativeBorder);
                }
                let across = i64::from(border.left) + i64::from(border.right);
                let down = i64::from(border.top) + i64::from(border.bottom);
                if across >= i64::from(size.x) || down >= i64::from(size.y) {
                    return Err(ScalingError::BorderTooWide);
                }
                Self::NineSlice {
                    size,
                    border,
                    stretch_inner,
                }
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuiSprite {
    pub(crate) texels: Rect,
    pub(crate) scaling: Scaling,
}

impl GuiSprite {
    pub fn new(texels: IRect, scaling: Scaling) -> Self {
        Self {
            texels: texels.as_rect(),
            scaling,
        }
    }

    #[must_use]
    pub const fn texels(&self) -> Rect {
        self.texels
    }

    #[must_use]
    pub const fn scaling(&self) -> Scaling {
        self.scaling
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scaling_defaults_to_stretch_and_rejects_a_bad_gui_section() {
        let sides = |left, top, right, bottom| Border {
            left,
            top,
            right,
            bottom,
        };
        let nine = |border, stretch_inner| Scaling::NineSlice {
            size: IVec2::new(100, 20),
            border,
            stretch_inner,
        };
        for (json, scaling) in [
            (None, Scaling::Stretch),
            (Some(r#"{"animation": {}}"#), Scaling::Stretch),
            (Some(r#"{"gui": {"extra": 1}}"#), Scaling::Stretch),
            (
                Some(r#"{"gui": {"scaling": {"type": "tile", "width": 16, "height": 8}}}"#),
                Scaling::Tile {
                    size: IVec2::new(16, 8),
                },
            ),
            (
                Some(
                    r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 20, "border": 9}}}"#,
                ),
                nine(Border::splat(9), false),
            ),
            (
                Some(
                    r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 20, "stretch_inner": true,
                    "border": {"left": 20, "top": 0, "right": 79, "bottom": 19}}}}"#,
                ),
                nine(sides(20, 0, 79, 19), true),
            ),
        ] {
            assert_eq!(
                Scaling::read(json.map(str::as_bytes)).ok(),
                Some(scaling),
                "{json:?}"
            );
        }
        for json in [
            "{",
            "[]",
            r#"{"gui": []}"#,
            r#"{"gui": {"scaling": ["stretch"]}}"#,
            r#"{"gui": {"scaling": {"type": "repeat"}}}"#,
            r#"{"gui": {"scaling": {"type": "tile", "width": 16}}}"#,
            r#"{"gui": {"scaling": {"type": "tile", "width": 0, "height": 8}}}"#,
            r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 100, "border": 0}}}"#,
            r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 100, "border": 50}}}"#,
            r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 100, "border": -1}}}"#,
            r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 100,
                "border": {"left": 1, "top": 1, "right": 1}}}}"#,
            r#"{"gui": {"scaling": {"type": "nine_slice", "width": 100, "height": 100,
                "border": {"left": -1, "top": 1, "right": 1, "bottom": 1}}}}"#,
        ] {
            assert!(Scaling::read(Some(json.as_bytes())).is_err(), "{json}");
        }
    }
}
