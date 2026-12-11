use crate::Kind;

use crate::Prototype;

pub trait Prototypes {
    fn prototype(&self, kind: Kind) -> Option<&Prototype>;
}

impl Prototypes for [Prototype] {
    fn prototype(&self, kind: Kind) -> Option<&Prototype> {
        self.get(usize::from(kind.0))
    }
}
