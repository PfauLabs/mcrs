use crate::resource_set::ResourceSet;
use crate::sprite_error::SpriteError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColormapKind {
    Grass,
    Foliage,
    DryFoliage,
}

impl ColormapKind {
    const fn path(self) -> &'static str {
        match self {
            Self::Grass => "minecraft/textures/colormap/grass.png",
            Self::Foliage => "minecraft/textures/colormap/foliage.png",
            Self::DryFoliage => "minecraft/textures/colormap/dry_foliage.png",
        }
    }

    #[must_use]
    pub const fn default_color(self) -> u32 {
        match self {
            Self::Grass => 0xff00ff,
            Self::Foliage => 0x48b518,
            Self::DryFoliage => 0x5c3c32,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Colormap {
    kind: ColormapKind,
    colors: Vec<[u8; 4]>,
}

impl Colormap {
    pub fn load(pack: &ResourceSet, kind: ColormapKind, failures: &mut Vec<SpriteError>) -> Self {
        let colors = read(pack, kind.path()).unwrap_or_else(|error| {
            failures.push(error);
            Vec::new()
        });
        Self { kind, colors }
    }

    #[must_use]
    pub fn sample(&self, temperature: f32, downfall: f32) -> u32 {
        let temperature = f64::from(temperature.clamp(0.0, 1.0));
        let downfall = f64::from(downfall.clamp(0.0, 1.0)) * temperature;
        let x = ((1.0 - temperature) * 255.0) as usize;
        let y = ((1.0 - downfall) * 255.0) as usize;
        match self.colors.get(y << 8 | x) {
            Some(&[r, g, b, _]) => u32::from_be_bytes([0, r, g, b]),
            None => self.kind.default_color(),
        }
    }
}

fn read(pack: &ResourceSet, path: &str) -> Result<Vec<[u8; 4]>, SpriteError> {
    let image = pack.files().image(path)?;
    Ok(image.rgba.as_chunks::<4>().0.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colormap_is_a_list_of_colours_with_a_default_past_its_end() {
        let encoded = |side: u32| {
            let image: Vec<u8> = (0..side * side)
                .flat_map(|index| {
                    let [_, r, g, b] = index.to_be_bytes();
                    [r, g, b, 255]
                })
                .collect();
            crate::sprite_image::encoded_rgba(side, side, &image)
        };
        for (file, expected, reports) in [
            (Some(encoded(256)), Some(44338), 0),
            (Some(encoded(512)), Some(86 * 512 + 306), 0),
            (Some(encoded(16)), None, 0),
            (Some(b"broken".to_vec()), None, 1),
            (None, None, 1),
        ] {
            for (kind, default) in [
                (ColormapKind::Grass, 0xff00ff),
                (ColormapKind::Foliage, 0x48b518),
                (ColormapKind::DryFoliage, 0x5c3c32),
            ] {
                let mut pack = ResourceSet::default();
                if let Some(file) = file.clone() {
                    pack.add_file(kind.path(), file).unwrap();
                }
                let mut failures = Vec::new();
                let colormap = Colormap::load(&pack, kind, &mut failures);
                assert_eq!(
                    (colormap.sample(0.8, 0.4), failures.len()),
                    (expected.unwrap_or(default), reports),
                    "{kind:?}"
                );
            }
        }
    }
}
