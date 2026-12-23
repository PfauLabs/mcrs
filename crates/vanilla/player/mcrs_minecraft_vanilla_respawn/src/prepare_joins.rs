use alloc::vec::Vec;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared, PrepareJoin};
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnAwaitsLight, ColumnLightSettled, ColumnLoading, ColumnTicket, HotTicket, LightGated,
};
use mcrs_minecraft_engine_column_streams::LandedColumns;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{DimensionLabel, RunningDimensions};
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_session::{DimPlayerIndex, PlayerSession};
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, SavedSpawn};
use mcrs_voxel::ColumnPos;

use crate::spawn_site::SpawnSite;

#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct JoinDistance(pub(crate) u8);

impl JoinDistance {
    fn around(self, at: Transform) -> HotTicket {
        HotTicket::new(ColumnPos::from(at.translation), i32::from(self.0))
    }

    fn column_count(self) -> usize {
        let side = usize::from(self.0) * 2 + 1;
        side * side
    }
}

#[derive(Component, Debug)]
pub(crate) struct JoinPreparation {
    session: PlayerSession,
    stage: Stage,
    unready: Vec<ColumnPos>,
    lighting: Vec<ColumnPos>,
}

impl JoinPreparation {
    fn load(&mut self, at: Transform, distance: JoinDistance) {
        self.stage = Stage::Loading(at);
        let columns = ColumnPos::from(at.translation).square(i32::from(distance.0));
        self.unready.extend(columns);
    }
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Placing(Rotation),
    Loading(Transform),
    Ready,
}

pub(crate) fn begin_preparations(
    mut joins: MessageReader<PrepareJoin>,
    site: SpawnSite,
    distance: Res<JoinDistance>,
    mut commands: Commands,
) {
    for &PrepareJoin { session, pose } in joins.read() {
        let mut preparation = JoinPreparation {
            session,
            stage: Stage::Placing(pose.rotation()),
            unready: Vec::with_capacity(distance.column_count()),
            lighting: Vec::with_capacity(distance.column_count()),
        };
        let hold = match pose {
            JoinPose::At(at) => {
                preparation.load(at, *distance);
                distance.around(at)
            }
            JoinPose::Facing(_) => site.join_hold(),
        };
        commands.spawn((preparation, hold));
    }
}

#[derive(Component, Debug)]
pub(crate) struct ResidentSpawn;

pub(crate) fn spawn_site_changed(
    saved: Option<Res<SavedSpawn>>,
    running: Option<Res<RunningDimensions>>,
) -> bool {
    saved.is_some_and(|saved| saved.is_changed())
        || running.is_some_and(|running| running.is_changed())
}

pub(crate) fn keep_spawn_resident(
    site: SpawnSite,
    distance: Res<JoinDistance>,
    mut resident: Query<(Entity, &mut HotTicket), With<ResidentSpawn>>,
    mut tickets: MessageWriter<ColumnTicket>,
    mut commands: Commands,
) {
    let wanted = site.resident_hold(i32::from(distance.0));
    let Ok((entity, mut hold)) = resident.single_mut() else {
        if let Some(wanted) = wanted {
            commands.spawn((ResidentSpawn, wanted));
        }
        return;
    };
    match wanted {
        Some(wanted) if *hold != wanted => hold.move_to(wanted, &mut tickets),
        Some(_) => {}
        None => commands.entity(entity).despawn(),
    }
}

pub(crate) fn cancel_preparations(
    mut despawns: MessageReader<InboundPlayerDespawn>,
    preparations: Query<(Entity, &JoinPreparation)>,
    mut commands: Commands,
) {
    for despawn in despawns.read() {
        for (entity, preparation) in &preparations {
            if preparation.session == despawn.session {
                commands.entity(entity).despawn();
            }
        }
    }
}

pub(crate) fn place_preparations(
    mut preparations: Query<(&mut JoinPreparation, &mut HotTicket)>,
    store: Option<Res<ColumnStoreLink>>,
    site: SpawnSite,
    distance: Res<JoinDistance>,
    mut tickets: MessageWriter<ColumnTicket>,
) {
    let searches = store.is_some_and(|store| store.generates());
    for (mut preparation, mut hold) in &mut preparations {
        let Stage::Placing(rotation) = preparation.stage else {
            continue;
        };
        let found = if searches {
            site.placement()
        } else {
            Some(site.spawn_centre())
        };
        let Some(translation) = found else {
            continue;
        };
        let at = Transform {
            translation,
            rotation,
        };
        hold.move_to(distance.around(at), &mut tickets);
        preparation.load(at, *distance);
    }
}

pub(crate) fn load_preparations(
    mut preparations: Query<&mut JoinPreparation>,
    store: Option<Res<ColumnStoreLink>>,
    light_gated: Option<Res<LightGated>>,
    label: Res<DimensionLabel>,
    columns: LandedColumns,
    mut settled: MessageReader<ColumnLightSettled>,
    mut awaiting_light: MessageWriter<ColumnAwaitsLight>,
    mut prepared: MessageWriter<JoinPrepared>,
) {
    let can_land = |column| store.as_deref().is_some_and(|store| store.can_land(column));
    for &ColumnLightSettled(lit) in settled.read() {
        for mut preparation in &mut preparations {
            preparation.lighting.retain(|&column| column != lit);
        }
    }
    for mut preparation in &mut preparations {
        let Stage::Loading(at) = preparation.stage else {
            continue;
        };
        while let Some(&column) = preparation.unready.last() {
            if can_land(column) {
                let mut around = column.square(1).filter(|&near| can_land(near));
                if !around.all(|near| columns.landed(near)) {
                    break;
                }
                if light_gated.is_some() && column.square(1).all(can_land) {
                    if !columns.lit(column) {
                        break;
                    }
                    awaiting_light.write(ColumnAwaitsLight(column));
                    preparation.lighting.push(column);
                }
            }
            preparation.unready.pop();
        }
        if preparation.unready.is_empty() && preparation.lighting.is_empty() {
            preparation.stage = Stage::Ready;
            prepared.write(JoinPrepared {
                dim: label.0,
                session: preparation.session,
                pose: JoinPose::At(at),
            });
        }
    }
}

pub(crate) fn release_entered(
    preparations: Query<(Entity, &JoinPreparation)>,
    players: Res<DimPlayerIndex>,
    holding: Query<(), With<HotTicket>>,
    loading: Query<(), With<ColumnLoading>>,
    mut commands: Commands,
) {
    for (entity, preparation) in &preparations {
        let player_holds = players
            .0
            .get(&preparation.session)
            .is_some_and(|&player| holding.contains(player) || loading.is_empty());
        if player_holds {
            commands.entity(entity).despawn();
        }
    }
}
