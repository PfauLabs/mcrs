use core::time::Duration;

use bevy::prelude::*;
use mcrs_minecraft_boss_bar::{BossBarFlags, BossBarId, BossBarName, BossBarProgress};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_item::{Text, server_text};
use mcrs_minecraft_numeric::{self as numeric, Ticked};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_clientbound::clientbound::{BossBarOperation, ClientboundBossEvent};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::RawText;

const MOVE_TIME: Duration = Duration::from_millis(100);
const DARKNESS_STEPS: f32 = 80.0;
const DARKER_STEPS_PER_TICK: f32 = 4.0;
const BRIGHTER_STEPS_PER_TICK: f32 = 1.0;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BossBarArrival(u32);

impl BossBarArrival {
    fn after(bars: impl Iterator<Item = Self>) -> Self {
        Self(
            bars.map(|Self(place)| place)
                .max()
                .map_or(0, |last| last.saturating_add(1)),
        )
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BossBarMotion {
    from: f32,
    started: Option<Duration>,
}

impl BossBarMotion {
    const fn at_rest(progress: BossBarProgress) -> Self {
        Self {
            from: progress.0,
            started: None,
        }
    }

    #[must_use]
    pub fn shown(&self, target: BossBarProgress, now: Duration) -> f32 {
        match self.started.map(|started| now.saturating_sub(started)) {
            Some(elapsed) if elapsed < MOVE_TIME => {
                let part = elapsed.as_secs_f32() / MOVE_TIME.as_secs_f32();
                numeric::lerp(part, self.from, target.0)
            }
            _ => target.0,
        }
    }

    #[must_use]
    pub fn is_moving(&self, now: Duration) -> bool {
        self.started
            .is_some_and(|started| now.saturating_sub(started) < MOVE_TIME)
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldDarkness(Ticked<f32>);

impl WorldDarkness {
    #[must_use]
    pub fn at(self, partial_tick: f32) -> f32 {
        self.0.at(partial_tick)
    }
}

type Bar = (
    Entity,
    &'static BossBarId,
    &'static BossBarArrival,
    &'static BossBarProgress,
    &'static BossBarMotion,
);

pub(crate) fn on_boss_event(
    event: On<Received<ClientboundBossEvent<'static>>>,
    bars: Query<Bar>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let known = bars.iter().find(|(_, id, ..)| id.0 == packet.id);
    match (&packet.operation, known) {
        (
            BossBarOperation::Add {
                name,
                progress,
                look,
                flags,
            },
            known,
        ) => {
            let progress = limited(*progress);
            let values = (
                bar_name(name),
                progress,
                BossBarMotion::at_rest(progress),
                *look,
                *flags,
            );
            if let Some((bar, ..)) = known {
                commands.entity(bar).insert(values);
            } else {
                let places = bars.iter().map(|(_, _, arrival, ..)| *arrival);
                commands.spawn((BossBarId(packet.id), BossBarArrival::after(places), values));
            }
        }
        (_, None) => {}
        (BossBarOperation::Remove, Some((bar, ..))) => commands.entity(bar).despawn(),
        (BossBarOperation::UpdateProgress(sent), Some((bar, _, _, progress, motion))) => {
            let now = time.elapsed();
            commands.entity(bar).insert((
                limited(*sent),
                BossBarMotion {
                    from: motion.shown(*progress, now),
                    started: Some(now),
                },
            ));
        }
        (BossBarOperation::UpdateName(name), Some((bar, ..))) => {
            commands.entity(bar).insert(bar_name(name));
        }
        (BossBarOperation::UpdateStyle(look), Some((bar, ..))) => {
            commands.entity(bar).insert(*look);
        }
        (BossBarOperation::UpdateFlags(flags), Some((bar, ..))) => {
            commands.entity(bar).insert(*flags);
        }
    }
}

const fn limited(progress: f32) -> BossBarProgress {
    BossBarProgress(if progress.is_nan() {
        0.0
    } else {
        progress.clamp(0.0, 1.0)
    })
}

fn bar_name(name: &RawText) -> BossBarName {
    let name: Text<Named> = server_text(name).unwrap_or_else(|| Text::text(""));
    BossBarName(name)
}

pub(crate) fn clear_boss_bars(bars: Query<Entity, With<BossBarId>>, mut commands: Commands) {
    for bar in &bars {
        commands.entity(bar).despawn();
    }
}

fn target_darkness(flags: &Query<&BossBarFlags>) -> f32 {
    if flags.iter().any(BossBarFlags::darken_sky) {
        1.0
    } else {
        0.0
    }
}

pub(crate) fn world_darkness_moves(
    connections: Query<&ConnectionState>,
    flags: Query<&BossBarFlags>,
    darkness: Res<WorldDarkness>,
) -> bool {
    matches!(connections.single(), Ok(ConnectionState::Game))
        && darkness.0.current != target_darkness(&flags)
}

pub(crate) fn world_darkness_unsettled(darkness: Res<WorldDarkness>) -> bool {
    darkness.0.previous != darkness.0.current
}

pub(crate) fn settle_world_darkness(mut darkness: ResMut<WorldDarkness>) {
    let settled = WorldDarkness(Ticked::new(darkness.0.current));
    darkness.set_if_neq(settled);
}

pub(crate) fn advance_world_darkness(
    flags: Query<&BossBarFlags>,
    mut darkness: ResMut<WorldDarkness>,
) {
    let mut next = *darkness;
    next.0.current = step_darkness(next.0.current, target_darkness(&flags));
    darkness.set_if_neq(next);
}

fn step_darkness(darkness: f32, target: f32) -> f32 {
    let change = if target > 0.0 {
        DARKER_STEPS_PER_TICK
    } else {
        -BRIGHTER_STEPS_PER_TICK
    };
    ((darkness * DARKNESS_STEPS).round() + change).clamp(0.0, DARKNESS_STEPS) / DARKNESS_STEPS
}

pub(crate) fn reset_world_darkness(mut darkness: ResMut<WorldDarkness>) {
    darkness.set_if_neq(WorldDarkness::default());
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_boss_bar::{BossBarColor, BossBarLook, BossBarStyle};
    use mcrs_minecraft_client_session::LocalPlayer;
    use mcrs_minecraft_client_session_fixtures::TestSession;
    use mcrs_minecraft_item_shape::NoNames;
    use mcrs_minecraft_item_shape_codec::write_text;
    use mcrs_minecraft_server_ticking::{ServerTicking, WorldTicksPlugin};
    use uuid::Uuid;

    use super::*;
    use crate::client_world_plugin::ClientWorldPlugin;

    fn session() -> TestSession {
        let mut session = TestSession::new(ClientWorldPlugin, LocalPlayer);
        session.app.init_resource::<Time<Real>>();
        session
    }

    fn send(session: &mut TestSession, operation: BossBarOperation<'static>) {
        let id = Uuid::from_u128(1);
        session
            .receive(ClientboundBossEvent { id, operation })
            .unwrap();
    }

    fn add(progress: f32, flags: BossBarFlags) -> BossBarOperation<'static> {
        BossBarOperation::Add {
            name: raw_text("bar"),
            progress,
            look: BossBarLook {
                color: BossBarColor::Red,
                style: BossBarStyle::Progress,
            },
            flags,
        }
    }

    fn bar(session: &mut TestSession) -> (BossBarProgress, BossBarMotion) {
        let world = session.app.world_mut();
        let (progress, motion) = world
            .query::<(&BossBarProgress, &BossBarMotion)>()
            .single(world)
            .unwrap();
        (*progress, *motion)
    }

    fn advance(session: &mut TestSession, millis: u64) {
        session
            .app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(millis));
    }

    #[test]
    fn a_progress_update_moves_the_shown_progress_from_where_it_is() {
        let mut session = session();
        send(&mut session, add(0.25, BossBarFlags::new()));
        let shown = |session: &mut TestSession, millis| {
            let (progress, motion) = bar(session);
            motion.shown(progress, Duration::from_millis(millis))
        };
        assert_eq!(shown(&mut session, 0), 0.25);

        send(&mut session, BossBarOperation::UpdateProgress(0.75));
        for (millis, expected) in [(0, 0.25), (50, 0.5), (100, 0.75)] {
            assert_eq!(shown(&mut session, millis), expected, "{millis} ms");
        }

        advance(&mut session, 50);
        send(&mut session, BossBarOperation::UpdateProgress(f32::NAN));
        for (millis, expected) in [(50, 0.5), (100, 0.25), (150, 0.0)] {
            assert_eq!(shown(&mut session, millis), expected, "{millis} ms");
        }
    }

    #[test]
    fn an_add_and_an_update_in_one_frame_give_one_bar_with_the_last_value() {
        let mut session = session();
        send(&mut session, add(0.25, BossBarFlags::new()));
        send(&mut session, add(2.0, BossBarFlags::new()));
        send(&mut session, BossBarOperation::UpdateProgress(0.5));
        let (progress, _) = bar(&mut session);
        assert_eq!(progress, BossBarProgress(0.5));
    }

    #[test]
    fn the_world_darkness_is_full_after_20_ticks_and_gone_after_80() {
        let mut session = session();
        let ticks = |session: &mut TestSession, count| {
            for _ in 0..count {
                session.app.world_mut().run_schedule(FixedUpdate);
            }
            session.app.world().resource::<WorldDarkness>().at(1.0)
        };
        send(
            &mut session,
            add(1.0, BossBarFlags::new().with_darken_sky(true)),
        );
        assert_eq!(ticks(&mut session, 20), 1.0);
        send(&mut session, BossBarOperation::Remove);
        assert_eq!(ticks(&mut session, 80), 0.0);
    }

    #[test]
    fn a_frozen_world_keeps_its_darkness_in_each_part_of_a_tick() {
        let mut session = session();
        session.app.add_plugins(WorldTicksPlugin);
        send(
            &mut session,
            add(1.0, BossBarFlags::new().with_darken_sky(true)),
        );
        let tick = |session: &mut TestSession| {
            session.app.world_mut().run_schedule(FixedUpdate);
            let darkness = *session.app.world().resource::<WorldDarkness>();
            [darkness.at(0.0), darkness.at(1.0)]
        };
        assert_eq!(tick(&mut session), [0.0, 0.05]);

        let mut ticking = ServerTicking::default();
        ticking.frozen = true;
        ticking.decide();
        session.app.insert_resource(ticking);
        assert_eq!(tick(&mut session), [0.05, 0.05]);

        session.app.insert_resource(ServerTicking::default());
        assert_eq!(tick(&mut session), [0.05, 0.1]);
    }

    fn raw_text(value: &'static str) -> RawText<'static> {
        let mut scratch = Vec::new();
        let text = mcrs_minecraft_text::Text::<mcrs_minecraft_text::ItemHover>::text(value);
        write_text(&text, &NoNames, &mut scratch)
            .expect("the text encodes")
            .into_owned()
    }
}
