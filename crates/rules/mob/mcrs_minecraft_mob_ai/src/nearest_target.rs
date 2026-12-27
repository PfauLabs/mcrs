use crate::AiScratch;
use crate::Candidate;
use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_mob_view::Intents;

use crate::Sight;
use crate::combat_test::combat_test;
use crate::combat_test::sees;
use crate::target_goal::TargetGoal;

const UNSEEN_LIMIT: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NearestTarget {
    targets: TargetSet,
    interval: u32,
    keep: Keep,
    gate: Part,
    base: TargetGoal,
    found: Option<EntityUuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetSet {
    AngryPlayer,
    Types(&'static [EntityType]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keep {
    Unseen(Sight),
    Retest,
}

impl NearestTarget {
    #[must_use]
    pub fn new(targets: TargetSet, interval: u32, keep: Keep, gate: Part) -> Self {
        Self {
            targets,
            interval,
            keep,
            gate,
            base: TargetGoal::default(),
            found: None,
        }
    }

    pub fn can_start<W, P>(&mut self, turn: &Turn<'_, W, P>, scratch: &mut AiScratch) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        self.found = self.find(turn, scratch);
        self.found.is_some()
    }

    fn find<W, P>(&self, turn: &Turn<'_, W, P>, scratch: &mut AiScratch) -> Option<EntityUuid>
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        if self.interval > 0 && turn.random(self.gate).below(self.interval.div_ceil(2)) != 0 {
            return None;
        }
        let range = turn.combat.follow_range;
        let attackable = |candidate: &Candidate| {
            combat_test(turn.view, turn.combat.difficulty, candidate, Some(range))
        };
        match self.targets {
            TargetSet::AngryPlayer => turn
                .world
                .candidate(turn.combat.angry_at?)
                .filter(|candidate| {
                    candidate.kind == EntityType::Player
                        && attackable(candidate)
                        && sees(turn, candidate)
                })
                .map(|candidate| candidate.key),
            TargetSet::Types(types) => {
                let eye = turn.view.eye();
                let found = &mut scratch.targets;
                found.clear();
                let bounds = turn.combat.bounds.inflate(DVec3::splat(range));
                turn.world.each_of_types(bounds, types, |candidate| {
                    if attackable(&candidate) {
                        found.push((candidate.position.distance_squared(eye), candidate));
                    }
                });
                loop {
                    let (nearest, _) =
                        found
                            .iter()
                            .enumerate()
                            .min_by(|(_, (near, a)), (_, (far, b))| {
                                near.total_cmp(far).then(a.key.cmp(&b.key))
                            })?;
                    let (_, candidate) = found.swap_remove(nearest);
                    if sees(turn, &candidate) {
                        return Some(candidate.key);
                    }
                }
            }
        }
    }

    pub fn start(&mut self, intents: &mut Intents) {
        if let Some(found) = self.found.take() {
            self.base.start(found, intents);
        }
    }

    pub fn can_continue<W, P>(&mut self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        match self.keep {
            Keep::Unseen(sight) => self.base.can_continue(turn, sight, UNSEEN_LIMIT),
            Keep::Retest => {
                self.base.holds(turn)
                    && self
                        .base
                        .target()
                        .and_then(|key| turn.world.candidate(key))
                        .is_some_and(|target| {
                            let range = Some(turn.combat.follow_range);
                            combat_test(turn.view, turn.combat.difficulty, &target, range)
                                && sees(turn, &target)
                        })
            }
        }
    }

    pub fn stop<W: ?Sized, P: ?Sized>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents) {
        self.base.stop(turn, intents);
    }
}
