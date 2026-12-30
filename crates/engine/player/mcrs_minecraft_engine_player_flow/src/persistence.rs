use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, Res, ResMut, Resource, With};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, ParallelSlice};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_core::{MaxViewDistance, VERSION};
use mcrs_minecraft_engine_dimension::{InDimension, WorldSave};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{
    Dying, DyingCause, Health, HurtTimers, InitialHealth, player_max_health, spawn_health,
};
use mcrs_minecraft_engine_mob_attributes::{
    AttributeEdit, Attributes, CarriedPlayerAttributes, SavedPlayerAttributes,
};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_value::{FrozenTicks, PlayerSprinting, ShiftKey};
use mcrs_minecraft_environment_damage::{Air, FireTicks};
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_motion_state::{FallDistance, OnGround, Rotation, Transform};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{
    PlayerDat, player_dat_path, read_player_dat, uuid_to_int_array, write_player_dat,
};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::ops::Range;
use std::path::PathBuf;
use tracing::error;

use crate::op_level::AnnouncedOpLevel;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_player_state::{
    CarriedFileState, ClientChatMode, ClientInfo, ClientLocale, ClientViewDistance, Ints,
    ListedGameMode, NanPos, PlayerAppearance, PlayerFood, PortalCooldown, SavedTransform,
    SentAbilities, TeleportSync, state_keys,
};
use mcrs_minecraft_engine_shared::{
    BackgroundWriter, CaptureCause, GameProfile, OutboundPlayerLeft, OutboundPlayerReleased,
    PersistScope, PersistedAppExt, PersistedError, PersistedForm, PersistedRegistry,
    PersistedSnapshot, PlayerFlying, WriteJob, decode_persisted, encode_persisted,
};

const POSE_KEYS: &[&str] = &["Pos", "Rotation"];
const GAME_TYPE_KEYS: &[&str] = &["playerGameType"];
const ABILITIES_KEY: &str = "abilities";
const ABILITIES_KEYS: &[&str] = &[ABILITIES_KEY];
const DIMENSION_KEYS: &[&str] = &["Dimension"];
const LISTED_GAME_MODE_KEYS: &[&str] = &["mcrs:listed_game_mode"];
const ANNOUNCED_OP_LEVEL_KEYS: &[&str] = &["mcrs:announced_op_level"];
const VIEW_DISTANCE_KEYS: &[&str] = &["mcrs:view_distance"];
const APPEARANCE_KEYS: &[&str] = &["mcrs:appearance"];
const CHAT_MODE_KEYS: &[&str] = &["mcrs:chat_mode"];
const LOCALE_KEYS: &[&str] = &["mcrs:locale"];
const MAX_VIEW_DISTANCE_KEYS: &[&str] = &["mcrs:max_view_distance"];
const TELEPORT_KEYS: &[&str] = &["mcrs:teleport"];
const SAVED_ATTRIBUTES_KEYS: &[&str] = &["attributes"];
const CARRIED_ATTRIBUTES_KEYS: &[&str] = &["mcrs:attributes"];
const SPRINTING_KEYS: &[&str] = &["mcrs:sprinting"];
const SHIFT_KEY_KEYS: &[&str] = &["mcrs:shift_key"];
const FIRE_KEYS: &[&str] = &["Fire"];
const FROZEN_KEY: &str = "TicksFrozen";
const FROZEN_KEYS: &[&str] = &[FROZEN_KEY];
const PORTAL_COOLDOWN_KEYS: &[&str] = &["PortalCooldown"];
const UUID_KEYS: &[&str] = &["UUID"];
const ON_GROUND_KEYS: &[&str] = &["OnGround"];
const FALL_DISTANCE_KEYS: &[&str] = &["fall_distance"];
const ACTIVE_EFFECTS_KEYS: &[&str] = &["active_effects"];
const AIR_KEYS: &[&str] = &["Air"];
const HEALTH_KEY: &str = "Health";
const HEALTH_KEYS: &[&str] = &[HEALTH_KEY, "AbsorptionAmount", "HurtTime", "DeathTime"];

pub struct PlayerPersistencePlugin;

impl Plugin for PlayerPersistencePlugin {
    fn build(&self, app: &mut App) {
        for registered in [
            app.register_persisted_codec(
                POSE_KEYS,
                PersistScope::Persisted,
                capture_pose,
                apply_pose,
            ),
            app.register_persisted_codec(
                UUID_KEYS,
                PersistScope::Persisted,
                capture_uuid,
                apply_uuid,
            ),
            app.register_persisted::<PlayerFood>(
                state_keys::<PlayerFood>(),
                PersistScope::Persisted,
            ),
            app.register_persisted_codec(
                FROZEN_KEYS,
                PersistScope::Persisted,
                capture_frozen,
                apply_frozen,
            ),
            app.register_persisted::<PortalCooldown>(PORTAL_COOLDOWN_KEYS, PersistScope::Persisted),
            app.register_persisted_codec(
                state_keys::<CarriedFileState>(),
                PersistScope::Persisted,
                capture_carried_state,
                apply_carried_state,
            ),
            app.register_persisted::<OnGround>(ON_GROUND_KEYS, PersistScope::Persisted),
            app.register_persisted::<FallDistance>(FALL_DISTANCE_KEYS, PersistScope::Persisted),
            app.register_persisted_as::<PlayerGameMode, GameType>(
                GAME_TYPE_KEYS,
                PersistScope::Persisted,
            ),
            app.register_persisted_codec(
                ABILITIES_KEYS,
                PersistScope::Persisted,
                capture_abilities,
                apply_abilities,
            ),
            app.register_persisted_codec(
                DIMENSION_KEYS,
                PersistScope::Persisted,
                capture_dimension,
                |_, _, _| Ok(()),
            ),
            app.register_persisted::<ListedGameMode>(
                LISTED_GAME_MODE_KEYS,
                PersistScope::TravelOnly,
            ),
            app.register_persisted::<AnnouncedOpLevel>(
                ANNOUNCED_OP_LEVEL_KEYS,
                PersistScope::TravelOnly,
            ),
            app.register_persisted::<ClientViewDistance>(
                VIEW_DISTANCE_KEYS,
                PersistScope::TravelOnly,
            ),
            app.register_persisted::<PlayerAppearance>(APPEARANCE_KEYS, PersistScope::TravelOnly),
            app.register_persisted::<ClientChatMode>(CHAT_MODE_KEYS, PersistScope::TravelOnly),
            app.register_persisted::<ClientLocale>(LOCALE_KEYS, PersistScope::TravelOnly),
            app.register_persisted::<MaxViewDistance>(
                MAX_VIEW_DISTANCE_KEYS,
                PersistScope::TravelOnly,
            ),
            app.register_persisted::<TeleportSync>(TELEPORT_KEYS, PersistScope::TravelOnly),
            app.register_persisted_as::<Attributes, SavedPlayerAttributes>(
                SAVED_ATTRIBUTES_KEYS,
                PersistScope::Persisted,
            ),
            app.register_persisted_as::<Attributes, CarriedPlayerAttributes>(
                CARRIED_ATTRIBUTES_KEYS,
                PersistScope::TravelOnly,
            ),
            app.register_persisted_codec(
                HEALTH_KEYS,
                PersistScope::Persisted,
                capture_health,
                apply_health,
            ),
            app.register_persisted_as::<Air, SavedAir>(AIR_KEYS, PersistScope::Persisted),
            app.register_persisted_as::<FireTicks, SavedFire>(FIRE_KEYS, PersistScope::Persisted),
            app.register_persisted::<PlayerSprinting>(SPRINTING_KEYS, PersistScope::TravelOnly),
            app.register_persisted::<ActiveEffects>(ACTIVE_EFFECTS_KEYS, PersistScope::Persisted),
            app.register_persisted::<ShiftKey>(SHIFT_KEY_KEYS, PersistScope::TravelOnly),
        ] {
            if let Err(err) = registered {
                error!("player codec not registered: {err}");
            }
        }
    }
}

fn capture_pose(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    let Some(transform) = world.get::<Transform>(player) else {
        return Ok(None);
    };
    encode_persisted("Pos", &SavedTransform::from_value(transform)).map(Some)
}

fn invalid_pose(error: NanPos) -> PersistedError {
    PersistedError::Decode {
        key: "Pos",
        source: mcrs_minecraft_nbt::Error::SerdeError(error.to_string()),
    }
}

fn apply_pose(world: &mut World, player: Entity, tag: &NbtTag) -> Result<(), PersistedError> {
    let pose: SavedTransform = decode_persisted("Pos", tag.clone())?;
    let mut transform = world.get::<Transform>(player).cloned().unwrap_or_default();
    if let Some(translation) = pose.translation().map_err(invalid_pose)? {
        transform.translation = translation;
    }
    if let Some([yaw, pitch]) = pose.rotation {
        transform.rotation = Rotation::new(yaw, pitch);
    }
    world
        .get_entity_mut(player)
        .map_err(|_| PersistedError::NoEntity(player))?
        .insert(transform);
    Ok(())
}

fn capture_frozen(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    world
        .get::<FrozenTicks>(player)
        .filter(|frozen| **frozen != FrozenTicks::default())
        .map(|frozen| encode_persisted(FROZEN_KEY, frozen))
        .transpose()
}

fn apply_frozen(world: &mut World, player: Entity, tag: &NbtTag) -> Result<(), PersistedError> {
    let frozen: FrozenTicks = decode_persisted(FROZEN_KEY, tag.clone())?;
    world
        .get_entity_mut(player)
        .map_err(|_| PersistedError::NoEntity(player))?
        .insert(frozen);
    Ok(())
}

fn capture_carried_state(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    if world.get::<PlayerFood>(player).is_none() {
        return Ok(None);
    }
    let absent = CarriedFileState::default();
    let carried = world.get::<CarriedFileState>(player).unwrap_or(&absent);
    encode_persisted(std::any::type_name::<CarriedFileState>(), carried).map(Some)
}

fn apply_carried_state(
    world: &mut World,
    player: Entity,
    tag: &NbtTag,
) -> Result<(), PersistedError> {
    let carried: CarriedFileState =
        decode_persisted(std::any::type_name::<CarriedFileState>(), tag.clone())?;
    let mut entity = world
        .get_entity_mut(player)
        .map_err(|_| PersistedError::NoEntity(player))?;
    if carried == CarriedFileState::default() {
        entity.remove::<CarriedFileState>();
    } else {
        entity.insert(carried);
    }
    Ok(())
}

fn capture_uuid(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    let Some(profile) = world.get::<GameProfile>(player) else {
        return Ok(None);
    };
    encode_persisted("UUID", &Ints(uuid_to_int_array(profile.id))).map(Some)
}

fn apply_uuid(_: &mut World, _: Entity, tag: &NbtTag) -> Result<(), PersistedError> {
    decode_persisted::<Ints<4>>("UUID", tag.clone()).map(drop)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedHealth {
    #[serde(rename = "Health")]
    health: Option<f32>,
    #[serde(rename = "AbsorptionAmount")]
    absorption: f32,
    #[serde(rename = "HurtTime")]
    hurt_time: i16,
    #[serde(rename = "DeathTime")]
    death_time: i16,
}

fn ticks(saved: i16) -> u8 {
    u8::try_from(saved.max(0)).unwrap_or(u8::MAX)
}

fn capture_health(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    let Some(health) = world.get::<Health>(player).map(Health::state) else {
        return Ok(None);
    };
    let timers = world.get::<HurtTimers>(player).map(HurtTimers::state);
    let dying = world.get::<Dying>(player).map(Dying::state);
    encode_persisted(
        HEALTH_KEY,
        &SavedHealth {
            health: Some(health.health),
            absorption: health.absorption,
            hurt_time: timers.map_or(0, |timers| i16::from(timers.hurt_time)),
            death_time: dying.map_or(0, |dying| i16::from(dying.death_time)),
        },
    )
    .map(Some)
}

fn apply_health(world: &mut World, player: Entity, tag: &NbtTag) -> Result<(), PersistedError> {
    let saved: SavedHealth = decode_persisted(HEALTH_KEY, tag.clone())?;
    if world.get_entity(player).is_err() {
        return Err(PersistedError::NoEntity(player));
    }
    let max = player_max_health(world.get::<Attributes>(player));
    let start = match (saved.health, world.get::<Health>(player)) {
        (Some(health), _) if health.is_finite() => InitialHealth::new(health.max(0.0).min(max)),
        (Some(_), _) | (None, None) => InitialHealth::new(max),
        (None, Some(current)) => InitialHealth::new(current.state().health),
    };
    spawn_health(
        world.commands().entity(player),
        InitialHealth {
            absorption: saved.absorption,
            hurt_time: ticks(saved.hurt_time),
            death_time: ticks(saved.death_time),
            dying: DyingCause::Death,
            ..start
        },
    );
    world.flush();
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct SavedAir(i16);

impl PersistedForm<Air> for SavedAir {
    fn from_value(air: &Air) -> Self {
        Self(air.ticks())
    }

    fn into_value(self) -> Result<Air, String> {
        Ok(Air::new(self.0))
    }
}

#[derive(Serialize, Deserialize)]
struct SavedFire(i16);

impl PersistedForm<FireTicks> for SavedFire {
    fn from_value(fire: &FireTicks) -> Self {
        let ticks = fire.ticks().clamp(i16::MIN.into(), i16::MAX.into());
        Self(ticks as i16)
    }

    fn into_value(self) -> Result<FireTicks, String> {
        Ok(FireTicks::new(self.0.into()))
    }
}

#[derive(Serialize, Deserialize)]
struct GameType(i32);

impl PersistedForm<PlayerGameMode> for GameType {
    fn from_value(mode: &PlayerGameMode) -> Self {
        let index = GameMode::ALL.iter().position(|all| *all == mode.0);
        Self(index.map_or(0, |index| index as i32))
    }

    fn into_value(self) -> Result<PlayerGameMode, String> {
        usize::try_from(self.0)
            .ok()
            .and_then(|index| GameMode::ALL.get(index))
            .map(|mode| PlayerGameMode(*mode))
            .ok_or_else(|| format!("no game type {}", self.0))
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SavedAbilities {
    invulnerable: bool,
    flying: bool,
    mayfly: bool,
    instabuild: bool,
    #[serde(rename = "mayBuild")]
    may_build: bool,
    #[serde(rename = "flySpeed")]
    fly_speed: f32,
    #[serde(rename = "walkSpeed")]
    walk_speed: f32,
}

impl Default for SavedAbilities {
    fn default() -> Self {
        let speeds = AbilitySpeeds::default();
        Self {
            invulnerable: false,
            flying: false,
            mayfly: false,
            instabuild: false,
            may_build: true,
            fly_speed: speeds.flying,
            walk_speed: speeds.walking,
        }
    }
}

impl SavedAbilities {
    fn speeds(&self) -> AbilitySpeeds {
        let default = AbilitySpeeds::default();
        let finite = |saved: f32, default| if saved.is_finite() { saved } else { default };
        AbilitySpeeds {
            flying: finite(self.fly_speed, default.flying),
            walking: finite(self.walk_speed, default.walking),
        }
    }
}

fn capture_abilities(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    let (Some(mode), Some(flying)) = (
        world.get::<PlayerGameMode>(player),
        world.get::<PlayerFlying>(player),
    ) else {
        return Ok(None);
    };
    let abilities = Abilities::new(mode.0);
    let speeds = world
        .get::<AbilitySpeeds>(player)
        .copied()
        .unwrap_or_default();
    encode_persisted(
        ABILITIES_KEY,
        &SavedAbilities {
            invulnerable: abilities.invulnerable,
            flying: mode.flying_after_change(flying.0),
            mayfly: abilities.may_fly,
            instabuild: abilities.instant_build,
            may_build: abilities.may_build,
            fly_speed: speeds.flying,
            walk_speed: speeds.walking,
        },
    )
    .map(Some)
}

fn apply_abilities(world: &mut World, player: Entity, tag: &NbtTag) -> Result<(), PersistedError> {
    let saved: SavedAbilities = decode_persisted(ABILITIES_KEY, tag.clone())?;
    let speeds = saved.speeds();
    let flying = PlayerFlying(saved.flying);
    world
        .get_entity_mut(player)
        .map_err(|_| PersistedError::NoEntity(player))?
        .insert((flying, speeds, SentAbilities { speeds, flying }));
    Ok(())
}

fn capture_dimension(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    Ok(world
        .get::<InDimension>(player)
        .and_then(|dim| world.get::<ResourceKeyBuf<Dimension>>(dim.0))
        .map(|key| NbtTag::String(key.to_string())))
}

#[derive(Resource, Default)]
pub struct PlayerSaveQueue {
    writers: FxHashMap<Uuid, PlayerWriter>,
    released: Vec<PlayerSession>,
    failed: Vec<u64>,
    next: u64,
    requested: Range<u64>,
}

#[derive(Default)]
struct PlayerWriter {
    writer: BackgroundWriter<PlayerBatch>,
    numbers: VecDeque<u64>,
}

pub(crate) struct HandedPlayerWrite {
    uuid: Uuid,
    writer: Option<PlayerWriter>,
}

impl Drop for HandedPlayerWrite {
    fn drop(&mut self) {
        if let Some(PlayerWriter { writer, .. }) = self.writer.take() {
            writer.detach();
        }
    }
}

impl std::fmt::Debug for HandedPlayerWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandedPlayerWrite")
            .field("uuid", &self.uuid)
            .field("running", &self.writer.is_some())
            .finish()
    }
}

struct PendingPlayerSave {
    file: Option<PlayerFile>,
    release: Option<PlayerSession>,
}

#[derive(Default)]
struct PlayerBatch(Vec<PendingPlayerSave>);

struct SavedPlayer {
    release: Option<PlayerSession>,
    saved: bool,
}

impl WriteJob for PlayerBatch {
    type Output = Vec<SavedPlayer>;

    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }

    fn run(self) -> Vec<SavedPlayer> {
        self.0
            .into_iter()
            .map(|PendingPlayerSave { file, release }| {
                let saved = file.is_none_or(|PlayerFile { dir, uuid, dat }| {
                    write_player_dat(&dir, uuid, &dat)
                        .inspect_err(|err| error!(%uuid, "player data not saved: {err}"))
                        .is_ok()
                });
                SavedPlayer { release, saved }
            })
            .collect()
    }
}

impl PlayerSaveQueue {
    fn queue(&mut self, uuid: Uuid, file: Option<PlayerFile>, release: Option<PlayerSession>) {
        let Self {
            writers,
            released,
            failed,
            next,
            ..
        } = self;
        if file.is_none() && !writers.contains_key(&uuid) {
            released.extend(release);
            return;
        }
        let PlayerWriter { writer, numbers } = writers.entry(uuid).or_default();
        numbers.push_back(*next);
        *next += 1;
        writer.submit(
            PlayerBatch(vec![PendingPlayerSave { file, release }]),
            |done| Self::finish(numbers, released, failed, done),
        );
    }

    fn reap(&mut self) {
        let Self {
            writers,
            released,
            failed,
            ..
        } = self;
        writers.retain(|_, PlayerWriter { writer, numbers }| {
            writer.reap(|done| Self::finish(numbers, released, failed, done));
            !writer.is_idle()
        });
    }

    fn flush(&mut self) {
        let Self {
            writers,
            released,
            failed,
            ..
        } = self;
        for PlayerWriter { writer, numbers } in writers.values_mut() {
            writer.flush(|done| Self::finish(numbers, released, failed, done));
        }
        writers.clear();
    }

    fn finish(
        numbers: &mut VecDeque<u64>,
        released: &mut Vec<PlayerSession>,
        failed: &mut Vec<u64>,
        done: Vec<SavedPlayer>,
    ) {
        for player in done {
            let number = numbers.pop_front();
            released.extend(player.release);
            if !player.saved {
                failed.extend(number);
            }
        }
    }

    pub(crate) fn hand_over(&mut self, uuid: Uuid) -> HandedPlayerWrite {
        HandedPlayerWrite {
            uuid,
            writer: self.writers.remove(&uuid),
        }
    }

    pub(crate) fn take_over(&mut self, mut handed: HandedPlayerWrite) {
        if let Entry::Vacant(entry) = self.writers.entry(handed.uuid)
            && let Some(mut writer) = handed.writer.take()
        {
            for number in &mut writer.numbers {
                *number = self.next;
                self.next += 1;
            }
            entry.insert(writer);
        }
    }

    pub fn is_idle(&self) -> bool {
        self.writers.is_empty() && self.released.is_empty()
    }

    pub fn requested(&self) -> Range<u64> {
        self.requested.clone()
    }

    pub fn oldest(&self) -> Option<u64> {
        let oldest = |writer: &PlayerWriter| writer.numbers.front().copied();
        self.writers.values().filter_map(oldest).min()
    }

    pub fn take_failed(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.failed)
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct UnreadablePlayerDat;

pub trait PersistedSnapshotExt {
    #[doc(hidden)]
    fn joining_player(
        position: bevy_math::DVec3,
        rotation: bevy_math::Vec2,
        client_info: Option<ClientInfo>,
    ) -> Self;
    fn insert_client_info(&mut self, info: &ClientInfo);
    fn insert_transform(&mut self, transform: Transform);
    fn insert_rotation(&mut self, rotation: Rotation);
    fn client_info(&self) -> Option<ClientInfo>;
    fn transform(&self) -> Option<Transform>;
    fn pos(&self) -> Result<Option<bevy_math::DVec3>, PersistedError>;
    fn rotation(&self) -> Result<Option<[f32; 2]>, PersistedError>;
}

impl PersistedSnapshotExt for PersistedSnapshot {
    fn joining_player(
        position: bevy_math::DVec3,
        rotation: bevy_math::Vec2,
        client_info: Option<ClientInfo>,
    ) -> Self {
        let mut snapshot = PersistedSnapshot::default();
        snapshot.insert_transform(Transform {
            translation: position,
            rotation: Rotation::new(rotation.x, rotation.y),
        });
        if let Some(info) = client_info {
            snapshot.insert_client_info(&info);
        }
        snapshot
    }

    fn insert_client_info(&mut self, info: &ClientInfo) {
        put_logged(self, VIEW_DISTANCE_KEYS, &info.view_distance);
        put_logged(self, APPEARANCE_KEYS, &info.appearance);
        put_logged(self, CHAT_MODE_KEYS, &info.chat_mode);
        put_logged(self, LOCALE_KEYS, &info.locale);
    }

    fn insert_transform(&mut self, transform: Transform) {
        put_logged(self, POSE_KEYS, &SavedTransform::from_value(&transform));
    }

    fn insert_rotation(&mut self, rotation: Rotation) {
        put_logged(
            self,
            POSE_KEYS,
            &SavedTransform {
                pos: None,
                rotation: Some([rotation.yaw(), rotation.pitch()]),
            },
        );
    }

    fn client_info(&self) -> Option<ClientInfo> {
        Some(ClientInfo {
            view_distance: get_logged(self, VIEW_DISTANCE_KEYS)?,
            appearance: get_logged(self, APPEARANCE_KEYS)?,
            chat_mode: get_logged(self, CHAT_MODE_KEYS)?,
            locale: get_logged(self, LOCALE_KEYS)?,
        })
    }

    fn transform(&self) -> Option<Transform> {
        get_logged::<SavedTransform>(self, POSE_KEYS)
            .filter(|pose| pose.pos.is_some() && pose.rotation.is_some())
            .and_then(|form| form.into_value().ok())
    }

    fn pos(&self) -> Result<Option<bevy_math::DVec3>, PersistedError> {
        match self.get_as::<SavedTransform>(POSE_KEYS)? {
            Some(pose) => pose.translation().map_err(invalid_pose),
            None => Ok(None),
        }
    }

    fn rotation(&self) -> Result<Option<[f32; 2]>, PersistedError> {
        Ok(self
            .get_as::<SavedTransform>(POSE_KEYS)?
            .and_then(|pose| pose.rotation))
    }
}

pub(crate) fn forget_placement(snapshot: &mut PersistedSnapshot) {
    for key in POSE_KEYS.iter().chain(DIMENSION_KEYS) {
        snapshot.remove(key);
    }
}

fn put_logged<T: Serialize>(snapshot: &mut PersistedSnapshot, keys: &[&'static str], value: &T) {
    if let Err(err) = snapshot.put(keys, value) {
        error!("player snapshot not encoded: {err}");
    }
}

fn get_logged<T: serde::de::DeserializeOwned>(
    snapshot: &PersistedSnapshot,
    keys: &[&'static str],
) -> Option<T> {
    snapshot.get_as(keys).unwrap_or_else(|err| {
        error!("player snapshot not decoded: {err}");
        None
    })
}

pub fn load_player(world: &mut World, player: Entity) {
    let Some(save) = world.get_resource::<WorldSave>() else {
        return;
    };
    let Some(uuid) = world.get::<GameProfile>(player).map(|profile| profile.id) else {
        return;
    };
    let path = player_dat_path(&save.0, uuid);
    let dat = match read_player_dat(&save.0, uuid) {
        Ok(Some(dat)) => dat,
        Ok(None) => return,
        Err(err) => {
            error!(%uuid, "player data unreadable, joining empty and never saved: {err}");
            world.entity_mut(player).insert(UnreadablePlayerDat);
            return;
        }
    };
    let Some(registry) = world.remove_resource::<PersistedRegistry>() else {
        error!("player data loaded without a persisted-component registry");
        return;
    };
    let result = PersistedSnapshot::from_dat(dat, &registry, &path)
        .and_then(|snapshot| registry.apply(world, player, &snapshot));
    world.insert_resource(registry);
    if let Err(err) = result {
        error!(%uuid, "player data not loaded, never saving it: {err}");
        world.entity_mut(player).insert(UnreadablePlayerDat);
    }
}

pub fn apply_join_snapshot(world: &mut World, player: Entity, snapshot: &PersistedSnapshot) {
    if snapshot.is_unreadable() {
        world.entity_mut(player).insert(UnreadablePlayerDat);
        return;
    }
    let Some(registry) = world.remove_resource::<PersistedRegistry>() else {
        error!("player data loaded without a persisted-component registry");
        return;
    };
    let result = registry.apply(world, player, snapshot);
    world.insert_resource(registry);
    set_movement_speed_base(world, player);
    if let Err(err) = result {
        error!(?player, "player data not loaded, never saving it: {err}");
        world.entity_mut(player).insert(UnreadablePlayerDat);
    }
}

fn set_movement_speed_base(world: &mut World, player: Entity) {
    let Some(speeds) = world.get::<AbilitySpeeds>(player) else {
        return;
    };
    let walking = f64::from(speeds.walking);
    let differs = world
        .get::<Attributes>(player)
        .and_then(|attributes| attributes.instances().base(Attribute::MovementSpeed))
        .is_some_and(|base| base != walking);
    if differs {
        world.trigger(AttributeEdit::instance(
            player,
            Attribute::MovementSpeed,
            InstanceEdit::SetBase(walking),
        ));
    }
}

pub fn save_player(
    world: &World,
    player: Entity,
    cause: CaptureCause,
) -> Result<PlayerDat, PersistedError> {
    let Some(registry) = world.get_resource::<PersistedRegistry>() else {
        return Err(PersistedError::NoRegistry);
    };
    let root = registry.capture_file(world, player, cause)?.into_compound();
    for key in POSE_KEYS {
        if root.get(key).is_none() {
            return Err(PersistedError::Incomplete(key));
        }
    }
    Ok(PlayerDat::new(VERSION.world_version, root))
}

struct PlayerFile {
    dir: PathBuf,
    uuid: Uuid,
    dat: PlayerDat,
}

fn player_file(world: &World, player: Entity, cause: CaptureCause) -> Option<PlayerFile> {
    let (dir, uuid) = file_target(world, player)?;
    match save_player(world, player, cause) {
        Ok(dat) => Some(PlayerFile { dir, uuid, dat }),
        Err(err) => {
            error!(%uuid, "player data not encoded: {err}");
            None
        }
    }
}

fn file_target(world: &World, player: Entity) -> Option<(PathBuf, Uuid)> {
    let save = world.get_resource::<WorldSave>()?.0.clone();
    let uuid = world.get::<GameProfile>(player)?.id;
    if world.get::<UnreadablePlayerDat>(player).is_some() {
        return None;
    }
    Some((save, uuid))
}

fn queue_player_file(
    world: &mut World,
    player: Entity,
    file: Option<PlayerFile>,
    release: Option<PlayerSession>,
) {
    let uuid = world.get::<GameProfile>(player).map(|profile| profile.id);
    let mut queue = world.get_resource_or_init::<PlayerSaveQueue>();
    match uuid {
        Some(uuid) => queue.queue(uuid, file, release),
        None => queue.released.extend(release),
    }
    report_released(world);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaver {
    pub session: PlayerSession,
    pub player: Option<Entity>,
}

pub fn despawn_leavers(world: &mut World, leavers: &[Leaver]) {
    let files = capture_leavers(world, leavers);
    for (&Leaver { session, player }, file) in leavers.iter().zip(files) {
        let Some(player) = player else {
            world.write_message(OutboundPlayerReleased { session });
            continue;
        };
        queue_player_file(world, player, file, Some(session));
        world.despawn(player);
        world.write_message(OutboundPlayerLeft { session });
    }
    if world
        .get_resource::<SaveRequest>()
        .is_some_and(|request| request.writes_all())
    {
        flush_player_saves(world);
    }
}

fn capture_leavers(world: &World, leavers: &[Leaver]) -> Vec<Option<PlayerFile>> {
    let capture = |leaver: &Leaver| player_file(world, leaver.player?, CaptureCause::Leave);
    let pool = ComputeTaskPool::try_get()
        .filter(|_| leavers.len() > 1 && world.contains_resource::<WorldSave>());
    match pool {
        Some(pool) => {
            let chunks = leavers.par_splat_map(pool, None, |_, chunk| {
                chunk.iter().map(capture).collect::<Vec<_>>()
            });
            chunks.into_iter().flatten().collect()
        }
        None => leavers.iter().map(capture).collect(),
    }
}

fn report_released(world: &mut World) {
    let Some(mut queue) = world.get_resource_mut::<PlayerSaveQueue>() else {
        return;
    };
    let released = std::mem::take(&mut queue.released);
    for session in released {
        world.write_message(OutboundPlayerReleased { session });
    }
}

pub fn write_player(world: &mut World, player: Entity, cause: CaptureCause) {
    let file = player_file(world, player, cause);
    queue_player_file(world, player, file, None);
    flush_player_saves(world);
}

pub fn autosave_players(world: &mut World) {
    let players: Vec<Entity> = world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .collect();
    let first = world.get_resource_or_init::<PlayerSaveQueue>().next;
    for player in players {
        if let Some(file) = player_file(world, player, CaptureCause::Autosave) {
            world
                .get_resource_or_init::<PlayerSaveQueue>()
                .queue(file.uuid, Some(file), None);
        }
    }
    let mut queue = world.get_resource_or_init::<PlayerSaveQueue>();
    queue.requested = first..queue.next;
}

pub(crate) fn player_saves_pending(queue: Res<PlayerSaveQueue>) -> bool {
    !queue.is_idle()
}

pub fn finish_player_saves(
    mut queue: ResMut<PlayerSaveQueue>,
    request: Option<Res<SaveRequest>>,
    mut released: MessageWriter<OutboundPlayerReleased>,
) {
    if request.is_some_and(|request| request.writes_all()) {
        queue.flush();
    } else {
        queue.reap();
    }
    for session in queue.released.drain(..) {
        released.write(OutboundPlayerReleased { session });
    }
}

pub(crate) fn flush_player_saves(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<PlayerSaveQueue>() {
        queue.flush();
    }
    report_released(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::schedule::IntoScheduleConfigs;
    use mcrs_minecraft_core::MainArm;
    use mcrs_minecraft_engine_bus::GameTime;
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_engine_player_state::PlayerFileState;
    use mcrs_minecraft_engine_shared::PlayerOpLevel;
    use mcrs_minecraft_entity_attribute::AttributeInstances;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_player_file_fixtures::{temp_world_dir, test_profile};
    use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts};

    #[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Marker(u32);

    fn persistence_test_app(dir: &std::path::Path) -> App {
        let mut app = App::new();
        app.add_plugins(PlayerPersistencePlugin);
        app.register_persisted::<Marker>(&["TestMarker"], PersistScope::Persisted)
            .unwrap();
        app.insert_resource(WorldSave(dir.to_owned()));
        app
    }

    fn client_info(view_distance: u8) -> ClientInfo {
        ClientInfo {
            view_distance: ClientViewDistance(view_distance),
            appearance: PlayerAppearance {
                skin_parts: DisplayedSkinParts::new().with_hat(true),
                main_arm: MainArm::Left,
            },
            chat_mode: ClientChatMode(ChatMode::Enabled),
            locale: ClientLocale("en_us".into()),
        }
    }

    #[test]
    fn a_plugin_component_survives_a_save_and_a_load() {
        let dir = temp_world_dir().unwrap();
        let at = Transform::default().with_translation(bevy_math::DVec3::new(3.0, 70.0, -4.0));
        let mut saving = persistence_test_app(&dir);
        let player = saving
            .world_mut()
            .spawn((
                test_profile(),
                at,
                Marker(9),
                PlayerGameMode(GameMode::Creative),
                PlayerFlying(true),
            ))
            .id();
        write_player(saving.world_mut(), player, CaptureCause::Autosave);

        let mut loading = persistence_test_app(&dir);
        let player = loading.world_mut().spawn(test_profile()).id();
        load_player(loading.world_mut(), player);

        let world = loading.world();
        assert_eq!(world.get::<Marker>(player), Some(&Marker(9)));
        assert_eq!(world.get::<Transform>(player), Some(&at));
        assert_eq!(
            world.get::<PlayerGameMode>(player),
            Some(&PlayerGameMode(GameMode::Creative))
        );
        assert_eq!(world.get::<PlayerFlying>(player), Some(&PlayerFlying(true)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_player_file_has_the_vanilla_keys_and_no_session_state() {
        let dir = temp_world_dir().unwrap();
        let mut app = persistence_test_app(&dir);
        let player = app
            .world_mut()
            .spawn((
                test_profile(),
                Transform::default().with_translation(bevy_math::DVec3::new(1.0, 2.0, 3.0)),
                PlayerGameMode(GameMode::Adventure),
                PlayerFlying(false),
                PlayerOpLevel(2),
                client_info(8),
                MaxViewDistance::default(),
                TeleportSync::default(),
            ))
            .id();
        write_player(app.world_mut(), player, CaptureCause::Autosave);

        let dat = read_player_dat(&dir, test_profile().id).unwrap().unwrap();
        assert_eq!(dat.pos(), Some([1.0, 2.0, 3.0]));
        assert_eq!(dat.rotation(), Some([0.0, 0.0]));
        assert_eq!(dat.get("playerGameType"), Some(&NbtTag::Int(2)));
        let abilities = dat
            .get("abilities")
            .and_then(NbtTag::extract_compound)
            .expect("abilities");
        for key in ["invulnerable", "flying", "mayfly", "instabuild", "mayBuild"] {
            assert!(abilities.get_byte(key).is_some(), "{key}");
        }
        for key in ["flySpeed", "walkSpeed"] {
            assert!(abilities.get(key).is_some(), "{key}");
        }
        let keys: Vec<&str> = dat
            .root
            .child_tags
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert!(
            keys.iter().all(|key| !key.starts_with("mcrs:")),
            "session state in the file: {keys:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_player_file_holds_the_live_ground_flag() {
        let dir = temp_world_dir().unwrap();
        let mut app = persistence_test_app(&dir);
        let player = app
            .world_mut()
            .spawn((
                test_profile(),
                Transform::default(),
                PlayerFileState::default(),
                OnGround(true),
            ))
            .id();

        let dat = save_player(app.world_mut(), player, CaptureCause::Autosave).unwrap();

        assert_eq!(dat.get("OnGround"), Some(&NbtTag::Byte(1)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_file_keeps_the_speeds_and_takes_the_other_abilities_from_the_game_mode() {
        let dir = temp_world_dir().unwrap();
        let mut dat = PlayerDat::default();
        dat.root.child_tags.clear();
        let mut abilities = mcrs_minecraft_nbt::nbt_tag::NbtCompound::new();
        abilities.put_byte("mayfly", 1);
        abilities.put_float("flySpeed", 0.2);
        abilities.put_float("walkSpeed", 0.3);
        dat.root.put("abilities", NbtTag::Compound(abilities));
        dat.root.put("playerGameType", NbtTag::Int(0));
        write_player_dat(&dir, test_profile().id, &dat).unwrap();

        let mut app = persistence_test_app(&dir);
        let player = app
            .world_mut()
            .spawn((
                test_profile(),
                Transform::default(),
                PlayerGameMode::default(),
                PlayerFlying(false),
            ))
            .id();
        load_player(app.world_mut(), player);
        let written = |app: &mut App| {
            let dat = save_player(app.world_mut(), player, CaptureCause::Autosave).unwrap();
            let abilities = dat.get("abilities").and_then(NbtTag::extract_compound);
            let abilities = abilities.expect("abilities").clone();
            (
                abilities.get_byte("mayfly"),
                abilities.get_byte("instabuild"),
                abilities.get("flySpeed").cloned(),
                abilities.get("walkSpeed").cloned(),
            )
        };

        assert_eq!(
            written(&mut app),
            (
                Some(0),
                Some(0),
                Some(NbtTag::Float(0.2)),
                Some(NbtTag::Float(0.3))
            )
        );

        app.world_mut()
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Creative));
        assert_eq!(
            written(&mut app),
            (
                Some(1),
                Some(1),
                Some(NbtTag::Float(0.2)),
                Some(NbtTag::Float(0.3))
            )
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_load_leaves_the_live_session_state_alone() {
        let dir = temp_world_dir().unwrap();
        let mut saving = persistence_test_app(&dir);
        let player = saving
            .world_mut()
            .spawn((test_profile(), Transform::default(), client_info(8)))
            .id();
        write_player(saving.world_mut(), player, CaptureCause::Autosave);

        let mut loading = persistence_test_app(&dir);
        let mut live = TeleportSync::default();
        let login_id = live.sent(Transform::default(), GameTime(5));
        let player = loading
            .world_mut()
            .spawn((test_profile(), client_info(9), live))
            .id();
        load_player(loading.world_mut(), player);

        let world = loading.world();
        assert_eq!(
            world.get::<ClientViewDistance>(player),
            Some(&ClientViewDistance(9))
        );
        assert_eq!(
            world
                .get::<TeleportSync>(player)
                .and_then(|state| state.pending().map(|pending| pending.id)),
            Some(login_id)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unknown_key_fails_the_load_and_is_never_written() {
        for key in ["SomeVanillaKey", "mcrs:not_registered"] {
            let dir = temp_world_dir().unwrap();
            let mut dat = PlayerDat::default();
            dat.root.put_string(key, "value".to_owned());
            write_player_dat(&dir, test_profile().id, &dat).unwrap();

            let mut app = persistence_test_app(&dir);
            let player = app
                .world_mut()
                .spawn((test_profile(), Transform::default()))
                .id();
            load_player(app.world_mut(), player);
            assert!(app.world().get::<UnreadablePlayerDat>(player).is_some());

            write_player(app.world_mut(), player, CaptureCause::Autosave);
            let unchanged = read_player_dat(&dir, test_profile().id).unwrap().unwrap();
            assert_eq!(
                unchanged.get(key).and_then(NbtTag::extract_string),
                Some("value")
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn the_error_of_an_unknown_key_names_the_file_and_the_key() {
        let mut dat = PlayerDat::default();
        dat.root.put_string("SomeVanillaKey", "value".to_owned());
        let path = std::path::Path::new("world/players/data/x.dat");
        let mut app = persistence_test_app(&temp_world_dir().unwrap());
        let registry = app.world_mut().resource::<PersistedRegistry>();

        let message = PersistedSnapshot::from_dat(dat, registry, path)
            .unwrap_err()
            .to_string();

        assert!(message.contains("world/players/data/x.dat"), "{message}");
        assert!(message.contains("SomeVanillaKey"), "{message}");
    }

    #[test]
    fn a_file_without_pos_rotation_and_state_keys_loads_with_the_defaults() {
        let dir = temp_world_dir().unwrap();
        let mut dat = PlayerDat::default();
        dat.root.child_tags.clear();
        write_player_dat(&dir, test_profile().id, &dat).unwrap();

        let mut app = persistence_test_app(&dir);
        let arrival = Transform::default().with_translation(bevy_math::DVec3::new(5.0, 6.0, 7.0));
        let player = app
            .world_mut()
            .spawn((test_profile(), arrival, PlayerFileState::default()))
            .id();
        load_player(app.world_mut(), player);

        let world = app.world();
        assert!(world.get::<UnreadablePlayerDat>(player).is_none());
        assert_eq!(world.get::<Transform>(player), Some(&arrival));
        assert_eq!(
            world.get::<PlayerFood>(player),
            Some(&PlayerFood::default())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_autosave_queue_flushes_every_snapshot_before_the_shutdown_barrier() {
        let dir = temp_world_dir().unwrap();
        let mut app = persistence_test_app(&dir);
        app.add_plugins(bevy_app::TaskPoolPlugin::default());
        app.init_resource::<PlayerSaveQueue>();
        app.world_mut()
            .spawn((Player, test_profile(), Transform::default(), Marker(4)));

        autosave_players(app.world_mut());
        flush_player_saves(app.world_mut());
        assert!(read_player_dat(&dir, test_profile().id).unwrap().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn saved(release: Option<u32>, ok: bool) -> SavedPlayer {
        SavedPlayer {
            release: release.map(PlayerSession),
            saved: ok,
        }
    }

    fn app_with_running_writes(gate: std::sync::mpsc::Receiver<()>) -> App {
        let pool = bevy_tasks::IoTaskPool::get_or_init(bevy_tasks::TaskPool::new);
        let task = pool.spawn(async move {
            let _ = gate.recv();
            vec![saved(Some(7), true), saved(Some(8), false)]
        });
        let mut app = App::new();
        app.add_message::<OutboundPlayerReleased>();
        app.insert_resource(PlayerSaveQueue {
            writers: FxHashMap::from_iter([(
                test_profile().id,
                PlayerWriter {
                    writer: BackgroundWriter::running(task),
                    numbers: VecDeque::from([0, 1]),
                },
            )]),
            ..Default::default()
        });
        app.add_systems(
            bevy_app::Update,
            finish_player_saves.run_if(player_saves_pending),
        );
        app
    }

    fn released(world: &mut World) -> Vec<u32> {
        let mut messages =
            world.resource_mut::<bevy_ecs::message::Messages<OutboundPlayerReleased>>();
        messages
            .drain()
            .map(|released| released.session.0)
            .collect()
    }

    #[test]
    fn a_departing_player_is_released_when_its_write_finishes_and_a_failure_is_reported() {
        let (open, gate) = std::sync::mpsc::channel();
        let mut app = app_with_running_writes(gate);

        app.update();
        assert!(
            released(app.world_mut()).is_empty(),
            "the write has not finished"
        );
        assert!(!app.world().resource::<PlayerSaveQueue>().is_idle());

        open.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !app.world().resource::<PlayerSaveQueue>().is_idle()
            && std::time::Instant::now() < deadline
        {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut queue = app.world_mut().resource_mut::<PlayerSaveQueue>();
        assert!(queue.is_idle());
        assert_eq!(queue.take_failed(), [1], "a failed write is reported once");
        assert!(queue.take_failed().is_empty());
        assert_eq!(
            released(app.world_mut()),
            [7, 8],
            "a failed write still releases the player"
        );
    }

    #[test]
    fn a_save_all_waits_for_the_queued_writes() {
        let (open, gate) = std::sync::mpsc::channel();
        let mut app = app_with_running_writes(gate);
        app.insert_resource(SaveRequest::All);
        open.send(()).unwrap();

        app.update();
        assert!(app.world().resource::<PlayerSaveQueue>().is_idle());
        assert_eq!(released(app.world_mut()), [7, 8]);
    }

    fn spawn_carriable_player(world: &mut World) -> Entity {
        world
            .spawn((
                Player,
                mcrs_minecraft_engine_session::Owner(PlayerSession(1)),
                mcrs_minecraft_entity_key::EntityUuid(test_profile().id),
                Transform::default(),
                PlayerGameMode::default(),
                PlayerFlying(false),
                PlayerOpLevel(0),
                TeleportSync::default(),
                test_profile(),
            ))
            .id()
    }

    struct RunningWrite {
        open: std::sync::mpsc::Sender<()>,
        done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl RunningWrite {
        fn is_done(&self) -> bool {
            self.done.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    fn hold_a_running_write(world: &mut World) -> RunningWrite {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let (open, gate) = std::sync::mpsc::channel::<()>();
        let done = Arc::new(AtomicBool::new(false));
        let finished = done.clone();
        let pool = bevy_tasks::IoTaskPool::get_or_init(bevy_tasks::TaskPool::new);
        let task = pool.spawn(async move {
            while let Err(std::sync::mpsc::TryRecvError::Empty) = gate.try_recv() {
                bevy_tasks::futures_lite::future::yield_now().await;
            }
            finished.store(true, Ordering::SeqCst);
            vec![SavedPlayer {
                release: None,
                saved: false,
            }]
        });
        world.insert_resource(PlayerSaveQueue {
            writers: FxHashMap::from_iter([(
                test_profile().id,
                PlayerWriter {
                    writer: BackgroundWriter::running(task),
                    numbers: VecDeque::from([3]),
                },
            )]),
            ..Default::default()
        });
        RunningWrite { open, done }
    }

    fn wait_until(mut ready: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !ready() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        true
    }

    #[test]
    fn a_departing_player_hands_the_running_write_of_its_file_to_the_destination() {
        use bevy_ecs::system::Command;
        use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
        use mcrs_minecraft_engine_dimension::{Dimension, RunningDimension, RunningDimensions};
        use mcrs_minecraft_engine_player_state::EntityTeleportRequest;

        let dir = temp_world_dir().unwrap();
        let mut app = persistence_test_app(&dir);
        let world = app.world_mut();
        world.spawn((Dimension, OVERWORLD.to_buf()));
        let mut running = RunningDimensions::default();
        running.insert(RunningDimension {
            label: Entity::PLACEHOLDER,
            key: THE_NETHER.to_buf(),
            dimension_type: mcrs_minecraft_resource_id::Id::checked(0, 1).unwrap(),
            has_weather: false,
            holds_world_spawn: false,
        });
        world.insert_resource(running);
        let player = spawn_carriable_player(world);
        world.entity_mut(player).insert(OnGround(true));
        EntityTeleportRequest {
            dimension: Some(THE_NETHER.to_buf()),
            ..EntityTeleportRequest::to(player, Transform::default())
        }
        .apply(world)
        .unwrap();
        let write = hold_a_running_write(world);

        let mut departures = Vec::new();
        crate::player_dimension_change::depart_players(world, &mut departures);

        assert_eq!(departures.len(), 1);
        assert!(!write.is_done(), "the departure did not wait for the write");
        assert!(world.resource::<PlayerSaveQueue>().writers.is_empty());

        let mut destination = persistence_test_app(&dir);
        destination.add_message::<crate::PlayerTransfer>();
        let world = destination.world_mut();
        world.spawn(mcrs_minecraft_engine_dimension::Dimension);
        for departure in departures {
            world.write_message(crate::PlayerTransfer::Arrive(departure));
        }
        world.insert_resource(PlayerSaveQueue {
            next: 5,
            ..Default::default()
        });
        crate::player_dimension_change::receive_transfers(world);
        assert_eq!(world.resource::<PlayerSaveQueue>().oldest(), Some(5));
        let arrived = world
            .query_filtered::<Entity, With<Player>>()
            .single(world)
            .unwrap();

        let file = player_file(world, arrived, CaptureCause::Autosave);
        queue_player_file(world, arrived, file, None);
        let mut queue = world.resource_mut::<PlayerSaveQueue>();
        queue.reap();
        assert!(
            !write.is_done()
                && queue
                    .writers
                    .get(&test_profile().id)
                    .is_some_and(|player| player.writer.has_pending()),
            "the new write waits for the running one"
        );

        write.open.send(()).unwrap();
        assert!(wait_until(|| {
            let mut queue = world.resource_mut::<PlayerSaveQueue>();
            queue.reap();
            queue.is_idle()
        }));
        assert!(write.is_done());
        assert_eq!(world.resource_mut::<PlayerSaveQueue>().take_failed(), [5]);
        assert!(read_player_dat(&dir, test_profile().id).unwrap().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_player_without_a_file_is_released_behind_the_running_write_of_its_file() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<OutboundPlayerReleased>>();
        world.init_resource::<bevy_ecs::message::Messages<OutboundPlayerLeft>>();
        let player = spawn_carriable_player(&mut world);
        let write = hold_a_running_write(&mut world);
        let leaver = Leaver {
            session: PlayerSession(1),
            player: Some(player),
        };

        despawn_leavers(&mut world, &[leaver]);
        assert!(
            released(&mut world).is_empty(),
            "the earlier write still runs"
        );

        write.open.send(()).unwrap();
        flush_player_saves(&mut world);
        assert_eq!(released(&mut world), [1]);
    }

    #[test]
    fn join_applies_the_host_parsed_snapshot_without_rereading_the_file() {
        let dir = temp_world_dir().unwrap();
        let mut dat = PlayerDat::default();
        dat.root.put("TestMarker", NbtTag::Int(7));
        write_player_dat(&dir, test_profile().id, &dat).unwrap();
        let mut app = persistence_test_app(&dir);
        let path = player_dat_path(&dir, test_profile().id);
        let registry = app.world().resource::<PersistedRegistry>();
        let snapshot = PersistedSnapshot::from_dat(dat, registry, &path).unwrap();
        std::fs::remove_file(&path).unwrap();

        let player = app.world_mut().spawn(test_profile()).id();
        apply_join_snapshot(app.world_mut(), player, &snapshot);

        assert_eq!(app.world().get::<Marker>(player), Some(&Marker(7)));
        assert!(app.world().get::<UnreadablePlayerDat>(player).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unreadable_join_snapshot_marks_the_player() {
        let mut app = persistence_test_app(&temp_world_dir().unwrap());
        let player = app.world_mut().spawn(test_profile()).id();
        apply_join_snapshot(app.world_mut(), player, &PersistedSnapshot::unreadable());
        assert!(app.world().get::<UnreadablePlayerDat>(player).is_some());
    }

    #[test]
    fn a_joining_player_gets_the_limited_pose_of_its_file() {
        use bevy_math::DVec3;

        fn doubles(values: &[f64]) -> NbtTag {
            NbtTag::List(values.iter().copied().map(NbtTag::Double).collect())
        }
        fn floats(values: &[f32]) -> NbtTag {
            NbtTag::List(values.iter().copied().map(NbtTag::Float).collect())
        }

        let at = |x, y, z| Some(DVec3::new(x, y, z));
        let here = DVec3::new(5.0, 6.0, 7.0);
        let still = [0.0, 0.0];
        let pos_cases = [
            (
                doubles(&[4e7, 100.0, -4e7]),
                Ok(at(30_000_512.0, 100.0, -30_000_512.0)),
            ),
            (doubles(&[0.0, 3e7, 0.0]), Ok(at(0.0, 20_000_000.0, 0.0))),
            (
                doubles(&[f64::INFINITY, f64::NEG_INFINITY, 1.0]),
                Ok(at(30_000_512.0, -20_000_000.0, 1.0)),
            ),
            (doubles(&[1.0, 2.0, 3.0, 4.0]), Ok(at(1.0, 2.0, 3.0))),
            (doubles(&[1.0, 2.0]), Ok(None)),
            (NbtTag::String("here".to_owned()), Ok(None)),
            (
                NbtTag::List(vec![
                    NbtTag::String("a".to_owned()),
                    NbtTag::Int(1),
                    NbtTag::Byte(2),
                    NbtTag::Long(3),
                ]),
                Ok(at(1.0, 2.0, 3.0)),
            ),
            (doubles(&[f64::NAN, 100.0, 0.0]), Err(())),
        ]
        .map(|(pos, expected)| ("Pos", pos, expected.map(|pos| (pos, still))));
        let rotation_cases = [
            (floats(&[400.0, 300.0]), [400.0, 90.0]),
            (floats(&[-400.0, -300.0]), [-400.0, -90.0]),
            (floats(&[0.0, 200.0]), [0.0, 90.0]),
            (floats(&[720.5, 400.0]), [720.5, 40.0]),
            (floats(&[180.0, 90.0]), [180.0, 90.0]),
            (floats(&[f32::NAN, 20.0]), [0.0, 20.0]),
            (floats(&[30.0, f32::INFINITY]), [30.0, 0.0]),
            (doubles(&[1e300, 20.0]), [0.0, 20.0]),
            (floats(&[10.0]), still),
        ]
        .map(|(rotation, expected)| ("Rotation", rotation, Ok((None, expected))));

        let dir = temp_world_dir().unwrap();
        let mut app = persistence_test_app(&dir);
        for (key, tag, expected) in pos_cases.into_iter().chain(rotation_cases) {
            let case = format!("SAVE-PLAYER-002: {key} {tag:?}");
            let mut dat = PlayerDat::default();
            dat.root.child_tags.clear();
            dat.root.put(key, tag);
            let registry = app.world().resource::<PersistedRegistry>();
            let path = player_dat_path(&dir, test_profile().id);
            let snapshot = PersistedSnapshot::from_dat(dat, registry, &path).unwrap();
            let player = app
                .world_mut()
                .spawn((test_profile(), Transform::default().with_translation(here)))
                .id();
            apply_join_snapshot(app.world_mut(), player, &snapshot);

            let unreadable = app.world().get::<UnreadablePlayerDat>(player).is_some();
            assert_eq!(unreadable, expected.is_err(), "{case}");
            assert_eq!(snapshot.pos().is_err(), expected.is_err(), "{case}");
            if let Ok((pos, [yaw, pitch])) = expected {
                assert_eq!(snapshot.pos().unwrap(), pos, "{case}");
                let loaded = Transform {
                    translation: pos.unwrap_or(here),
                    rotation: Rotation::new(yaw, pitch),
                };
                assert_eq!(
                    app.world().get::<Transform>(player),
                    Some(&loaded),
                    "{case}"
                );
                assert_eq!(
                    [loaded.rotation.yaw(), loaded.rotation.pitch()],
                    [yaw, pitch],
                    "{case}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_dimension_change_keeps_a_health_above_the_base_maximum_from_a_transient_modifier() {
        use mcrs_minecraft_attribute_key::ModifierOperation;
        use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
        use mcrs_minecraft_engine_health::spawn_health;
        use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
        use mcrs_minecraft_resource::ResourceLocationBuf;

        let mut app = persistence_test_app(&temp_world_dir().unwrap());
        let bases = mcrs_minecraft_entity::attribute_bases(EntityType::Player).unwrap();
        let mut attributes = AttributeInstances::new(bases);
        let _change = attributes
            .apply(
                Attribute::MaxHealth,
                &InstanceEdit::Put(InstanceModifier::new(
                    ResourceLocationBuf::new("mcrs", "test_boost").unwrap(),
                    20.0,
                    ModifierOperation::AddValue,
                    ModifierKind::Transient,
                )),
            )
            .unwrap();
        let traveller = app.world_mut().spawn(test_profile()).id();
        let world = app.world_mut();
        spawn_attributes(world.commands().entity(traveller), attributes);
        world.flush();
        spawn_health(world.commands().entity(traveller), InitialHealth::new(30.0));
        world.flush();
        let registry = app
            .world_mut()
            .remove_resource::<PersistedRegistry>()
            .unwrap();
        let snapshot = registry
            .capture(app.world_mut(), traveller, CaptureCause::DimensionChange)
            .unwrap();
        let arrival = app.world_mut().spawn(test_profile()).id();
        registry.apply(app.world_mut(), arrival, &snapshot).unwrap();

        assert_eq!(
            app.world()
                .get::<Health>(arrival)
                .map(|health| health.state().health),
            Some(30.0),
            "the arrival clamps the health to the maximum that the carried modifiers give"
        );
    }
}
