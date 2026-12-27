use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_random::Random;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anger {
    pub end_time: Option<u64>,
    pub target: Option<EntityUuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngerDuration {
    pub shortest: u32,
    pub longest: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngerUpdate {
    Keep,
    Stop,
}

impl Anger {
    #[must_use]
    pub fn is_angry(&self, game_time: u64) -> bool {
        self.end_time.is_some_and(|end| end > game_time)
    }

    #[must_use]
    pub fn update(
        &mut self,
        game_time: u64,
        attack_target: Option<EntityUuid>,
        duration: AngerDuration,
        random: &mut impl Random,
    ) -> AngerUpdate {
        let _ = (game_time, attack_target, duration, random);
        AngerUpdate::Keep
    }
}
