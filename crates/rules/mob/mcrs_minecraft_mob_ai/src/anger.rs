use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;

const DURATION_DRAW: u64 = 0xA16E_0001;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anger {
    pub end_time: Option<u64>,
    pub target: Option<EntityUuid>,
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngerDuration {
    pub shortest: u32,
    pub longest: u32,
}

impl AngerDuration {
    fn draw(self, stream: &KeyedStream) -> u64 {
        let count = f64::from(self.longest.saturating_sub(self.shortest)) + 1.0;
        u64::from(self.shortest) + (stream.unit(DURATION_DRAW) * count) as u64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngerSenses {
    pub dead_target: Option<EntityUuid>,
    pub attack_target: Option<EntityUuid>,
    pub unreachable_player: Option<EntityUuid>,
    pub difficulty: Difficulty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngerUpdate {
    Keep,
    Stop,
}

impl Anger {
    fn is_angry(&self, game_time: u64) -> bool {
        self.end_time.is_some_and(|end| end > game_time)
    }

    #[must_use]
    pub fn update(
        &mut self,
        game_time: u64,
        senses: AngerSenses,
        duration: AngerDuration,
        stream: &KeyedStream,
    ) -> AngerUpdate {
        let before = self.target;
        if before.is_some() && senses.dead_target == before {
            return self.stop();
        }
        if let Some(target) = senses.attack_target {
            self.target = Some(target);
            self.end_time = Some(game_time.saturating_add(duration.draw(stream)));
        }
        let calmed =
            before.is_some() && !self.is_angry(game_time) && senses.attack_target.is_none();
        let forgiven = before.is_some() && senses.unreachable_player == before;
        if calmed || forgiven || senses.difficulty == Difficulty::Peaceful {
            return self.stop();
        }
        AngerUpdate::Keep
    }

    fn stop(&mut self) -> AngerUpdate {
        *self = Self::default();
        AngerUpdate::Stop
    }
}
