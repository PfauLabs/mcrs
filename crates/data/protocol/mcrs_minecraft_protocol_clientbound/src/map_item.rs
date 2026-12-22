use mcrs_minecraft_map_decoration::map_decoration_type_keys::MapDecorationType;
use mcrs_minecraft_protocol::{Decode, Encode, Error, Result};
use mcrs_minecraft_text::RawText;
use std::borrow::Cow;
use std::io::Write;
use thiserror::Error as ThisError;

const MAP_SIZE: u16 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapArea {
    pub column: u8,
    pub row: u8,
    pub width: u8,
    pub height: u8,
}

impl MapArea {
    fn pixel_count(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }

    fn is_in_map(self) -> bool {
        u16::from(self.column) + u16::from(self.width) <= MAP_SIZE
            && u16::from(self.row) + u16::from(self.height) <= MAP_SIZE
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapRegion<'a> {
    area: MapArea,
    pixels: Cow<'a, [u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ThisError)]
pub enum MapRegionError {
    #[error("a map region has no pixels")]
    Empty,
    #[error("a map region leaves the map")]
    OutsideMap,
    #[error("a map region of {expected} pixels has {actual} bytes")]
    PixelCount { expected: usize, actual: usize },
}

impl<'a> MapRegion<'a> {
    pub fn new(
        area: MapArea,
        pixels: impl Into<Cow<'a, [u8]>>,
    ) -> std::result::Result<Self, MapRegionError> {
        let pixels = pixels.into();
        let expected = area.pixel_count();
        if expected == 0 {
            return Err(MapRegionError::Empty);
        }
        if !area.is_in_map() {
            return Err(MapRegionError::OutsideMap);
        }
        if pixels.len() != expected {
            return Err(MapRegionError::PixelCount {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self { area, pixels })
    }

    #[must_use]
    pub fn area(&self) -> MapArea {
        self.area
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub(crate) fn encode_optional(region: Option<&Self>, mut w: impl Write) -> Result<()> {
        let Some(Self { area, pixels }) = region else {
            return 0u8.encode(w);
        };
        area.width.encode(&mut w)?;
        area.height.encode(&mut w)?;
        area.column.encode(&mut w)?;
        area.row.encode(&mut w)?;
        pixels.encode(w)
    }

    pub(crate) fn decode_optional(r: &mut &'a [u8]) -> Result<Option<Self>> {
        let width = u8::decode(r)?;
        if width == 0 {
            return Ok(None);
        }
        let height = u8::decode(r)?;
        let area = MapArea {
            width,
            height,
            column: u8::decode(r)?,
            row: u8::decode(r)?,
        };
        let sent = <&[u8]>::decode(r)?;
        if height == 0 {
            return Ok(None);
        }
        let pixels = sent.get(..area.pixel_count()).unwrap_or(sent);
        Self::new(area, pixels).map(Some).map_err(Error::other)
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct MapDecoration<'a> {
    pub kind: MapDecorationType,
    pub x: i8,
    pub y: i8,
    pub rotation: i8,
    pub name: Option<RawText<'a>>,
}
