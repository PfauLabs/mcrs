use alloc::vec::Vec;

use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;

use crate::Candidate;
use crate::Combat;
use crate::GoalWorld;
use crate::PlayerRows;
use crate::Sight;
use crate::TargetCandidates;
use crate::Turn;
use crate::combat_test;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearestTarget {
    pub targets: TargetSet,
    pub interval: u32,
    pub filter: TargetFilter,
    pub sight: Sight,
    pub gate: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetSet {
    Players,
    Types(&'static [EntityType]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetFilter {
    Any,
    AngryAt,
}

#[derive(Debug, Default)]
pub struct TargetScratch {
    ranked: Vec<Ranked>,
}

#[derive(Clone, Copy, Debug)]
struct Ranked {
    distance: f64,
    candidate: Candidate,
}

impl NearestTarget {
    #[must_use]
    pub fn find<W, P, C>(
        &self,
        turn: &Turn<'_, W, P>,
        combat: &Combat<'_, C>,
        scratch: &mut TargetScratch,
    ) -> Option<EntityUuid>
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
        C: TargetCandidates + ?Sized,
    {
        if self.interval > 0 && turn.random(self.gate).below(self.interval.div_ceil(2)) != 0 {
            return None;
        }
        scratch.ranked.clear();
        let mut consider = |candidate: Candidate| {
            let range = Some(combat.follow_range);
            let wanted = match self.filter {
                TargetFilter::Any => true,
                TargetFilter::AngryAt => combat
                    .anger
                    .is_some_and(|anger| anger.target == Some(candidate.key)),
            };
            if wanted && combat_test(turn.view, combat.difficulty, &candidate, range) {
                scratch.ranked.push(Ranked {
                    distance: candidate.position.distance_squared(turn.view.position),
                    candidate,
                });
            }
        };
        match self.targets {
            TargetSet::Players => turn.players.players().for_each(|row| consider(row.into())),
            TargetSet::Types(types) => {
                let bounds = Aabb::of_body(turn.view.position, 0.0, turn.view.eye_height);
                combat.candidates.each_of_types(bounds, types, consider);
            }
        }
        scratch
            .ranked
            .sort_unstable_by(|a, b| a.distance.total_cmp(&b.distance));
        scratch
            .ranked
            .iter()
            .find(|ranked| {
                self.sight == Sight::Ignored
                    || turn
                        .world
                        .line_of_sight(turn.view.position, ranked.candidate.eye())
            })
            .map(|ranked| ranked.candidate.key)
    }
}
