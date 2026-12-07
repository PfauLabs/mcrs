use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::hash::Hash;
use core::hash::Hasher;

use crate::entity_form::EntityForm;
use crate::float_key;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct MapDecorations(Cow<'static, [MapDecoration]>);

impl MapDecorations {
    #[must_use]
    pub fn new(decorations: impl IntoIterator<Item = MapDecoration>) -> Option<Self> {
        let mut decorations: Vec<MapDecoration> = decorations.into_iter().collect();
        decorations.sort_unstable_by(|left, right| left.key.cmp(&right.key));
        let is_unique = decorations.is_sorted_by(|left, right| left.key < right.key);
        is_unique.then_some(Self(Cow::Owned(decorations)))
    }

    #[must_use]
    pub fn decorations(&self) -> &[MapDecoration] {
        &self.0
    }
}

impl EntityForm for MapDecorations {
    fn borrow_static(&'static self) -> Self {
        Self(Cow::Borrowed(&self.0))
    }
}

#[derive(Clone, Debug)]
pub struct MapDecoration {
    pub key: Box<str>,
    pub kind: MapDecorationTypeId,
    pub x: f64,
    pub z: f64,
    pub rotation: f32,
}

impl PartialEq for MapDecoration {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.kind == other.kind
            && float_key::of_f64(self.x) == float_key::of_f64(other.x)
            && float_key::of_f64(self.z) == float_key::of_f64(other.z)
            && float_key::of_f32(self.rotation) == float_key::of_f32(other.rotation)
    }
}

impl Eq for MapDecoration {}

impl Hash for MapDecoration {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
        self.kind.hash(state);
        float_key::of_f64(self.x).hash(state);
        float_key::of_f64(self.z).hash(state);
        float_key::of_f32(self.rotation).hash(state);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MapDecorationTypeId(pub u16);
