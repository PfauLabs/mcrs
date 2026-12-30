use std::collections::VecDeque;

use glam::DVec3;
use mcrs_minecraft_entity_kind::UpdateInterval;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_trig as trig;

use crate::entity_form::KindData;
use crate::path::{PacketPath, PathStep};
use crate::placement::Placement;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_motion_state::{Rotation, Transform};

pub const MIN_FOLLOW_DISTANCE_SQUARED: f64 = 1e-5;
pub const ORB_STEPS: u8 = 3;
const PLAYER_INTERPOLATION_LENGTH: u32 = 3;

#[must_use]
pub fn interpolation_length(kind: EntityType, kind_data: Option<&KindData>) -> u32 {
    if let Some(KindData::TeleportDuration(ticks)) = kind_data {
        return (*ticks).max(0).cast_unsigned();
    }
    match (kind, UpdateInterval::of(kind)) {
        (EntityType::Player, _) => PLAYER_INTERPOLATION_LENGTH,
        (EntityType::Interaction, _) | (_, UpdateInterval::Never) => 0,
        (_, UpdateInterval::Ticks(ticks)) => ticks.get(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    end: Placement,
    weight: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    Unchanged,
    Extended,
    Snap(Transform),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interpolation {
    point: Placement,
    segments: VecDeque<Segment>,
    remaining_time: f32,
    total_weight: f32,
    target: Placement,
    settled: Transform,
}

impl Interpolation {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.remaining_time > 0.0
    }

    #[must_use]
    pub fn has_path(&self) -> bool {
        !self.segments.is_empty()
    }

    #[must_use]
    pub fn reference(&self, current: Transform) -> Placement {
        if self.is_active() {
            self.target
        } else {
            current.into()
        }
    }

    #[must_use]
    pub fn stepped_position(&self) -> DVec3 {
        self.settled.translation
    }

    fn clear(&mut self) {
        self.segments.clear();
        self.remaining_time = 0.0;
        self.total_weight = 0.0;
    }

    pub fn start(
        &mut self,
        current: Transform,
        path: Option<PacketPath>,
        rotation: Option<Look>,
        length: u32,
    ) -> Start {
        let end = self.end(current, path.as_ref(), rotation);
        let rotation = end.look;
        let path = path.unwrap_or(PacketPath::Linear(end.position));
        if length == 0 {
            self.clear();
            self.settled = Transform {
                translation: end.position,
                rotation: current.rotation.store(end.look),
            };
            return Start::Snap(self.settled);
        }
        if self.is_active() && self.target == end {
            return Start::Unchanged;
        }
        self.settled = current;
        if let PacketPath::Stepped {
            start_immediately: true,
            ..
        } = path
        {
            self.clear();
        }
        if !self.is_active() {
            self.point = current.into();
        }
        let length = length as f32;
        match path {
            PacketPath::Stepped { steps, .. } if end.position != self.target.position => {
                self.push_steps(&steps, rotation);
            }
            _ => self.push(end, length),
        }
        self.target = end;
        self.remaining_time = length;
        Start::Extended
    }

    pub(crate) fn replace_target(
        &mut self,
        current: Transform,
        path: Option<PacketPath>,
        rotation: Option<Look>,
        length: u32,
    ) -> Start {
        let end = self.end(current, path.as_ref(), rotation);
        if self.target != end {
            self.clear();
        }
        self.start(
            current,
            Some(PacketPath::Linear(end.position)),
            Some(end.look),
            length,
        )
    }

    fn end(
        &self,
        current: Transform,
        path: Option<&PacketPath>,
        rotation: Option<Look>,
    ) -> Placement {
        let reference = self.reference(current);
        let rotation = rotation.unwrap_or(reference.look);
        Placement::new(
            path.and_then(PacketPath::end).unwrap_or(reference.position),
            rotation.yaw,
            rotation.pitch,
        )
    }

    fn push(&mut self, end: Placement, weight: f32) {
        self.segments.push_back(Segment { end, weight });
        self.total_weight += weight;
    }

    fn push_steps(&mut self, steps: &[PathStep], rotation: Look) {
        let from = self.target.look;
        let turns = rotation != from;
        let total: u64 = steps.iter().map(|step| u64::from(step.ticks)).sum();
        let mut reached: u64 = 0;
        for step in steps {
            reached = reached.saturating_add(u64::from(step.ticks));
            let rotation = if turns {
                let share = if total == 0 {
                    1.0
                } else {
                    reached as f32 / total as f32
                };
                Look {
                    yaw: trig::alerp(share, from.yaw, rotation.yaw),
                    pitch: numeric::lerp(share, from.pitch, rotation.pitch),
                }
            } else {
                rotation
            };
            self.push(
                Placement::new(step.position, rotation.yaw, rotation.pitch),
                step.ticks as f32,
            );
        }
    }

    pub fn step(&mut self, current: Transform, tick_speed: f32) -> Transform {
        if !self.is_active() {
            self.segments.clear();
            self.total_weight = 0.0;
            self.settled = current;
            return current;
        }
        self.follow(current);
        let mut distance = tick_speed * self.total_weight / self.remaining_time;
        self.total_weight -= distance;
        self.remaining_time -= tick_speed;
        while let Some(segment) = self.segments.front_mut() {
            if distance < segment.weight {
                let fraction = distance / segment.weight;
                if fraction > 0.0 {
                    self.point = self.point.towards(&segment.end, fraction);
                }
                segment.weight -= distance;
                break;
            }
            distance -= segment.weight;
            self.point = segment.end;
            self.segments.pop_front();
        }
        if self.segments.is_empty() {
            self.clear();
        }
        self.settled = Transform {
            translation: self.point.position,
            rotation: current.rotation.store(self.point.look.remainder_yaw()),
        };
        self.settled
    }

    fn follow(&mut self, current: Transform) {
        let shift = current.translation - self.settled.translation;
        let moves = shift.length_squared() > MIN_FOLLOW_DISTANCE_SQUARED;
        let yaw_change = current.rotation.yaw() - self.settled.rotation.yaw();
        let pitch_change = current.rotation.pitch() - self.settled.rotation.pitch();
        let points = self
            .segments
            .iter_mut()
            .map(|segment| &mut segment.end)
            .chain([&mut self.point, &mut self.target]);
        for point in points {
            if moves {
                point.position += shift;
            }
            point.look.yaw += yaw_change;
            point.look.pitch += pitch_change;
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbTurn {
    target: Look,
    last: Rotation,
    remaining_steps: u8,
}

impl OrbTurn {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.remaining_steps > 0
    }

    #[must_use]
    pub fn reference(&self, current: Rotation) -> Look {
        if self.is_active() {
            self.target
        } else {
            current.into()
        }
    }

    pub fn start(&mut self, current: Rotation, target: Look) {
        self.target = target;
        self.remaining_steps = ORB_STEPS;
        self.last = current;
    }

    #[must_use]
    pub fn step(&mut self, current: Rotation) -> Rotation {
        if !self.is_active() {
            return current;
        }
        self.target.yaw += current.yaw() - self.last.yaw();
        self.target.pitch += current.pitch() - self.last.pitch();
        let fraction = 1.0 / f64::from(self.remaining_steps);
        let (yaw, pitch) = (f64::from(current.yaw()), f64::from(current.pitch()));
        let yaw =
            (yaw + fraction * trig::wrap_degrees_f64(f64::from(self.target.yaw) - yaw)) as f32;
        let pitch = (pitch + fraction * (f64::from(self.target.pitch) - pitch)) as f32;
        let next = current.store(Look { yaw, pitch }.remainder_yaw());
        self.remaining_steps = self.remaining_steps.saturating_sub(1);
        self.last = next;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(z: f64) -> Transform {
        Transform::from_translation(DVec3::new(0.0, 0.0, z))
    }

    fn turned(translation: DVec3, yaw: f32, pitch: f32) -> Transform {
        Transform::from_translation(translation).with_rotation(Rotation::new(yaw, pitch))
    }

    fn linear(z: f64) -> Option<PacketPath> {
        Some(PacketPath::Linear(DVec3::new(0.0, 0.0, z)))
    }

    fn stepped(steps: &[(f64, u32)], start_immediately: bool) -> Option<PacketPath> {
        let steps = steps
            .iter()
            .map(|&(z, ticks)| PathStep {
                position: DVec3::new(0.0, 0.0, z),
                ticks,
            })
            .collect();
        Some(PacketPath::Stepped {
            steps,
            start_immediately,
        })
    }

    fn walk(
        interpolation: &mut Interpolation,
        mut current: Transform,
        ticks: usize,
    ) -> Vec<Transform> {
        let mut transforms = Vec::with_capacity(ticks);
        for _ in 0..ticks {
            current = interpolation.step(current, 1.0);
            transforms.push(current);
        }
        transforms
    }

    fn zs(transforms: &[Transform]) -> Vec<f64> {
        transforms
            .iter()
            .map(|transform| transform.translation.z)
            .collect()
    }

    fn assert_close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-5,
                "{actual:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn a_linear_move_takes_the_interpolation_length_in_equal_steps() {
        let mut interpolation = Interpolation::default();
        let start = interpolation.start(at(0.0), linear(3.0), None, 3);
        assert_eq!(start, Start::Extended);
        assert_close(
            &zs(&walk(&mut interpolation, at(0.0), 4)),
            &[1.0, 2.0, 3.0, 3.0],
        );
        assert!(!interpolation.is_active());
        assert!(!interpolation.has_path());
    }

    #[test]
    fn each_tick_moves_an_even_share_of_the_weight_across_segments() {
        let mut interpolation = Interpolation::default();
        interpolation.start(
            at(0.0),
            stepped(&[(1.0, 1), (3.0, 2), (4.0, 3)], false),
            None,
            3,
        );
        assert_close(
            &zs(&walk(&mut interpolation, at(0.0), 3)),
            &[2.0, 3.0 + 1.0 / 3.0, 4.0],
        );
        assert!(!interpolation.has_path());
    }

    #[test]
    fn a_start_during_a_path_spreads_the_rest_and_the_new_segment_over_the_length() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        assert_close(&[current.translation.z], &[1.0]);
        interpolation.start(current, linear(6.0), None, 3);
        assert_close(
            &zs(&walk(&mut interpolation, current, 3)),
            &[8.0 / 3.0, 13.0 / 3.0, 6.0],
        );
    }

    #[test]
    fn start_immediately_empties_the_path_but_keeps_the_target() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(30.0), None, 3);
        let turn = Some(Look {
            yaw: 90.0,
            pitch: 0.0,
        });
        interpolation.start(at(0.0), stepped(&[(10.0, 1), (30.0, 1)], true), turn, 3);
        let transforms = walk(&mut interpolation, at(0.0), 3);
        assert_close(&zs(&transforms), &[10.0, 20.0, 30.0]);
        let yaws: Vec<f64> = transforms
            .iter()
            .map(|transform| f64::from(transform.rotation.yaw()))
            .collect();
        assert_close(&yaws, &[30.0, 60.0, 90.0]);
    }

    #[test]
    fn start_immediately_starts_from_where_the_entity_is() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(30.0), None, 3);
        interpolation.start(at(0.0), stepped(&[(-3.0, 3)], true), None, 3);
        assert_close(
            &zs(&walk(&mut interpolation, at(0.0), 3)),
            &[-1.0, -2.0, -3.0],
        );
    }

    #[test]
    fn stepped_rotation_turns_in_proportion_to_the_ticks() {
        let mut interpolation = Interpolation::default();
        interpolation.start(
            at(0.0),
            stepped(&[(1.0, 1), (2.0, 3)], false),
            Some(Look {
                yaw: 200.0,
                pitch: 40.0,
            }),
            4,
        );
        let first = interpolation.step(at(0.0), 1.0);
        assert_eq!(
            first.rotation.yaw(),
            -40.0,
            "a quarter of the turn to 200, the short way"
        );
        assert_eq!(first.rotation.pitch(), 10.0);
    }

    #[test]
    fn steps_with_no_ticks_take_the_full_turn_at_once() {
        let mut interpolation = Interpolation::default();
        interpolation.start(
            at(0.0),
            stepped(&[(1.0, 0), (2.0, 0)], false),
            Some(Look {
                yaw: 90.0,
                pitch: 0.0,
            }),
            3,
        );
        let first = interpolation.step(at(0.0), 1.0);
        assert_eq!(first, turned(DVec3::new(0.0, 0.0, 2.0), 90.0, 0.0));
        assert!(!interpolation.is_active());
    }

    #[test]
    fn an_unchanged_target_does_not_restart() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        assert_eq!(
            interpolation.start(current, linear(3.0), None, 3),
            Start::Unchanged
        );
        assert_close(&zs(&walk(&mut interpolation, current, 2)), &[2.0, 3.0]);
    }

    #[test]
    fn the_path_follows_a_move_from_another_cause() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        let lifted = turned(current.translation + DVec3::Y * 10.0, 0.0, 0.0);
        let next = interpolation.step(lifted, 1.0);
        assert_close(&[next.translation.y, next.translation.z], &[10.0, 2.0]);
        let nudged = turned(next.translation + DVec3::Y * 1e-3, 0.0, 0.0);
        let last = interpolation.step(nudged, 1.0);
        assert_eq!(
            last.translation,
            DVec3::new(0.0, 10.0, 3.0),
            "a change below the threshold does not move the path"
        );
    }

    #[test]
    fn a_move_before_a_start_is_not_followed() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        let lifted = turned(current.translation + DVec3::Y * 5.0, 0.0, 0.0);
        interpolation.start(lifted, linear(6.0), None, 3);
        let transforms = walk(&mut interpolation, lifted, 3);
        assert_close(&zs(&transforms), &[8.0 / 3.0, 13.0 / 3.0, 6.0]);
        assert_eq!(
            transforms[0].translation.y, 0.0,
            "the start measures later moves from the lifted position, so the lift is not followed"
        );
    }

    #[test]
    fn a_followed_move_also_moves_the_target_of_the_next_start() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        let lifted = turned(current.translation + DVec3::Y * 10.0, 0.0, 0.0);
        let current = interpolation.step(lifted, 1.0);
        let turn = Some(Look {
            yaw: 90.0,
            pitch: 0.0,
        });
        interpolation.start(current, None, turn, 3);
        let transforms = walk(&mut interpolation, current, 3);
        let heights: Vec<f64> = transforms
            .iter()
            .map(|transform| transform.translation.y)
            .collect();
        assert_close(&heights, &[10.0, 10.0, 10.0]);
        assert_eq!(transforms[2], turned(DVec3::new(0.0, 10.0, 3.0), 90.0, 0.0));
    }

    #[test]
    fn a_turn_from_another_cause_turns_the_rest_of_the_path() {
        let mut interpolation = Interpolation::default();
        interpolation.start(at(0.0), linear(3.0), None, 3);
        let current = interpolation.step(at(0.0), 1.0);
        let nudged = turned(current.translation, 0.5, -0.25);
        let transforms = walk(&mut interpolation, nudged, 2);
        assert_eq!(
            transforms[1],
            turned(DVec3::new(0.0, 0.0, 3.0), 0.5, -0.25),
            "a turn has no threshold"
        );
    }

    #[test]
    fn length_zero_snaps() {
        let mut interpolation = Interpolation::default();
        let start = interpolation.start(at(0.0), linear(3.0), None, 0);
        assert_eq!(start, Start::Snap(at(3.0)));
        assert!(!interpolation.is_active());
    }

    #[test]
    fn the_current_rotation_has_the_limits_and_the_target_keeps_the_raw_look() {
        for (yaw, pitch, current) in [
            (0.0, 120.0, Rotation::new(0.0, 90.0)),
            (0.0, 400.0, Rotation::new(0.0, 40.0)),
            (400.0, 0.0, Rotation::new(40.0, 0.0)),
        ] {
            let look = Look { yaw, pitch };
            let mut interpolation = Interpolation::default();
            interpolation.start(at(0.0), linear(3.0), Some(look), 3);
            let first = interpolation.step(at(0.0), 1.0);
            assert_eq!(interpolation.reference(first).look, look, "{look:?}");
            let last = walk(&mut interpolation, first, 2)[1];
            assert_eq!(last.rotation, current, "CENTS-ROT-001: {look:?}");
            let snap = interpolation.start(at(0.0), linear(3.0), Some(look), 0);
            let snapped = at(3.0).with_rotation(Rotation::default().store(look));
            assert_eq!(snap, Start::Snap(snapped), "CENTS-INTERP-001: {look:?}");
        }
    }
}
