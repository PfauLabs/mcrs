use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TakenTarget(Option<EntityUuid>);

impl TakenTarget {
    #[must_use]
    pub const fn get(self) -> Option<EntityUuid> {
        self.0
    }

    pub fn start(&mut self, target: EntityUuid) {
        self.0 = Some(target);
    }

    #[must_use]
    pub fn holds(self, stored: Option<EntityUuid>) -> bool {
        self.0.is_some() && stored == self.0
    }

    pub fn stop(&mut self) -> Option<EntityUuid> {
        self.0.take()
    }
}
