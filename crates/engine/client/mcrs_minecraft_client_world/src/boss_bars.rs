use core::time::Duration;

use bevy::prelude::*;
use mcrs_minecraft_boss_bar::{BossBarFlags, BossBarId, BossBarName, BossBarProgress};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_item::{Text, server_text};
use mcrs_minecraft_numeric::Ticked;
use mcrs_minecraft_protocol_clientbound::clientbound::{BossBarOperation, ClientboundBossEvent};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::RawText;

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
    started: Duration,
}

impl BossBarMotion {
    const fn at_rest(progress: BossBarProgress) -> Self {
        Self {
            from: progress.0,
            started: Duration::ZERO,
        }
    }

    #[must_use]
    pub const fn shown(&self, target: BossBarProgress, _now: Duration) -> f32 {
        target.0
    }

    #[must_use]
    pub const fn is_moving(&self, _now: Duration) -> bool {
        false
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
                    started: now,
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
    BossBarProgress(progress)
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
    if flags.iter().any(|flags| flags.darken_sky()) {
        1.0
    } else {
        0.0
    }
}

pub(crate) fn world_darkness_moves(
    flags: Query<&BossBarFlags>,
    darkness: Res<WorldDarkness>,
) -> bool {
    darkness.0 != Ticked::new(target_darkness(&flags))
}

pub(crate) fn advance_world_darkness(
    flags: Query<&BossBarFlags>,
    mut darkness: ResMut<WorldDarkness>,
) {
    let mut next = *darkness;
    next.0
        .advance(step_darkness(next.0.current, target_darkness(&flags)));
    darkness.set_if_neq(next);
}

const fn step_darkness(darkness: f32, _target: f32) -> f32 {
    darkness
}

pub(crate) fn reset_world_darkness(mut darkness: ResMut<WorldDarkness>) {
    darkness.set_if_neq(WorldDarkness::default());
}
