use bevy_ecs::bundle::Bundle;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Has, With, Without};
use bevy_ecs::system::{Commands, In, Query, Res, ResMut, SystemParam};
use bevy_math::DVec3;
use bevy_tasks::{AsyncComputeTaskPool, TaskPool};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_bridge::{DimInputs, HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_cells::{ClosedDoor, DimSubAppHandle};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared, PrepareJoin, ToDim};
use mcrs_minecraft_engine_connection::server_side_connection_event::{Join, Login, LoginRefusal};
use mcrs_minecraft_engine_connection::{ServerSideConnection, TickWake, WakingTask};
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave};
use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
use mcrs_minecraft_engine_player_state::{
    ClientChatMode, ClientInfo, ClientLocale, ClientViewDistance, PlayerAppearance,
};
use mcrs_minecraft_engine_session::{Place, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::{
    GameProfile, InboundPlayerDespawn, InboundPlayerSpawn, PersistedError, PersistedRegistry,
    PersistedSnapshot, SavedSpawn, SpawnOverride,
};
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{PlayerDat, SaveError, player_dat_path, read_player_dat};
use mcrs_minecraft_text::Text;
use std::mem;
use std::task::Poll;

use crate::session_state::{ConfigurationStep, SessionsById};
use mcrs_minecraft_engine_bus::DisconnectCause;

#[derive(SystemParam)]
pub(crate) struct JoinSources<'w> {
    save: Option<Res<'w, WorldSave>>,
    saved_spawn: Option<Res<'w, SavedSpawn>>,
    spawn_override: Option<Res<'w, SpawnOverride>>,
    registry: Res<'w, PersistedRegistry>,
}

impl JoinSources<'_> {
    fn saved_player(
        &self,
        profile: &GameProfile,
        file: Result<Option<PlayerDat>, SaveError>,
    ) -> SavedPlayer {
        let Some(save) = self.save.as_ref() else {
            return SavedPlayer::default();
        };
        match file {
            Ok(None) => SavedPlayer::default(),
            Ok(Some(dat)) => {
                let path = player_dat_path(&save.0, profile.id);
                let dimension = dat.dimension();
                let snapshot = PersistedSnapshot::from_dat(dat, &self.registry, &path)
                    .unwrap_or_else(|err| {
                        tracing::error!("player data not loaded, never saving it: {err}");
                        PersistedSnapshot::unreadable()
                    });
                SavedPlayer {
                    dimension,
                    snapshot,
                }
            }
            Err(err) => {
                tracing::error!(uuid = %profile.id, "player data unreadable, joining empty and never saved: {err}");
                SavedPlayer::unreadable()
            }
        }
    }

    fn joining_player(&self, profile: &GameProfile, saved: SavedPlayer) -> JoiningPlayer {
        let SavedPlayer {
            dimension,
            mut snapshot,
        } = saved;
        let spawn = self.saved_spawn.as_deref();
        let spawn_override = self.spawn_override.as_deref().map(|spawn| spawn.0);
        let pose = join_placement(&snapshot, spawn, spawn_override).unwrap_or_else(|err| {
            tracing::error!(uuid = %profile.id, "player pose not loaded, never saving it: {err}");
            snapshot = PersistedSnapshot::unreadable();
            join_placement(&snapshot, spawn, spawn_override).unwrap_or_else(|err| {
                tracing::error!(uuid = %profile.id, "no join pose for an unreadable snapshot: {err}");
                JoinPose::Facing(Rotation::new(0.0, 0.0))
            })
        });
        JoiningPlayer {
            request: JoinRequest {
                destination: match dimension {
                    _ if spawn_override.is_some() => Destination::FirstDimension,
                    Some(key) => Destination::Saved(key),
                    None => Destination::WorldSpawn,
                },
                pose,
                spawn_rotation: spawn.map(SavedSpawn::rotation).unwrap_or_default(),
            },
            snapshot: EntrySnapshot(snapshot),
        }
    }
}

#[derive(Default)]
struct SavedPlayer {
    dimension: Option<ResourceKeyBuf<Dimension>>,
    snapshot: PersistedSnapshot,
}

impl SavedPlayer {
    fn unreadable() -> Self {
        Self {
            dimension: None,
            snapshot: PersistedSnapshot::unreadable(),
        }
    }
}

#[derive(Bundle)]
struct JoiningPlayer {
    request: JoinRequest,
    snapshot: EntrySnapshot,
}

#[derive(Component)]
pub(crate) struct PlayerFileRead(WakingTask<Result<Option<PlayerDat>, SaveError>>);

#[derive(Component)]
pub(crate) struct OutdatedPlayerFile;

#[derive(Component, Debug)]
pub(crate) struct JoinRequest {
    destination: Destination,
    pose: JoinPose,
    spawn_rotation: Rotation,
}

#[derive(Debug)]
enum Destination {
    Saved(ResourceKeyBuf<Dimension>),
    WorldSpawn,
    FirstDimension,
}

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PreparedJoin {
    dim: Entity,
    pose: JoinPose,
}

impl PreparedJoin {
    pub(crate) fn is_for(&self, place: Place) -> bool {
        place == Place::Preparing(self.dim)
    }
}

#[derive(Component, Debug)]
pub(crate) struct EntrySnapshot(PersistedSnapshot);

impl EntrySnapshot {
    fn write_pose(&mut self, join: &PreparedJoin) {
        match join.pose {
            JoinPose::At(transform) => self.0.insert_transform(transform),
            JoinPose::Facing(rotation) => {
                self.0.remove("Pos");
                self.0.insert_rotation(rotation);
            }
        }
    }
}

impl From<&JoinPrepared> for PreparedJoin {
    fn from(&JoinPrepared { dim, pose, .. }: &JoinPrepared) -> Self {
        Self { dim, pose }
    }
}

fn join_placement(
    snapshot: &PersistedSnapshot,
    spawn: Option<&SavedSpawn>,
    spawn_override: Option<DVec3>,
) -> Result<JoinPose, PersistedError> {
    let pos = snapshot.pos()?;
    let rotation = match snapshot.rotation()? {
        Some([yaw, pitch]) => Rotation::new(yaw, pitch),
        None => spawn.map(SavedSpawn::rotation).unwrap_or_default(),
    };
    Ok(match spawn_override.or(pos) {
        Some(translation) => JoinPose::At(Transform {
            translation,
            rotation,
        }),
        None => JoinPose::Facing(rotation),
    })
}

pub(crate) fn finish_reads(
    mut reads: Query<(Entity, &GameProfile, &mut PlayerFileRead)>,
    sources: JoinSources,
    mut commands: Commands,
) {
    for (anchor, profile, mut read) in &mut reads {
        let saved = match read.0.poll() {
            Poll::Pending => continue,
            Poll::Ready(Some(file)) => sources.saved_player(profile, file),
            Poll::Ready(None) => {
                tracing::error!(uuid = %profile.id, "the read of the player data panicked, joining empty and never saved");
                SavedPlayer::unreadable()
            }
        };
        commands
            .entity(anchor)
            .try_remove::<PlayerFileRead>()
            .try_insert_if_new(sources.joining_player(profile, saved));
    }
}

pub(crate) fn start_reads(
    connections: Query<(&HostAnchorRef, &ConfigurationStep)>,
    unread: Query<
        (Entity, &GameProfile),
        (With<Session>, Without<JoinRequest>, Without<PlayerFileRead>),
    >,
    entering: Query<
        (Entity, &GameProfile),
        (
            With<PreparedJoin>,
            Without<EntrySnapshot>,
            Without<PlayerFileRead>,
        ),
    >,
    sources: JoinSources,
    wake: Res<TickWake>,
    mut commands: Commands,
) {
    let preparing = connections
        .iter()
        .filter(|(_, step)| **step == ConfigurationStep::Preparing)
        .filter_map(|(&HostAnchorRef(anchor), _)| unread.get(anchor).ok());
    for (anchor, profile) in preparing.chain(&entering) {
        let mut anchor = commands.entity(anchor);
        let Some(save) = sources.save.as_ref() else {
            anchor.try_insert_if_new(sources.joining_player(profile, SavedPlayer::default()));
            continue;
        };
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let (world, player) = (save.0.clone(), profile.id);
        let read = WakingTask::spawn(wake.pre_game_waker(), move || {
            read_player_dat(&world, player)
        });
        if let Ok(read) = read {
            anchor.try_insert(PlayerFileRead(read));
        }
    }
}

pub(crate) fn place_joins(
    mut sessions: Query<(
        &Session,
        &GameProfile,
        &mut JoinRequest,
        &mut SessionPlacement,
    )>,
    live_dims: Query<
        (Entity, &ResourceKeyBuf<Dimension>),
        (With<DimSubAppHandle>, Without<ClosedDoor>),
    >,
    closed_doors: Query<(), With<ClosedDoor>>,
    running: Res<RunningDimensions>,
    mut dim_inputs: ResMut<DimInputs>,
) {
    let live = |key: &ResourceKeyBuf<Dimension>| {
        live_dims
            .iter()
            .find(|(_, live)| *live == key)
            .map(|(label, _)| label)
    };
    let world_spawn = running.world_spawn().map(|dimension| dimension.label);
    for (&Session(session), profile, mut request, mut placement) in &mut sessions {
        let left = match placement.place() {
            Place::Unplaced => None,
            Place::Preparing(dim) if closed_doors.contains(dim) => Some(dim),
            Place::Preparing(_) | Place::Joining(_) | Place::InDim(_) => continue,
        };
        let asked = match &request.destination {
            Destination::Saved(key) => live(key),
            Destination::WorldSpawn => world_spawn,
            Destination::FirstDimension => running.iter().next().and_then(|first| live(&first.key)),
        };
        let (dim, pose, closed) = if let Some(dim) = asked {
            (dim, request.pose, None)
        } else {
            let Some(dim) = world_spawn else {
                continue;
            };
            let closed = match &request.destination {
                Destination::Saved(key) => Some(key.clone()),
                Destination::WorldSpawn | Destination::FirstDimension => None,
            };
            (dim, JoinPose::Facing(request.spawn_rotation), closed)
        };
        if let Some(left) = left
            && !dim_inputs.send_control(left, ToDim::Despawn(InboundPlayerDespawn { session }))
        {
            tracing::debug!(?left, "an evicted dimension takes no input");
        }
        let join = PrepareJoin { session, pose };
        if dim_inputs.send_control(dim, ToDim::Prepare(join)) {
            placement.set(Place::Preparing(dim));
            if let Some(key) = closed {
                tracing::info!(
                    name = %profile.username,
                    dimension = %key,
                    "the saved dimension is closed; the player joins at the world spawn"
                );
                request.destination = Destination::WorldSpawn;
                request.pose = pose;
            }
        }
    }
}

fn invalid_player_data() -> LoginRefusal {
    LoginRefusal {
        cause: DisconnectCause::InvalidPlayerData,
        reason: Text::translate("multiplayer.disconnect.invalid_player_data", Vec::new()),
    }
}

pub(crate) fn enter_world(
    In(Login {
        entity: connection,
        refusal,
    }): In<Login>,
    mut connections: Query<
        (
            &GameProfile,
            &HostAnchorRef,
            &mut ConnectionState,
            &mut ServerSideConnection,
        ),
        With<ConfigurationStep>,
    >,
    joins: Query<(&SessionPlacement, &PreparedJoin, Has<OutdatedPlayerFile>)>,
    sessions: SessionsById,
    listed: ListedNames,
    mut commands: Commands,
) {
    let Ok((profile, &HostAnchorRef(anchor), mut state, mut con)) = connections.get_mut(connection)
    else {
        return;
    };
    commands
        .entity(connection)
        .try_remove::<ConfigurationStep>();
    let prepared = match refusal {
        Some(refusal) => Err(refusal),
        None => joins
            .get(anchor)
            .ok()
            .filter(|(placement, prepared, _)| prepared.is_for(placement.place()))
            .map(|(.., outdated)| outdated)
            .ok_or_else(invalid_player_data),
    };
    match prepared {
        Ok(outdated) => {
            if outdated {
                commands
                    .entity(anchor)
                    .try_remove::<(EntrySnapshot, PlayerFileRead)>();
            }
            for other in sessions.of(profile.id) {
                if other.anchor != anchor {
                    commands.entity(other.anchor).try_insert(OutdatedPlayerFile);
                }
            }
            state.set_if_neq(ConnectionState::Game);
        }
        Err(LoginRefusal { cause, reason }) => {
            tracing::info!(name = %profile.username, "refused at the entry to the world: {reason:?}");
            con.kick(commands.entity(connection), cause, &reason, &listed.get());
        }
    }
}

pub(crate) fn send_entries(
    mut sessions: Query<(
        Entity,
        &Session,
        &SessionConnection,
        &GameProfile,
        &PreparedJoin,
        &mut EntrySnapshot,
        &mut SessionPlacement,
    )>,
    connections: Query<(
        &ServerSideConnection,
        &ConnectionState,
        Option<(
            &ClientViewDistance,
            &PlayerAppearance,
            &ClientChatMode,
            &ClientLocale,
        )>,
    )>,
    mut dim_inputs: ResMut<DimInputs>,
    running: Res<RunningDimensions>,
    mut commands: Commands,
) {
    for (anchor, &Session(session), connection, profile, prepared, mut entry, mut placement) in
        &mut sessions
    {
        let connection = connection.entity();
        let dim = prepared.dim;
        let Ok((con, state, info)) = connections.get(connection) else {
            continue;
        };
        if *state != ConnectionState::Game || !prepared.is_for(placement.place()) {
            continue;
        }
        commands
            .entity(anchor)
            .try_remove::<(JoinRequest, PreparedJoin, EntrySnapshot)>();
        if let Some((&view_distance, &appearance, &chat_mode, locale)) = info {
            entry.0.insert_client_info(&ClientInfo {
                view_distance,
                appearance,
                chat_mode,
                locale: locale.clone(),
            });
        }
        entry.write_pose(prepared);
        let spawn = InboundPlayerSpawn {
            session,
            profile: profile.clone(),
            snapshot: mem::take(&mut entry.0),
            dimensions: running.iter().map(|open| open.key.clone()).collect(),
        };
        if dim_inputs.send_control(dim, ToDim::Spawn(spawn)) {
            placement.set(Place::Joining(dim));
            commands.trigger(Join { entity: connection });
        } else {
            tracing::error!(?dim, ?session, "a prepared dimension takes no input");
            con.end(
                commands.entity(connection),
                DisconnectCause::DimensionClosed,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_math::DVec3;
    use mcrs_minecraft_save::RespawnData;

    fn spawn() -> SavedSpawn {
        SavedSpawn(RespawnData {
            pos: [100, 64, -50],
            yaw: 30.0,
            pitch: -5.0,
            ..RespawnData::default()
        })
    }

    fn pose_snapshot(at: DVec3, rotation: Option<[f32; 2]>) -> PersistedSnapshot {
        let [yaw, pitch] = rotation.unwrap_or_default();
        let mut snapshot = PersistedSnapshot::default();
        snapshot.insert_transform(Transform {
            translation: at,
            rotation: Rotation::new(yaw, pitch),
        });
        if rotation.is_none() {
            snapshot.remove("Rotation");
        }
        snapshot
    }

    #[test]
    fn a_nan_pos_fails_the_placement_instead_of_taking_the_spawn() {
        let mut snapshot = PersistedSnapshot::default();
        snapshot.put(&["Pos"], &[f64::NAN, 2.0, 3.0]).unwrap();

        assert!(join_placement(&snapshot, Some(&spawn()), None).is_err());
    }

    fn placed_at(pose: JoinPose) -> Transform {
        match pose {
            JoinPose::At(transform) => transform,
            JoinPose::Facing(rotation) => panic!("a file with a pos joins at it, got {rotation:?}"),
        }
    }

    #[test]
    fn a_file_without_pos_leaves_the_position_to_the_spawn_placement() {
        let cases = [
            (Some(spawn()), None, [30.0, -5.0]),
            (Some(spawn()), Some([90.0, 10.0]), [90.0, 10.0]),
            (None, None, [0.0, 0.0]),
        ];
        for (spawn, rotation, expected) in cases {
            let mut snapshot = PersistedSnapshot::default();
            if let Some([yaw, pitch]) = rotation {
                snapshot.insert_rotation(Rotation::new(yaw, pitch));
            }

            let placed = join_placement(&snapshot, spawn.as_ref(), None).unwrap();

            assert_eq!(
                placed,
                JoinPose::Facing(Rotation::new(expected[0], expected[1])),
                "SAVE-PLAYER-001: no position before the spawn placement, rotation {rotation:?} with spawn {:?}",
                spawn.map(|spawn| spawn.0.pos)
            );
        }
    }

    #[test]
    fn the_pos_and_the_rotation_of_a_file_come_before_the_spawn() {
        let at = DVec3::new(1.0, 2.0, 3.0);
        let placed = placed_at(
            join_placement(&pose_snapshot(at, Some([90.0, 10.0])), Some(&spawn()), None).unwrap(),
        );

        assert_eq!(placed.translation, at);
        assert_eq!(
            [placed.rotation.yaw(), placed.rotation.pitch()],
            [90.0, 10.0]
        );
    }

    #[test]
    fn a_rotation_missing_from_a_file_with_a_pos_takes_the_spawn_rotation() {
        let at = DVec3::new(1.0, 2.0, 3.0);
        let placed =
            placed_at(join_placement(&pose_snapshot(at, None), Some(&spawn()), None).unwrap());

        assert_eq!(placed.translation, at);
        assert_eq!(placed.rotation.yaw(), 30.0);
    }

    #[test]
    fn a_spawn_override_replaces_the_position_and_keeps_the_rotation() {
        let at = DVec3::new(1.0, 2.0, 3.0);
        let over = DVec3::new(500.0, 90.0, -40.0);
        let placed = placed_at(
            join_placement(
                &pose_snapshot(at, Some([90.0, 10.0])),
                Some(&spawn()),
                Some(over),
            )
            .unwrap(),
        );

        assert_eq!(placed.translation, over);
        assert_eq!(
            [placed.rotation.yaw(), placed.rotation.pitch()],
            [90.0, 10.0]
        );

        let fresh = placed_at(
            join_placement(&PersistedSnapshot::default(), Some(&spawn()), Some(over)).unwrap(),
        );
        assert_eq!(fresh.translation, over);
    }
}
