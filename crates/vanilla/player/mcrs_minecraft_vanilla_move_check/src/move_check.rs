use std::collections::VecDeque;
use std::time::Instant;

use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_collision_query::{NoEntities, View};
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_core::RelativeFlags;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_move_predict::{
    Change, ChangeStates, ClientTick, Limits, Mode, Outcome, Prediction,
};
use mcrs_minecraft_player_motion_state::{PlayerState, Teleport};
use mcrs_voxel::BoundingBox;

use crate::mismatch_run::{Check, Judgement, Line, Mismatch, MismatchRun};
use crate::move_inbox::ReportedTick;
use crate::near_zone::near_zone;

const SETTLE_TICKS: u64 = 40;
const MOST_OPEN_CHANGES: usize = 4;

#[derive(Component, Debug)]
pub(crate) struct MoveCheck {
    prediction: Prediction,
    told: ToldState,
    ticks: u64,
    sent_at: VecDeque<u64>,
    applied: u64,
    last_change: u64,
    velocity_is_known: bool,
    quiet_until: u64,
    glides: bool,
    uses_item: bool,
    teleport: Option<SentTeleport>,
    run: MismatchRun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SentTeleport {
    id: i32,
    keeps_velocity: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ToldState {
    abilities: Option<Change>,
    attributes: Option<Change>,
    effects: Option<Change>,
}

impl Default for MoveCheck {
    fn default() -> Self {
        let limits = Limits {
            buffer_limit: f64::INFINITY,
            instant_setback_offset: f64::INFINITY,
            max_open_windows: u64::MAX,
            ..Limits::default()
        };
        let mut prediction = Prediction::new(PlayerState::new(DVec3::ZERO), limits);
        prediction.skip(&ClientTick::default());
        Self {
            prediction,
            told: ToldState::default(),
            ticks: 0,
            sent_at: VecDeque::new(),
            applied: 0,
            last_change: 0,
            velocity_is_known: false,
            quiet_until: 0,
            glides: false,
            uses_item: false,
            teleport: None,
            run: MismatchRun::default(),
        }
    }
}

impl MoveCheck {
    pub(crate) fn restart(&mut self) {
        *self = Self {
            run: self.run,
            ..Self::default()
        };
    }

    pub(crate) fn tell(&mut self, change: Change) {
        self.prediction.change(change);
        self.sent_at.push_back(self.ticks);
        self.last_change = self.ticks;
    }

    pub(crate) fn tell_abilities(&mut self, abilities: Change, client_flies: Option<bool>) {
        if let Some(client_flies) = client_flies
            && let Some(Change::Abilities { flying, .. }) = &mut self.told.abilities
        {
            *flying = client_flies;
        }
        if self.told.abilities.replace(abilities) != Some(abilities) {
            self.tell(abilities);
        }
    }

    pub(crate) const fn knows_attributes(&self) -> bool {
        self.told.attributes.is_some()
    }

    pub(crate) fn tell_attributes(&mut self, attributes: Change) {
        if self.told.attributes.replace(attributes) != Some(attributes) {
            self.tell(attributes);
        }
    }

    pub(crate) fn tell_effects(&mut self, effects: Change) {
        if self.told.effects.replace(effects) != Some(effects) {
            self.tell(effects);
        }
    }

    pub(crate) fn note_teleport(&mut self, sync: &TeleportSync) {
        let Some(pending) = sync.pending() else {
            return;
        };
        let sent = SentTeleport {
            id: pending.id,
            keeps_velocity: pending.relative.intersects(RelativeFlags::VELOCITY),
        };
        if self.teleport.replace(sent) == Some(sent) {
            return;
        }
        let from_destination = RelativeFlags::POSITION.union(RelativeFlags::ROTATION);
        self.prediction.teleport(Teleport {
            position: pending.destination.translation,
            velocity: DVec3::ZERO,
            look: pending.destination.rotation.into(),
            relative: pending.relative.difference(from_destination),
        });
    }

    pub(crate) fn accept(&mut self, id: i32, position: DVec3) {
        let Some(sent) = self.teleport.filter(|sent| sent.id == id) else {
            return;
        };
        let refused = self.prediction.accept(position).setback.is_some();
        self.velocity_is_known |= !sent.keeps_velocity && !refused;
    }

    pub(crate) fn tick<W: CollisionWorld>(
        &mut self,
        view: View<'_, W, NoEntities>,
        reported: ReportedTick,
        now: Instant,
        is_exempt: bool,
        is_unpredicted: impl FnOnce(BoundingBox) -> bool,
    ) -> Option<Line> {
        let judgement = self.judge(view, reported, is_exempt, is_unpredicted);
        self.run.judge(judgement, now)
    }

    pub(crate) fn end_run(&mut self, now: Instant) -> Option<Line> {
        self.run.end(now)
    }

    fn judge<W: CollisionWorld>(
        &mut self,
        view: View<'_, W, NoEntities>,
        reported: ReportedTick,
        is_exempt: bool,
        is_unpredicted: impl FnOnce(BoundingBox) -> bool,
    ) -> Judgement {
        self.ticks = self.ticks.saturating_add(1);
        let settled = self.ticks.saturating_sub(SETTLE_TICKS);
        while self.sent_at.pop_front_if(|sent| *sent < settled).is_some() {
            self.applied = self.applied.saturating_add(1);
        }
        let tick = self.complete(reported);
        let open = self.sent_at.len();
        let skips = is_exempt
            || self.ticks < self.quiet_until
            || open > MOST_OPEN_CHANGES
            || (!self.velocity_is_known && open > 0)
            || is_unpredicted(self.zone(&tick));
        if skips {
            self.prediction.skip(&tick);
            self.velocity_is_known = false;
            return Judgement::Skipped;
        }
        let outcome = self.prediction.tick(view, &[], &tick);
        match outcome.mode {
            Mode::Predicted => self.judgement(&outcome, &tick),
            Mode::Resync => {
                self.velocity_is_known = true;
                Judgement::Skipped
            }
            Mode::Coarse => {
                self.velocity_is_known = false;
                Judgement::Skipped
            }
            Mode::Exempt => Judgement::Skipped,
        }
    }

    fn complete(&mut self, reported: ReportedTick) -> ClientTick {
        let mut tick = reported.client;
        self.glides |= reported.starts_glide;
        let released = self.uses_item && tick.item_use == Some(false);
        if self.glides || released {
            self.quiet_until = self.ticks.saturating_add(SETTLE_TICKS);
            self.glides &= !tick.reported.on_ground;
        }
        self.uses_item = tick.item_use.unwrap_or(self.uses_item);
        tick.item_use = self
            .uses_item
            .then(|| !self.prediction.accepted().item_use.using);
        tick.changes = ChangeStates {
            applied: self.applied,
            seen: self.applied.saturating_add(self.sent_at.len() as u64),
        };
        tick
    }

    fn zone(&self, tick: &ClientTick) -> BoundingBox {
        let state = self.prediction.accepted();
        near_zone(
            state.body.position,
            tick.reported.position,
            state.attributes.player_dimensions(state.pose),
        )
    }

    fn judgement(&self, outcome: &Outcome, tick: &ClientTick) -> Judgement {
        let check = if outcome.offset.is_some() {
            match tick.reported.position {
                Some(_) => Check::Offset,
                None => Check::Hover,
            }
        } else if outcome.wrong_on_ground {
            Check::OnGround
        } else if outcome.wrong_horizontal_collision {
            Check::HorizontalCollision
        } else {
            return Judgement::Matched;
        };
        Judgement::Mismatched(Mismatch {
            check,
            offset: outcome.offset.unwrap_or(0.0),
            position: self.prediction.accepted().body.position,
            ticks_since_change: self.ticks.saturating_sub(self.last_change),
        })
    }
}
