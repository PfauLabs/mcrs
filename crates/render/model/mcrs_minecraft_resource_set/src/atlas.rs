use crate::anim;
use crate::atlas_notice::AtlasNotice;
use crate::atlas_sources::{Atlases, Listing, Origin};
use crate::resource_set::ResourceSet;
use crate::sprite_atlas::{ArrayPlan, MISSING_SPRITE, SpriteAtlas, SpriteLimits};
use crate::sprite_error::SpriteError;
use crate::sprite_image::{Source, argb, rgba};
use bevy::prelude::*;
use core::num::NonZero;
use mcrs_minecraft_mesh_format::pack::{MAX_SPRITE_ARRAYS, MAX_SPRITES};
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_pack::{RgbaImage, common_side, pack_path};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

pub const MISSING_SPRITE_INDEX: u16 = 0;

const MAX_SPRITE_TEXELS: u64 = 1 << 26;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Opacity {
    Solid,
    Cutout,
    Translucent,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Sprite {
    pub array: u8,
    pub layer: u16,
    pub animation: Option<u16>,
    pub atlas: SpriteAtlas,
}

pub struct Animation {
    pub array: u8,
    pub first_layer: u16,
    pub count: u32,
    pub frametime: u32,
    pub interpolate: bool,
}

struct SpriteArray {
    size: u32,
    layers: Vec<Opacity>,
    pixels: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct SpriteMark {
    sprites: usize,
    layers: Vec<u32>,
}

pub struct SpriteDelta<'a> {
    pub arrays: Vec<ArrayDelta>,
    pub first_sprite: u32,
    pub sprites: &'a [Sprite],
    pub animations: &'a [Animation],
}

pub struct ArrayDelta {
    pub size: u32,
    pub layers: u32,
    pub first: u32,
    pub mips: Vec<Vec<u8>>,
}

#[derive(Resource, Default)]
pub struct ObjectSprites {
    resolved: bevy::platform::collections::HashMap<
        ResourceLocationBuf,
        bevy::platform::collections::HashMap<ResourceLocationBuf, u16>,
    >,
    pending: Vec<(ResourceLocationBuf, ResourceLocationBuf)>,
}

impl ObjectSprites {
    pub fn resolve_or_queue(
        &mut self,
        atlas: ResourceLocation<'_>,
        sprite: ResourceLocation<'_>,
    ) -> Option<u16> {
        if let Some(&id) = self.resolved.get(&atlas).and_then(|map| map.get(&sprite)) {
            return Some(id);
        }
        if !self
            .pending
            .iter()
            .any(|(a, s)| a.as_location() == atlas && s.as_location() == sprite)
        {
            self.pending.push((atlas.to_buf(), sprite.to_buf()));
        }
        None
    }

    pub fn drain_pending(&mut self, into: &mut Vec<(ResourceLocationBuf, ResourceLocationBuf)>) {
        into.append(&mut self.pending);
    }

    pub fn insert(&mut self, atlas: ResourceLocationBuf, sprite: ResourceLocationBuf, id: u16) {
        self.pending.retain(|(a, s)| a != &atlas || s != &sprite);
        self.resolved.entry(atlas).or_default().insert(sprite, id);
    }
}

#[derive(Clone, Copy)]
enum SpritePlacement {
    Model,
    Object,
}

pub struct SpriteRegistry {
    arrays: Vec<SpriteArray>,
    model_sprites: HashMap<String, Result<u16, SpriteError>>,
    block_entity_sprites: HashMap<String, Result<u16, SpriteError>>,
    object_sprites: HashMap<(ResourceLocationBuf, ResourceLocationBuf), u16>,
    table: Vec<Sprite>,
    animations: Vec<Animation>,
    atlases: Atlases,
    limits: SpriteLimits,
    notices: Vec<AtlasNotice>,
}

impl Default for SpriteRegistry {
    fn default() -> Self {
        let missing = Source::missing(SpriteAtlas::Block);
        Self {
            arrays: vec![SpriteArray {
                size: missing.width,
                layers: vec![opacity_of(&missing.data)],
                pixels: missing.data,
            }],
            model_sprites: HashMap::new(),
            block_entity_sprites: HashMap::new(),
            object_sprites: HashMap::new(),
            table: vec![Sprite {
                array: 0,
                layer: 0,
                animation: None,
                atlas: missing.atlas,
            }],
            animations: Vec::new(),
            atlases: Atlases::default(),
            limits: SpriteLimits::default(),
            notices: Vec::new(),
        }
    }
}

impl SpriteRegistry {
    #[expect(
        clippy::len_without_is_empty,
        reason = "the registry is addressed by sprite index and nothing asks whether it is empty"
    )]
    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn sprite(&self, id: u16) -> Option<Sprite> {
        self.table.get(usize::from(id)).copied()
    }

    pub fn side(&self, id: u16) -> Option<u32> {
        let sprite = self.sprite(id)?;
        self.arrays
            .get(usize::from(sprite.array))
            .map(|array| array.size)
    }

    #[must_use]
    pub fn mark(&self) -> SpriteMark {
        SpriteMark {
            sprites: self.table.len(),
            layers: self.arrays.iter().map(SpriteArray::layers).collect(),
        }
    }

    #[must_use]
    pub fn delta(&self, mark: &SpriteMark) -> Option<SpriteDelta<'_>> {
        let sprites = self
            .table
            .get(mark.sprites..)
            .filter(|sprites| !sprites.is_empty())?;
        let arrays = self
            .arrays
            .iter()
            .enumerate()
            .map(|(index, array)| {
                let first = mark.layers.get(index).copied().unwrap_or(0);
                ArrayDelta {
                    size: array.size,
                    layers: array.layers(),
                    first,
                    mips: array.mips(first as usize),
                }
            })
            .collect();
        Some(SpriteDelta {
            arrays,
            first_sprite: mark.sprites as u32,
            sprites,
            animations: &self.animations,
        })
    }

    pub fn atlas(&self, id: u16) -> SpriteAtlas {
        self.sprite(id)
            .map_or(SpriteAtlas::Block, |sprite| sprite.atlas)
    }

    pub fn opacity(&self, id: u16) -> Opacity {
        self.sprite(id)
            .and_then(|sprite| {
                let array = self.arrays.get(usize::from(sprite.array))?;
                array.layers.get(usize::from(sprite.layer)).copied()
            })
            .unwrap_or(Opacity::Translucent)
    }

    pub fn load_atlases(&mut self, pack: &ResourceSet, limits: SpriteLimits) {
        self.atlases = Atlases::load(pack, &mut self.notices);
        let ArrayPlan { limits, sides } = limits.plan(&self.wanted_layers(pack));
        self.limits = limits;
        self.arrays.extend(
            sides
                .into_iter()
                .skip(self.arrays.len())
                .map(SpriteArray::new),
        );
    }

    fn wanted_layers(&self, pack: &ResourceSet) -> BTreeMap<u32, usize> {
        let sprites = self.atlases.sprites(pack);
        let listed = sprites.iter().filter_map(|(id, origin)| match origin {
            Origin::Texture(texture) => {
                let animation = anim::read(pack, texture).ok()?;
                Steps::of(
                    id,
                    image_size(pack, texture)?,
                    animation.as_ref(),
                    SpritePlacement::Model,
                )
                .ok()
            }
            Origin::Permuted { texture, .. } => {
                Steps::of(id, image_size(pack, texture)?, None, SpritePlacement::Model).ok()
            }
            Origin::Region {
                texture,
                region,
                divisor,
            } => {
                let rectangle = region.rectangle(*divisor, image_size(pack, texture)?)?;
                Steps::of(
                    id,
                    (rectangle.width, rectangle.height),
                    None,
                    SpritePlacement::Model,
                )
                .ok()
            }
            Origin::Missing => None,
        });
        let textures: BTreeSet<&str> = pack.block_entity_models().textures().collect();
        let block_entities = textures.into_iter().filter_map(|id| {
            let path = pack_path(ResourceLocation::read(id).ok()?, "textures", "png");
            let (width, height) = image_size(pack, &path)?;
            let side = width.max(height);
            Steps::of(id, (side, side), None, SpritePlacement::Model).ok()
        });
        let mut layers = BTreeMap::new();
        for steps in listed.chain(block_entities) {
            *layers.entry(steps.side).or_default() += steps.frames().len();
        }
        layers
    }

    #[must_use]
    pub fn take_notices(&mut self) -> Vec<AtlasNotice> {
        std::mem::take(&mut self.notices)
    }

    fn source(
        &mut self,
        pack: &ResourceSet,
        location: ResourceLocation<'_>,
    ) -> Result<Source, SpriteError> {
        let path = pack_path(location, "textures", "png");
        match self.atlases.find(pack, location, &mut self.notices) {
            Listing::Listed { atlas, origin } => listed_source(pack, atlas, origin),
            Listing::Unlisted if pack.get(&path).is_some() => {
                Source::read(pack, &path, SpriteAtlas::Block)
            }
            Listing::Removed | Listing::Unlisted => Err(SpriteError::NotInPack { path }),
        }
    }

    pub fn frames(&self, id: u16) -> Vec<&[u8]> {
        let Some(sprite) = self.sprite(id) else {
            return Vec::new();
        };
        let Some(array) = self.arrays.get(usize::from(sprite.array)) else {
            return Vec::new();
        };
        let count = sprite.animation.map_or(1, |index| {
            self.animations
                .get(usize::from(index))
                .map_or(1, |animation| animation.count as usize)
        });
        (0..count)
            .filter_map(|step| array.layer(usize::from(sprite.layer) + step))
            .collect()
    }

    fn array_with_room(
        &mut self,
        id: &str,
        side: u32,
        layers: usize,
        placement: SpritePlacement,
    ) -> Result<(usize, &mut SpriteArray), SpriteError> {
        let side = side.min(self.limits.side);
        let nearest = self
            .arrays
            .iter()
            .enumerate()
            .filter(|(_, array)| {
                array.layers.len() + layers <= self.limits.layers && fits_budget(array.size, layers)
            })
            .min_by_key(|(_, array)| (array.size < side, array.size.abs_diff(side)))
            .map(|(index, array)| (index, array.size));
        let index = match (placement, nearest) {
            (SpritePlacement::Object, Some((index, _))) => Some(index),
            (SpritePlacement::Object, None)
                if self.arrays.len() < MAX_SPRITE_ARRAYS && layers <= self.limits.layers =>
            {
                self.arrays.push(SpriteArray::new(side.min(256)));
                Some(self.arrays.len() - 1)
            }
            (_, Some((index, size))) if size == side => Some(index),
            (SpritePlacement::Model, _)
                if self.arrays.len() < MAX_SPRITE_ARRAYS && layers <= self.limits.layers =>
            {
                self.arrays.push(SpriteArray::new(side));
                Some(self.arrays.len() - 1)
            }
            (_, nearest) => nearest.map(|(index, _)| index),
        };
        index
            .and_then(|index| Some((index, self.arrays.get_mut(index)?)))
            .ok_or_else(|| SpriteError::TooManyArrays {
                id: id.to_owned(),
                side,
                limit: MAX_SPRITE_ARRAYS,
            })
    }

    pub fn intern(&mut self, pack: &ResourceSet, id: &str) -> Result<u16, SpriteError> {
        if let Some(known) = self.model_sprites.get(id) {
            return known.clone();
        }
        let sprite = ResourceLocation::read(id)
            .map_err(SpriteError::from)
            .and_then(|location| {
                if location == MISSING_SPRITE {
                    return Ok(MISSING_SPRITE_INDEX);
                }
                let source = self.source(pack, location)?;
                self.add(id, source, SpritePlacement::Model)
            });
        self.model_sprites.insert(id.to_owned(), sprite.clone());
        sprite
    }

    pub fn intern_block_entity(
        &mut self,
        pack: &ResourceSet,
        id: &str,
    ) -> Result<u16, SpriteError> {
        if let Some(known) = self.block_entity_sprites.get(id) {
            return known.clone();
        }
        let sprite = ResourceLocation::read(id)
            .map_err(SpriteError::from)
            .and_then(|location| {
                let path = pack_path(location, "textures", "png");
                let source = Source::read(pack, &path, SpriteAtlas::Block)?;
                self.add(id, source.padded_square(), SpritePlacement::Model)
            });
        self.block_entity_sprites
            .insert(id.to_owned(), sprite.clone());
        sprite
    }

    pub fn intern_object(
        &mut self,
        pack: &ResourceSet,
        atlas: ResourceLocation<'_>,
        sprite: ResourceLocation<'_>,
    ) -> Option<u16> {
        if !Atlases::is_object_atlas(atlas) {
            return None;
        }
        let key = (atlas.to_buf(), sprite.to_buf());
        if let Some(&id) = self.object_sprites.get(&key) {
            return Some(id);
        }
        let id = if sprite == MISSING_SPRITE {
            MISSING_SPRITE_INDEX
        } else {
            match self
                .atlases
                .find_in(pack, atlas, sprite, &mut self.notices)?
            {
                Listing::Listed {
                    atlas: kind,
                    origin,
                } => {
                    let label = sprite.to_string();
                    listed_source(pack, kind, origin)
                        .and_then(|source| self.add(&label, source, SpritePlacement::Object))
                        .unwrap_or_else(|error| {
                            warn!(
                                "object sprite {sprite} in {atlas} uses the missing texture: {error}"
                            );
                            MISSING_SPRITE_INDEX
                        })
                }
                Listing::Removed | Listing::Unlisted => MISSING_SPRITE_INDEX,
            }
        };
        self.object_sprites.insert(key, id);
        Some(id)
    }

    fn add(
        &mut self,
        id: &str,
        source: Source,
        placement: SpritePlacement,
    ) -> Result<u16, SpriteError> {
        if self.table.len() >= MAX_SPRITES {
            return Err(SpriteError::TooManySprites {
                id: id.to_owned(),
                limit: MAX_SPRITES,
            });
        }
        let steps = Steps::of(
            id,
            (source.width, source.height),
            source.animation.as_ref(),
            placement,
        )?;
        let (frame, side, frames) = (steps.frame, steps.side, steps.frames());
        let mut pixels = Vec::new();
        for row in frames.iter().flat_map(|&index| source.frame(frame, index)) {
            pixels.extend_from_slice(row);
        }
        let opacity = opacity_of(&pixels);

        let (index, array) = self.array_with_room(id, side, frames.len(), placement)?;
        let layer = array.layers.len() as u16;
        array
            .layers
            .extend(std::iter::repeat_n(opacity, frames.len()));
        if frame == (array.size, array.size) {
            array.pixels.extend_from_slice(&pixels);
        } else {
            let count = frames.len() as u32;
            let strip = RgbaImage {
                rgba: pixels,
                width: frame.0,
                height: frame.1 * count,
            };
            let scaled = strip.resized(array.size, array.size * count);
            array.pixels.extend_from_slice(&scaled.rgba);
        }
        let animation = (!steps.sequence.frames.is_empty()).then(|| {
            self.animations.push(Animation {
                array: index as u8,
                first_layer: layer,
                count: frames.len() as u32,
                frametime: steps.sequence.frametime,
                interpolate: source.animation.is_some_and(|a| a.interpolate),
            });
            (self.animations.len() - 1) as u16
        });
        let sprite = self.table.len() as u16;
        self.table.push(Sprite {
            array: index as u8,
            layer,
            animation,
            atlas: source.atlas,
        });
        if !steps.sequence.absent.is_empty() {
            self.notices.push(AtlasNotice::AbsentFrames {
                sprite: id.to_owned(),
                frames: steps.sequence.absent,
            });
        }
        Ok(sprite)
    }
}

fn listed_source(
    pack: &ResourceSet,
    atlas: SpriteAtlas,
    origin: Origin<'_>,
) -> Result<Source, SpriteError> {
    match origin {
        Origin::Texture(texture) => Source::read(pack, &texture, atlas),
        Origin::Permuted { texture, mapping } => {
            let mut source = Source::image(pack, texture, atlas)?;
            for pixel in source.data.as_chunks_mut::<4>().0 {
                *pixel = rgba(mapping.apply(argb(pixel)));
            }
            Ok(source)
        }
        Origin::Region {
            texture,
            region,
            divisor,
        } => {
            let image = Source::image(pack, texture, atlas)?;
            Ok(region
                .rectangle(divisor, (image.width, image.height))
                .map_or_else(
                    || Source::missing(atlas),
                    |rectangle| image.crop(&rectangle),
                ))
        }
        Origin::Missing => Ok(Source::missing(atlas)),
    }
}

struct Steps {
    frame: (u32, u32),
    side: u32,
    sequence: anim::Unrolled,
}

impl Steps {
    fn of(
        id: &str,
        image: (u32, u32),
        animation: Option<&anim::Animation>,
        placement: SpritePlacement,
    ) -> Result<Self, SpriteError> {
        let (frame, sequence) = match animation {
            Some(animation) => {
                let frame = animation.frame_size(image);
                let total =
                    animation
                        .frame_count(image)
                        .ok_or_else(|| SpriteError::FrameNotWhole {
                            id: id.to_owned(),
                            frame,
                            image,
                        })?;
                (frame, animation.unroll(id, total)?)
            }
            None => (image, anim::Unrolled::default()),
        };
        let frames = sequence.frames.len().max(1);
        let side = match placement {
            SpritePlacement::Model => {
                sprite_side(frame, frames).ok_or_else(|| SpriteError::TooLarge {
                    id: id.to_owned(),
                    frame,
                    frames,
                })?
            }
            SpritePlacement::Object => frame.0.max(frame.1),
        };
        Ok(Self {
            frame,
            side,
            sequence,
        })
    }

    fn frames(&self) -> &[u32] {
        if self.sequence.frames.is_empty() {
            &[0]
        } else {
            &self.sequence.frames
        }
    }
}

fn image_size(pack: &ResourceSet, texture: &str) -> Option<(u32, u32)> {
    RgbaImage::png_size(pack.get(texture)?).ok()
}

pub fn sprite_or_missing(sprite: Result<u16, SpriteError>, lacking: &mut Vec<SpriteError>) -> u16 {
    sprite.unwrap_or_else(|error| {
        if !lacking.contains(&error) {
            lacking.push(error);
        }
        MISSING_SPRITE_INDEX
    })
}

fn sprite_side((width, height): (u32, u32), frames: usize) -> Option<u32> {
    let texels = MAX_SPRITE_TEXELS.checked_div(frames as u64)?;
    let limit = u32::try_from(texels.isqrt()).unwrap_or(u32::MAX);
    let side = common_side([width, height], limit);
    (side <= limit).then_some(side)
}

fn fits_budget(side: u32, frames: usize) -> bool {
    u64::from(side)
        .checked_mul(u64::from(side))
        .and_then(|texels| texels.checked_mul(frames as u64))
        .is_some_and(|texels| texels <= MAX_SPRITE_TEXELS)
}

fn opacity_of(pixels: &[u8]) -> Opacity {
    let mut opaque = true;
    let mut binary = true;
    for &[.., alpha] in pixels.as_chunks::<4>().0 {
        if alpha != 255 {
            opaque = false;
        }
        if alpha != 255 && alpha != 0 {
            binary = false;
        }
    }
    match (opaque, binary) {
        (true, _) => Opacity::Solid,
        (false, true) => Opacity::Cutout,
        (false, false) => Opacity::Translucent,
    }
}

impl SpriteArray {
    fn new(size: u32) -> Self {
        Self {
            size,
            layers: Vec::new(),
            pixels: Vec::new(),
        }
    }

    fn layers(&self) -> u32 {
        self.layers.len() as u32
    }

    fn layer(&self, layer: usize) -> Option<&[u8]> {
        let stride = (self.size * self.size * 4) as usize;
        self.pixels.get(layer * stride..(layer + 1) * stride)
    }

    fn mips(&self, from: usize) -> Vec<Vec<u8>> {
        let stride = (self.size * self.size * 4) as usize;
        mip_levels(
            self.pixels.get(from * stride..).unwrap_or_default(),
            self.layers.get(from..).unwrap_or_default(),
            self.size as usize,
        )
    }
}

const TEXEL_BYTES: NonZero<usize> = NonZero::new(4).unwrap();

fn layer_bytes(side: NonZero<usize>) -> Option<NonZero<usize>> {
    side.checked_mul(side)?.checked_mul(TEXEL_BYTES)
}

fn mip_levels(pixels: &[u8], opacities: &[Opacity], size: usize) -> Vec<Vec<u8>> {
    let Some(mut side) = NonZero::new(size) else {
        return Vec::new();
    };
    let Some(mut layer) = layer_bytes(side) else {
        return Vec::new();
    };
    let layers = opacities.len();
    let size = side.get();
    let first_layers = pixels
        .chunks(layer.get())
        .filter(|chunk| chunk.len() == layer.get())
        .zip(opacities);
    let targets: Vec<Option<f32>> = first_layers
        .clone()
        .map(|(layer, &opacity)| {
            (opacity == Opacity::Cutout).then(|| coverage(layer, size * size, 1.0))
        })
        .collect();

    let first: Vec<u8> = first_layers.flat_map(|(layer, _)| layer).copied().collect();
    let mut levels = vec![first];
    while let Some((half_side, half_layer)) = NonZero::new(side.get() / 2)
        .filter(|_| side.get().is_multiple_of(2))
        .and_then(|half_side| Some((half_side, layer_bytes(half_side)?)))
    {
        let (size, half) = (side.get(), half_side.get());
        let Some(previous) = levels.last() else {
            break;
        };
        let mut level = vec![0u8; half_layer.get() * layers];
        let sources = previous.chunks(layer.get());
        let targets_by_layer = level.chunks_mut(half_layer.get()).zip(&targets);
        for (src, (dst, target)) in sources.zip(targets_by_layer) {
            for (index, texel) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (index % half, index / half);
                *texel = downsample_2x2(src, size, x * 2, y * 2);
            }
            if let Some(target) = *target {
                match_coverage(dst, half * half, target);
            }
        }
        levels.push(level);
        side = half_side;
        layer = half_layer;
    }
    levels
}

static SRGB_TO_LINEAR: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|byte| Srgba::gamma_function(byte as f32 / 255.0)));

fn srgb_to_linear(byte: u8) -> f32 {
    SRGB_TO_LINEAR
        .get(usize::from(byte))
        .copied()
        .unwrap_or(0.0)
}

fn linear_to_srgb(light: f32) -> u8 {
    (Srgba::gamma_function_inverse(light) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn coverage(pixels: &[u8], texels: usize, scale: f32) -> f32 {
    let kept = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .take(texels)
        .filter(|&&[.., alpha]| f32::from(alpha) * scale >= 128.0)
        .count();
    kept as f32 / texels as f32
}

fn match_coverage(pixels: &mut [u8], texels: usize, target: f32) {
    let (mut lo, mut hi) = (0.0f32, 4.0f32);
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        if coverage(pixels, texels, mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    for [.., alpha] in pixels.as_chunks_mut::<4>().0.iter_mut().take(texels) {
        *alpha = (f32::from(*alpha) * hi).round().min(255.0) as u8;
    }
}

fn downsample_2x2(src: &[u8], stride: usize, x: usize, y: usize) -> [u8; 4] {
    let mut light = [0f32; 3];
    let mut alpha = 0u32;
    let mut weight = 0f32;
    for dy in 0..2 {
        for dx in 0..2 {
            let start = ((y + dy) * stride + x + dx) * 4;
            let Some(&[r, g, b, a]) = src.get(start..start + 4) else {
                continue;
            };
            for (sum, channel) in light.iter_mut().zip([r, g, b]) {
                *sum += srgb_to_linear(channel) * f32::from(a);
            }
            alpha += u32::from(a);
            weight += f32::from(a);
        }
    }
    if weight == 0.0 {
        return [0; 4];
    }
    let [r, g, b] = light.map(|sum| linear_to_srgb(sum / weight));
    [r, g, b, (alpha / 4) as u8]
}

impl From<Opacity> for Pass {
    fn from(opacity: Opacity) -> Pass {
        match opacity {
            Opacity::Solid => Pass::Solid,
            Opacity::Cutout => Pass::Cutout,
            Opacity::Translucent => Pass::Translucent,
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource_pack::missing_pixels;

    use super::*;
    use crate::atlas_sources::permutation_count;

    fn one_sprite(size: usize, opacity: Opacity, pixels: Vec<u8>) -> SpriteArray {
        SpriteArray {
            size: size as u32,
            layers: vec![opacity],
            pixels,
        }
    }

    fn stencil(size: usize, keep: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut pixels = vec![255u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                pixels[(y * size + x) * 4 + 3] = keep(x, y);
            }
        }
        pixels
    }

    fn level_coverage(level: &[u8]) -> f32 {
        coverage(level, level.len() / 4, 1.0)
    }

    #[test]
    fn a_sprite_without_its_array_goes_into_the_nearest_larger_one_or_the_largest() {
        let mut registry = SpriteRegistry::default();
        registry.arrays.extend([256, 48, 32].map(SpriteArray::new));
        let full = || vec![Opacity::Solid; SpriteLimits::default().layers];
        registry.arrays[0].layers = full();
        assert_eq!(
            registry
                .array_with_room("a", 16, 1, SpritePlacement::Model)
                .unwrap()
                .0,
            3
        );
        registry.arrays[3].layers = full();
        assert_eq!(
            registry
                .array_with_room("b", 16, 1, SpritePlacement::Model)
                .unwrap()
                .0,
            2
        );
        assert_eq!(
            registry
                .array_with_room("c", 512, 1, SpritePlacement::Model)
                .unwrap()
                .0,
            1
        );
        registry.arrays[1].layers = full();
        assert_eq!(
            registry
                .array_with_room("d", 512, 1, SpritePlacement::Model)
                .unwrap()
                .0,
            2
        );
        registry.arrays[2].layers = full();
        assert!(
            registry
                .array_with_room("e", 16, 1, SpritePlacement::Model)
                .is_err()
        );
    }

    #[test]
    fn object_sprites_deduplicate_pending_and_clear_on_insert() {
        let mut objects = ObjectSprites::default();
        let atlas = ResourceLocationBuf::read("minecraft:blocks").unwrap();
        let sprite = ResourceLocationBuf::read("minecraft:block/stone").unwrap();
        assert_eq!(
            objects.resolve_or_queue(atlas.as_location(), sprite.as_location()),
            None
        );
        assert_eq!(
            objects.resolve_or_queue(atlas.as_location(), sprite.as_location()),
            None
        );
        let mut drained = Vec::new();
        objects.drain_pending(&mut drained);
        assert_eq!(drained, [(atlas.clone(), sprite.clone())]);

        assert_eq!(
            objects.resolve_or_queue(atlas.as_location(), sprite.as_location()),
            None
        );
        objects.insert(atlas.clone(), sprite.clone(), 7);
        assert_eq!(
            objects.resolve_or_queue(atlas.as_location(), sprite.as_location()),
            Some(7)
        );
        drained.clear();
        objects.drain_pending(&mut drained);
        assert_eq!(drained, []);
    }

    #[test]
    fn downsampling_averages_light_rather_than_encoded_bytes() {
        let src = [0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0];
        let dst = downsample_2x2(&src, 2, 0, 0);
        assert_eq!(&dst[..3], &[188, 188, 188]);
    }

    #[test]
    fn an_alpha_tested_sprite_keeps_its_coverage_in_every_mip() {
        let size = 16;
        let pixels = stencil(size, |x, y| if (x + y) % 2 == 0 { 255 } else { 0 });
        let levels = one_sprite(size, Opacity::Cutout, pixels).mips(0);
        assert_eq!(levels.len(), 5);
        for (level, data) in levels.iter().enumerate() {
            let kept = level_coverage(data);
            assert!(kept >= 0.5, "level {level} kept only {kept} of the sprite");
        }
    }

    #[test]
    fn a_translucent_sprite_keeps_its_alpha_as_it_is() {
        let size = 16;
        let levels = one_sprite(size, Opacity::Translucent, stencil(size, |_, _| 100)).mips(0);
        for (level, data) in levels.iter().enumerate() {
            let alpha: Vec<u8> = data.iter().skip(3).step_by(4).copied().collect();
            assert!(
                alpha.iter().all(|&a| a == 100),
                "level {level} rescaled a translucent alpha"
            );
        }
    }

    mod jar {
        use super::*;

        #[test]
        fn sprites_and_atlases_read_the_resource_pack() {
            the_mips_of_a_tail_of_stills_match_the_whole_chain();
            sprites_of_different_sizes_land_in_different_arrays();
            a_sequence_that_revisits_a_frame_lays_it_down_twice();
            a_sequence_starting_part_way_through_the_image_starts_there();
            an_animation_names_its_own_layers_whatever_order_the_interning_took();
            a_sprite_is_interned_once();
            every_atlas_parses_and_the_item_trims_permute_into_sprites();
            the_missing_sprite_is_a_generated_checker();
            object_sprites_resolve_across_all_twelve_atlases_and_reject_unknowns();
        }
    }

    fn object_sprites_resolve_across_all_twelve_atlases_and_reject_unknowns() {
        let pack = ResourceSet::corpus().unwrap();
        let mut registry = SpriteRegistry::default();
        registry.load_atlases(pack, SpriteLimits::default());
        assert_eq!(registry.take_notices(), []);
        let rl = |text| ResourceLocation::read(text).unwrap();
        let arrays_before = registry.arrays.len();
        let cases = [
            ("minecraft:banner_patterns", "minecraft:entity/banner/base"),
            ("minecraft:blocks", "minecraft:block/stone"),
            ("minecraft:celestials", "minecraft:sun"),
            ("minecraft:chests", "minecraft:entity/chest/normal"),
            (
                "minecraft:decorated_pot",
                "minecraft:entity/decorated_pot/angler_pottery_pattern",
            ),
            ("minecraft:gui", "minecraft:widget/button"),
            ("minecraft:gui", "minecraft:hud/hotbar"),
            ("minecraft:items", "minecraft:item/diamond"),
            ("minecraft:map_decorations", "minecraft:target_x"),
            ("minecraft:paintings", "minecraft:courbet"),
            ("minecraft:particles", "minecraft:flame"),
            ("minecraft:shield_patterns", "minecraft:entity/shield/base"),
            (
                "minecraft:shulker_boxes",
                "minecraft:entity/shulker/shulker",
            ),
        ];
        for (atlas, sprite) in cases {
            let id = registry.intern_object(pack, rl(atlas), rl(sprite));
            assert!(
                matches!(id, Some(id) if id != MISSING_SPRITE_INDEX),
                "{atlas} {sprite}: {id:?}"
            );
            assert_eq!(registry.intern_object(pack, rl(atlas), rl(sprite)), id);
        }
        assert_eq!(registry.arrays.len(), arrays_before);
        assert!(registry.arrays.iter().all(|array| array.size <= 256));
        assert_eq!(registry.take_notices(), []);
        assert_eq!(
            registry.intern_object(pack, rl("minecraft:blocks"), rl("minecraft:no/such")),
            Some(MISSING_SPRITE_INDEX)
        );
        assert_eq!(
            registry.intern_object(pack, rl("minecraft:blocks"), rl("minecraft:item/diamond")),
            Some(MISSING_SPRITE_INDEX)
        );
        assert_eq!(
            registry.intern_object(pack, rl("minecraft:blocks"), rl(MISSING_SPRITE)),
            Some(MISSING_SPRITE_INDEX)
        );
        assert_eq!(
            registry.intern_object(
                pack,
                rl("minecraft:no_such_atlas"),
                rl("minecraft:block/stone"),
            ),
            None
        );
        assert_eq!(
            registry.intern_object(pack, rl("my:blocks"), rl("minecraft:block/stone")),
            None
        );
    }

    fn the_mips_of_a_tail_of_stills_match_the_whole_chain() {
        let mut registry = SpriteRegistry::default();
        for id in [
            "minecraft:block/stone",
            "minecraft:block/dirt",
            "minecraft:block/oak_leaves",
        ] {
            registry.intern(ResourceSet::corpus().unwrap(), id).unwrap();
        }
        let array = &registry.arrays[0];
        let whole = array.mips(0);
        let tail = array.mips(1);
        assert_eq!(tail.len(), whole.len());
        for (level, (all, some)) in whole.iter().zip(&tail).enumerate() {
            let size = (array.size as usize >> level).max(1);
            let stride = size * size * 4;
            assert_eq!(&all[stride..], &some[..], "level {level}");
        }
    }

    fn sprites_of_different_sizes_land_in_different_arrays() {
        let mut registry = SpriteRegistry::default();
        let small = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/stone")
            .unwrap();
        let large = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/water_flow")
            .unwrap();
        let also_small = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/dirt")
            .unwrap();
        assert_eq!(
            (small, large, also_small),
            (1, 2, 3),
            "ids count up as interned"
        );
        let (small, large, also_small) = (
            registry.sprite(small).unwrap(),
            registry.sprite(large).unwrap(),
            registry.sprite(also_small).unwrap(),
        );
        assert_ne!(small.array, large.array, "16x16 and 32x32 share an array");
        assert_eq!(small.array, also_small.array);
        assert_eq!(
            (small.layer, also_small.layer),
            (1, 2),
            "layers restart per array"
        );
        assert_eq!(large.layer, 0);
        assert_eq!(large.animation, Some(0));

        let sizes: Vec<u32> = registry.arrays.iter().map(|array| array.size).collect();
        assert_eq!(sizes, [16, 32]);
        let counts: Vec<usize> = (0..registry.arrays.len())
            .map(|array| {
                registry
                    .table
                    .iter()
                    .filter(|s| s.array as usize == array)
                    .count()
            })
            .collect();
        assert_eq!(counts, [3, 1]);
        for array in registry.arrays {
            let expected = (array.size * array.size * 4) as usize * array.layers() as usize;
            assert_eq!(array.pixels.len(), expected);
        }
    }

    fn layer(array: &SpriteArray, layer: usize) -> &[u8] {
        array.layer(layer).unwrap()
    }

    fn a_sequence_that_revisits_a_frame_lays_it_down_twice() {
        let mut registry = SpriteRegistry::default();
        registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/lava_still")
            .unwrap();
        let array = &registry.arrays[0];
        assert_eq!(array.layers(), 39);
        assert_eq!(layer(array, 19), layer(array, 21));
        assert_ne!(layer(array, 19), layer(array, 20));
    }

    fn a_sequence_starting_part_way_through_the_image_starts_there() {
        let mut registry = SpriteRegistry::default();
        registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/fire_0")
            .unwrap();
        let array = &registry.arrays[0];
        assert_eq!(array.layers(), 33);
        let stride = (array.size * array.size * 4) as usize;
        let image = ResourceSet::corpus()
            .unwrap()
            .read(&pack_path(
                ResourceLocation::read("minecraft:block/fire_0").unwrap(),
                "textures",
                "png",
            ))
            .unwrap();
        let data = RgbaImage::decode_png(image).unwrap().rgba;
        assert_eq!(layer(array, 1), &data[16 * stride..17 * stride]);
        assert_eq!(layer(array, 17), &data[..stride]);
    }

    fn source_frames(id: &str) -> Vec<Vec<u8>> {
        let bytes = ResourceSet::corpus()
            .unwrap()
            .read(&pack_path(
                ResourceLocation::read(id).unwrap(),
                "textures",
                "png",
            ))
            .unwrap();
        let image = RgbaImage::decode_png(bytes).unwrap();
        let side = image.width as usize;
        let stride = side * side * 4;
        image
            .rgba
            .chunks_exact(stride)
            .map(<[u8]>::to_vec)
            .collect()
    }

    fn an_animation_names_its_own_layers_whatever_order_the_interning_took() {
        let mut registry = SpriteRegistry::default();
        let stone = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/stone")
            .unwrap();
        let kelp = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/kelp")
            .unwrap();
        let dirt = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/dirt")
            .unwrap();
        let seagrass = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/seagrass")
            .unwrap();

        let array = &registry.arrays[0];
        let layer = |index: usize| array.layer(index).unwrap();

        assert_eq!(
            (
                registry.sprite(stone).unwrap().layer,
                registry.sprite(dirt).unwrap().layer,
            ),
            (1, 22),
            "a still takes the layer after whatever came before it"
        );
        assert_eq!(layer(1), &source_frames("minecraft:block/stone")[0][..]);
        assert_eq!(layer(22), &source_frames("minecraft:block/dirt")[0][..]);

        for (id, sprite) in [
            ("minecraft:block/kelp", kelp),
            ("minecraft:block/seagrass", seagrass),
        ] {
            let sprite = registry.sprite(sprite).unwrap();
            let animation =
                &registry.animations[sprite.animation.expect("the sprite animates") as usize];
            let base = animation.first_layer as usize;
            assert_eq!(base, sprite.layer as usize);
            let frames = source_frames(id);
            assert_eq!(animation.count as usize, frames.len());
            for (step, frame) in frames.iter().enumerate().take(animation.count as usize) {
                assert_eq!(layer(base + step), &frame[..], "{id} step {step}");
            }
        }
    }

    #[test]
    fn opacity_is_taken_over_every_frame_rather_than_the_first() {
        let opaque = [255u8, 255, 255, 255];
        let half = [255u8, 255, 255, 128];
        let cut_out = [255u8, 255, 255, 0];
        assert_eq!(opacity_of(&opaque), Opacity::Solid);
        assert_eq!(opacity_of(&[opaque, opaque].concat()), Opacity::Solid);
        assert_eq!(opacity_of(&[opaque, cut_out].concat()), Opacity::Cutout);
        assert_eq!(opacity_of(&[opaque, half].concat()), Opacity::Translucent);
        assert_eq!(opacity_of(&[cut_out, half].concat()), Opacity::Translucent);
    }

    fn a_sprite_is_interned_once() {
        let mut registry = SpriteRegistry::default();
        let first = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/stone")
            .unwrap();
        let again = registry
            .intern(ResourceSet::corpus().unwrap(), "minecraft:block/stone")
            .unwrap();
        assert_eq!(first, again);
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn downsampling_ignores_the_colour_of_transparent_texels() {
        let src = [255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let dst = downsample_2x2(&src, 2, 0, 0);
        assert_eq!(&dst[..3], &[255, 255, 255]);
        assert_eq!(dst[3], 63);
    }

    fn every_atlas_parses_and_the_item_trims_permute_into_sprites() {
        let pack = ResourceSet::corpus().unwrap();
        assert_eq!(permutation_count(pack), 64);
        let mut registry = SpriteRegistry::default();
        registry.load_atlases(pack, SpriteLimits::default());
        assert_eq!(registry.take_notices(), []);
        let quartz = registry
            .intern(pack, "minecraft:trims/items/chestplate_trim_quartz")
            .unwrap();
        let base = registry
            .intern(pack, "minecraft:trims/items/chestplate_trim")
            .unwrap();
        let quartz_pixels = registry.frames(quartz)[0].to_vec();
        let base_pixels = registry.frames(base)[0].to_vec();
        assert_ne!(quartz_pixels, base_pixels);
        for (q, b) in quartz_pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(base_pixels.as_chunks::<4>().0)
        {
            assert_eq!(q[3] == 0, b[3] == 0);
        }
        assert!(
            registry
                .intern(pack, "minecraft:trims/items/chestplate_trim_nope")
                .is_err()
        );
    }

    #[test]
    fn a_filter_removes_a_sprite_but_no_pack_changes_the_missing_one() {
        const STONE: &str = "minecraft/textures/block/stone.png";
        let mut pack = ResourceSet::default();
        for (path, text) in [
            (STONE, ""),
            ("minecraft/textures/missingno.png", "broken"),
            (
                "minecraft/atlases/blocks.json",
                r#"{"sources":[{"type":"directory","source":"block","prefix":"block/"},{"type":"single","resource":"missingno"},{"type":"filter","pattern":{"path":"stone|missingno"}}]}"#,
            ),
        ] {
            pack.add_file(path, text.as_bytes().to_vec()).unwrap();
        }
        let mut registry = SpriteRegistry::default();
        registry.load_atlases(&pack, SpriteLimits::default());
        assert!(
            matches!(
                registry.take_notices().as_slice(),
                [AtlasNotice::ReservedName { .. }]
            ),
            "the source of the reserved name is reported once"
        );
        assert_eq!(
            registry.intern(&pack, "minecraft:block/stone").unwrap_err(),
            SpriteError::NotInPack {
                path: STONE.to_owned()
            }
        );
        let missing = registry.intern(&pack, MISSING_SPRITE).unwrap();
        assert_eq!(registry.frames(missing), [missing_pixels()]);
    }

    fn encoded(width: u32, height: u32) -> Vec<u8> {
        let image: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, 0, 255]))
            .collect();
        let mut encoded = Vec::new();
        let mut encoder = png::Encoder::new(&mut encoded, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&image)
            .unwrap();
        encoded
    }

    #[test]
    fn a_sprite_is_the_whole_image_or_its_whole_frames_or_the_missing_texture() {
        type Frames = Option<((u32, u32), &'static [(u32, u32)])>;
        let cases: [((u32, u32), &str, Frames); 24] = [
            ((32, 16), "", Some(((32, 16), &[(0, 0)]))),
            ((16, 32), "", Some(((16, 32), &[(0, 0)]))),
            ((6, 4), "", Some(((6, 4), &[(0, 0)]))),
            ((16, 32), "{}", Some(((16, 16), &[(0, 0), (0, 16)]))),
            (
                (32, 32),
                r#"{"height":16}"#,
                Some(((32, 16), &[(0, 0), (0, 16)])),
            ),
            (
                (32, 32),
                r#"{"width":16,"height":16}"#,
                Some(((16, 16), &[(0, 0), (16, 0), (0, 16), (16, 16)])),
            ),
            (
                (16, 48),
                r#"{"frames":[{"index":0,"time":2},{"index":1,"time":6},{"index":2,"time":2}]}"#,
                Some(((16, 16), &[(0, 0), (0, 16), (0, 16), (0, 16), (0, 32)])),
            ),
            (
                (16, 48),
                r#"{"frames":[2,7,1]}"#,
                Some(((16, 16), &[(0, 32), (0, 16)])),
            ),
            ((16, 48), r#"{"frames":[2,7]}"#, Some(((16, 16), &[(0, 0)]))),
            ((32, 24), "{}", None),
            ((16, 16), r#"{"width":32}"#, None),
            ((16, 16), r#"{"height":32}"#, None),
            ((16, 32), r#"{"width":0}"#, None),
            ((16, 32), r#"{"height":0}"#, None),
            ((16, 32), r#"{"frametime":0}"#, None),
            ((16, 32), r#"{"frametime":-1}"#, None),
            ((16, 32), r#"{"frames":[0,{"index":1,"time":0}]}"#, None),
            ((16, 32), r#"{"frames":[0,-1]}"#, None),
            ((16, 32), r#"{"frames":[0,{"index":-1}]}"#, None),
            ((16, 32), r#"{"frames":[0,{"index":1,"time":4000}]}"#, None),
            (
                (16, 32),
                r#"{"frames":[{"index":0,"time":4294967295},{"index":1,"time":4294967294}]}"#,
                None,
            ),
            ((200, 199), "", Some(((200, 199), &[(0, 0)]))),
            (
                (199, 200),
                "{\"height\":100}",
                Some(((199, 100), &[(0, 0), (0, 100)])),
            ),
            ((16, 32), "[]", None),
        ];
        for (size, animation, expected) in cases {
            let label = format!("{size:?} {animation}");
            let mut pack = ResourceSet::default();
            pack.add_file("minecraft/textures/block/a.png", encoded(size.0, size.1))
                .unwrap();
            if !animation.is_empty() {
                pack.add_file(
                    "minecraft/textures/block/a.png.mcmeta",
                    format!(r#"{{"animation":{animation}}}"#).into_bytes(),
                )
                .unwrap();
            }
            let mut registry = SpriteRegistry::default();
            let mut lacking = Vec::new();
            let sprite =
                sprite_or_missing(registry.intern(&pack, "minecraft:block/a"), &mut lacking);
            let Some(((width, height), origins)) = expected else {
                assert_eq!(
                    (sprite, lacking.len()),
                    (MISSING_SPRITE_INDEX, 1),
                    "{label}"
                );
                continue;
            };
            assert_eq!(lacking, [], "{label}");
            assert_ne!(sprite, MISSING_SPRITE_INDEX, "{label}");
            let side = registry.side(sprite).unwrap();
            assert_eq!(
                registry.arrays.last().unwrap().mips(0).len(),
                side.trailing_zeros() as usize + 1,
                "{label}: each level halves a whole side"
            );
            let frames = registry.frames(sprite);
            assert_eq!(frames.len(), origins.len(), "{label}");
            for (frame, (left, top)) in frames.iter().zip(origins) {
                for (at, texel) in (0..).zip(frame.as_chunks::<4>().0) {
                    let (x, y) = (at % side, at / side);
                    let nearest = |at: u32, length: u32| (2 * at + 1) * length / (2 * side);
                    let pixel = [left + nearest(x, width), top + nearest(y, height)];
                    assert_eq!(
                        *texel,
                        [pixel[0] as u8, pixel[1] as u8, 0, 255],
                        "{label} at {x} {y}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_unstitched_region_takes_the_pixels_of_its_rectangle_or_the_missing_texture() {
        const GRID: &str = r#""divisor_x":4,"divisor_y":2,"#;
        for (divisors, region, expected) in [
            (
                GRID,
                r#""x":1.9,"y":1,"width":1,"height":1"#,
                vec![1, 1, 0, 255],
            ),
            ("", r#""x":0,"y":0,"width":2,"height":1"#, missing_pixels()),
            (
                GRID,
                r#""x":4,"y":0,"width":1,"height":1"#,
                missing_pixels(),
            ),
        ] {
            let atlas = format!(
                r#"{{"sources":[{{"type":"unstitch","resource":"block/sheet",{divisors}"regions":[{{"sprite":"block/part",{region}}}]}}]}}"#
            );
            let pack = ResourceSet::from_files([
                (
                    "minecraft/textures/block/sheet.png".to_owned(),
                    encoded(4, 2),
                ),
                (
                    "minecraft/atlases/blocks.json".to_owned(),
                    atlas.clone().into_bytes(),
                ),
            ])
            .unwrap();
            let mut registry = SpriteRegistry::default();
            registry.load_atlases(&pack, SpriteLimits::default());
            assert_eq!(registry.take_notices(), []);
            let part = registry.intern(&pack, "minecraft:block/part").unwrap();
            assert_eq!(registry.frames(part), [expected.as_slice()], "{atlas}");
        }
    }

    fn the_missing_sprite_is_a_generated_checker() {
        let mut registry = SpriteRegistry::default();
        let sprite = registry
            .intern(ResourceSet::corpus().unwrap(), MISSING_SPRITE)
            .unwrap();
        let pixels = registry.frames(sprite)[0];
        assert_eq!(pixels.len(), 16 * 16 * 4);
        assert_eq!(&pixels[..4], &[0, 0, 0, 0xFF]);
        assert_eq!(&pixels[8 * 4..8 * 4 + 4], &[0xF8, 0, 0xF8, 0xFF]);
        assert_eq!(registry.opacity(sprite), Opacity::Solid);
    }
}
