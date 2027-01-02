use core::num::NonZero;
use mcrs_minecraft_data_value::data_value;

use mcrs_minecraft_codec::ObjectOnly;
use mcrs_minecraft_resource_pack::gcd;
use serde::Deserialize;

use crate::resource_set::ResourceSet;
use crate::sprite_atlas::ARRAY_LAYERS;
use crate::sprite_error::SpriteError;

#[data_value(refuse_null)]
#[derive(Deserialize)]
struct File {
    animation: Option<ObjectOnly<Animation>>,
}

#[derive(Deserialize)]
pub(crate) struct Animation {
    #[serde(default = "one_tick")]
    frametime: NonZero<u32>,
    #[serde(default)]
    pub interpolate: bool,
    width: Option<NonZero<u32>>,
    height: Option<NonZero<u32>>,
    frames: Option<Vec<Frame>>,
}

fn one_tick() -> NonZero<u32> {
    NonZero::<u32>::MIN
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum Frame {
    Index(u32),
    Timed(TimedFrame),
}

#[derive(Clone, Copy, Deserialize)]
struct TimedFrame {
    index: u32,
    time: Option<NonZero<u32>>,
}

impl Frame {
    fn step(&self, default: NonZero<u32>) -> (u32, u32) {
        match *self {
            Frame::Index(index) => (index, default.get()),
            Frame::Timed(TimedFrame { index, time }) => (index, time.unwrap_or(default).get()),
        }
    }
}

pub(crate) fn read(pack: &ResourceSet, png: &str) -> Result<Option<Animation>, SpriteError> {
    let files = pack.files();
    let Some(metadata) = files.metadata(png) else {
        return Ok(None);
    };
    from_json(&metadata.bytes).map_err(|error| SpriteError::Animation {
        path: format!("{png}.mcmeta"),
        pack: files.pack_id(metadata).to_owned(),
        message: error.to_string(),
    })
}

fn from_json(bytes: &[u8]) -> Result<Option<Animation>, serde_json::Error> {
    let ObjectOnly(file) = serde_json::from_slice::<ObjectOnly<File>>(bytes)?;
    Ok(file.animation.map(|ObjectOnly(animation)| animation))
}

impl Animation {
    pub fn frame_size(&self, image: (u32, u32)) -> (u32, u32) {
        match (self.width, self.height) {
            (Some(width), Some(height)) => (width.get(), height.get()),
            (Some(width), None) => (width.get(), image.1),
            (None, Some(height)) => (image.0, height.get()),
            (None, None) => {
                let side = image.0.min(image.1);
                (side, side)
            }
        }
    }

    pub fn frame_count(&self, image: (u32, u32)) -> Option<u32> {
        let whole = |side: u32, frame: u32| {
            side.is_multiple_of(frame)
                .then(|| side.checked_div(frame))
                .flatten()
        };
        let (width, height) = self.frame_size(image);
        whole(image.0, width)?.checked_mul(whole(image.1, height)?)
    }

    pub fn unroll(&self, sprite: &str, total: u32) -> Result<Unrolled, SpriteError> {
        let mut absent = Vec::new();
        let steps: Vec<(u32, u32)> = match &self.frames {
            Some(frames) => frames
                .iter()
                .map(|frame| frame.step(self.frametime))
                .filter(|&(index, _)| {
                    if index >= total {
                        absent.push(index);
                    }
                    index < total
                })
                .collect(),
            None => (0..total)
                .map(|index| (index, self.frametime.get()))
                .collect(),
        };
        let frametime = steps
            .iter()
            .fold(0, |beat, &(_, time)| gcd(beat, time))
            .max(1);
        let length = steps
            .iter()
            .map(|&(_, time)| u64::from(time / frametime))
            .sum();
        if length > ARRAY_LAYERS as u64 {
            return Err(SpriteError::AnimationTooLong {
                id: sprite.to_owned(),
                length,
                limit: ARRAY_LAYERS,
            });
        }
        let frames = if steps.len() < 2 {
            Vec::new()
        } else {
            steps
                .iter()
                .flat_map(|&(index, time)| std::iter::repeat_n(index, (time / frametime) as usize))
                .collect()
        };
        Ok(Unrolled {
            frames,
            frametime,
            absent,
        })
    }
}

#[derive(Default)]
pub(crate) struct Unrolled {
    pub frames: Vec<u32>,
    pub frametime: u32,
    pub absent: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(json: &str) -> Animation {
        from_json(json.as_bytes())
            .expect("the metadata parses")
            .expect("the metadata describes an animation")
    }

    #[test]
    fn metadata_unrolls_into_frames_on_the_common_beat() {
        let timed = animation(
            r#"{"animation": {"frametime": 2, "frames": [0, {"index": 1, "time": 6}, 2]}}"#,
        )
        .unroll("timed", 3)
        .unwrap();
        assert_eq!(timed.frames, [0, 1, 1, 1, 2]);
        assert_eq!(timed.frametime, 2, "the common beat is the shortest step");

        let worn_down = animation(r#"{"animation": {"frames": [0, 9]}}"#);
        let worn_down = worn_down.unroll("worn down", 3).unwrap();
        assert_eq!((worn_down.frames, worn_down.absent), (vec![], vec![9]));

        let grid = animation(r#"{"animation": {"width": 16, "height": 16}}"#);
        assert_eq!(grid.frame_count((48, 32)), Some(6));
        assert_eq!(grid.unroll("grid", 6).unwrap().frames, [0, 1, 2, 3, 4, 5]);

        for (json, size) in [
            (r#"{"animation": {}}"#, (16, 16)),
            (r#"{"animation": {"width": 8}}"#, (8, 96)),
            (r#"{"animation": {"height": 4}}"#, (16, 4)),
            (r#"{"animation": {"width": 8, "height": 4}}"#, (8, 4)),
        ] {
            assert_eq!(animation(json).frame_size((16, 96)), size, "{json}");
        }

        let still = from_json(br#"{"texture": {"blur": true}}"#).expect("the metadata parses");
        assert!(still.is_none());
    }
}
