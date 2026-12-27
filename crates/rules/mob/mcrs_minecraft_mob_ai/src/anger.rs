use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Candidate;
use crate::PlayerFlags;

const DURATION_DRAW: u64 = 0xA16E_0001;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anger {
    pub end_time: Option<u64>,
    pub target: Option<EntityUuid>,
    pub forgiven_hit: Option<u64>,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngerSenses {
    pub angry_at: Option<Candidate>,
    pub stored_target: Option<EntityUuid>,
    pub attack_target: Option<EntityUuid>,
    pub hurt_by: Option<HurtBy>,
    pub forgive_dead_players: bool,
    pub difficulty: Difficulty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngerUpdate {
    Keep,
    Stop,
}

impl Anger {
    pub(crate) fn forgives(&self, hit: HurtBy) -> bool {
        self.forgiven_hit
            .is_some_and(|forgiven| hit.tick <= forgiven)
    }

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
        let dead = senses.angry_at.is_some_and(|angry_at| {
            let ends_anger = if angry_at.kind == EntityType::Player {
                senses.forgive_dead_players
            } else {
                senses.stored_target == Some(angry_at.key)
            };
            !angry_at.flags.contains(PlayerFlags::ALIVE) && ends_anger
        });
        if dead {
            return self.stop(senses.hurt_by);
        }
        if let Some(target) = senses.attack_target {
            self.target = Some(target);
            self.end_time = Some(game_time.saturating_add(duration.draw(stream)));
        }
        let calmed =
            before.is_some() && !self.is_angry(game_time) && senses.attack_target.is_none();
        let forgiven = senses.angry_at.is_some_and(|angry_at| {
            angry_at.kind == EntityType::Player
                && angry_at.flags.contains(PlayerFlags::INVULNERABLE)
        });
        if calmed || forgiven || senses.difficulty == Difficulty::Peaceful {
            return self.stop(senses.hurt_by);
        }
        AngerUpdate::Keep
    }

    fn stop(&mut self, hurt_by: Option<HurtBy>) -> AngerUpdate {
        *self = Self {
            forgiven_hit: hurt_by.map(|hit| hit.tick).max(self.forgiven_hit),
            ..Self::default()
        };
        AngerUpdate::Stop
    }
}
