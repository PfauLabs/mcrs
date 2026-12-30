use bevy::prelude::*;
use mcrs_minecraft_resource::ResourceLocation;

const NAMESPACE: &str = "minecraft";

#[derive(Clone, Copy)]
pub enum StitchRequest {
    Sprite { region: &'static str },
    Background { region: &'static str },
}

impl StitchRequest {
    pub fn sprite(location: ResourceLocation<'static>) -> Option<Self> {
        (location.namespace() == NAMESPACE).then(|| Self::Sprite {
            region: location.path(),
        })
    }

    pub fn background(texture: ResourceLocation<'static>) -> Option<Self> {
        background_region(texture).map(|region| Self::Background { region })
    }

    pub const fn region(self) -> &'static str {
        match self {
            Self::Sprite { region } | Self::Background { region } => region,
        }
    }
}

pub(crate) fn background_region(texture: ResourceLocation<'static>) -> Option<&'static str> {
    (texture.namespace() == NAMESPACE).then(|| texture.path())
}

#[derive(Resource, Default)]
pub struct StitchRequests(Vec<StitchRequest>);

impl StitchRequests {
    pub fn iter(&self) -> impl Iterator<Item = StitchRequest> + '_ {
        self.0.iter().copied()
    }

    fn insert(&mut self, request: StitchRequest) {
        let region = request.region();
        if !self.0.iter().any(|known| known.region() == region) {
            self.0.push(request);
        }
    }
}

impl Extend<StitchRequest> for StitchRequests {
    fn extend<T: IntoIterator<Item = StitchRequest>>(&mut self, requests: T) {
        for request in requests {
            self.insert(request);
        }
    }
}

impl Extend<&'static str> for StitchRequests {
    fn extend<T: IntoIterator<Item = &'static str>>(&mut self, sprites: T) {
        for region in sprites {
            self.insert(StitchRequest::Sprite { region });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_request_outside_the_minecraft_namespace_is_refused() {
        for (namespace, region) in [("minecraft", Some("hud/heart/full")), ("mymod", None)] {
            let location = ResourceLocation::new(namespace, "hud/heart/full").unwrap();
            assert_eq!(
                StitchRequest::sprite(location).map(StitchRequest::region),
                region,
                "{namespace}"
            );
        }
    }
}
