use alloc::vec::Vec;
use core::hash::Hash;
use core::hash::Hasher;

use glam::DVec3;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_mob_ai::BrainRow;
use mcrs_minecraft_mob_ai::BrainTick;
use mcrs_minecraft_mob_ai::Cadence;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerTable;
use mcrs_minecraft_mob_ai::RowMismatch;
use mcrs_minecraft_mob_ai::WakeMode;
use mcrs_minecraft_mob_view::Applied;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_mob_view::DamageRecord;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_mob_view::Ticket;
use mcrs_minecraft_random::WorldSeed;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_vanilla_mob_ai::IDLE_RESET_RANGE;
use mcrs_minecraft_vanilla_mob_ai::PigBrain;
use mcrs_minecraft_vanilla_mob_ai::STROLL_IDLE_LIMIT;

use crate::FlatGround;
use crate::Pond;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdleRule {
    FromPlayers,
    AlwaysNear,
    AlwaysFar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenConfig {
    pub side: i32,
    pub pigs: u32,
    pub players: u32,
    pub hurt_chance: f64,
    pub idle: IdleRule,
    pub seed: u64,
}

#[derive(Debug)]
pub struct PigPen {
    config: PenConfig,
    ground: FlatGround,
    ai: RowAi,
    tick: u64,
    players: Vec<PlayerRow>,
    pigs: Vec<HostPig>,
    woken: Vec<EntityId>,
    decisions: u64,
}

#[derive(Debug)]
struct RowAi {
    seed: WorldSeed,
    max_lag: u8,
    wake: WakeMode,
    rows: Vec<BrainRow<PigBrain>>,
    views: Vec<MobView>,
    woken: Vec<bool>,
    players: PlayerTable,
    scratch: Vec<PlayerRow>,
    evaluations: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepError {
    LastTick,
    Rows(RowMismatch),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HostPig {
    key: EntityUuid,
    position: DVec3,
    cadence: Cadence,
    walk: Option<Walk>,
    path: Applied,
    look: Look,
    idle_time: u32,
    damage: Option<DamageRecord>,
    panic: Panic,
    on_fire: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Walk {
    target: DVec3,
    per_tick: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Idle,
    At { hold: u8 },
    Around,
}

const HURT: Part = Part(0xF000);
const PLACE: Part = Part(0xF001);
const PIG_SPEED: f64 = 0.25;
const GRASS_WALK: f64 = 2.2026;
const FAR_IDLE: u32 = 1000;

impl PigPen {
    #[must_use]
    pub fn new(config: PenConfig, seed: WorldSeed, max_lag: u8, wake: WakeMode) -> Self {
        Self::placed(config, |pigs| {
            let mut rows: Vec<_> = pigs
                .iter()
                .enumerate()
                .map(|(index, pig)| {
                    BrainRow::new(pig.key, mob(index), pig.cadence, PigBrain::default())
                })
                .collect();
            rows.sort_by_key(|row| row.key);
            RowAi {
                seed,
                max_lag,
                wake,
                rows,
                views: Vec::new(),
                woken: Vec::new(),
                players: PlayerTable::default(),
                scratch: Vec::new(),
                evaluations: 0,
            }
        })
    }

    fn placed(config: PenConfig, ai: impl FnOnce(&[HostPig]) -> RowAi) -> Self {
        let seed = WorldSeed(config.seed);
        let side = f64::from(config.side);
        let pigs: Vec<HostPig> = (0..config.pigs)
            .map(|index| {
                let key = EntityUuid::from_u128(u128::from(index) << 64);
                let mut random = KeyedRandom::new(seed, &key, 0, PLACE);
                let position = DVec3::new(random.unit() * side, 0.0, random.unit() * side);
                let offset = u8::try_from(random.below(4)).unwrap_or(0);
                HostPig {
                    key,
                    position,
                    cadence: Cadence::new(1, offset),
                    walk: None,
                    path: Applied::default(),
                    look: Look::Idle,
                    idle_time: match config.idle {
                        IdleRule::AlwaysFar => FAR_IDLE,
                        IdleRule::AlwaysNear | IdleRule::FromPlayers => 0,
                    },
                    damage: None,
                    panic: Panic::Calm,
                    on_fire: false,
                }
            })
            .collect();
        let players = (0..config.players)
            .map(|index| {
                let key = EntityUuid::from_u128(u128::from(index) << 64 | 1);
                let mut random = KeyedRandom::new(seed, &key, 0, PLACE);
                PlayerRow {
                    player: EntityId(u64::from(index)),
                    key,
                    position: DVec3::new(random.unit() * side, 0.0, random.unit() * side),
                    eye_height: EntityTypeData::PLAYER.eye_height,
                    flags: PlayerFlags::ALIVE,
                    visibility: 1.0,
                    vehicle: None,
                }
            })
            .collect();
        Self {
            config,
            ground: FlatGround {
                side: config.side,
                pond: None,
            },
            ai: ai(&pigs),
            tick: 0,
            players,
            pigs,
            woken: Vec::new(),
            decisions: 0,
        }
    }

    pub fn step(
        &mut self,
        run: impl FnOnce(
            &mut [BrainRow<PigBrain>],
            &BrainTick<'_, FlatGround>,
            &mut Vec<PlayerRow>,
        ) -> Result<usize, RowMismatch>,
    ) -> Result<u64, StepError> {
        let ai = &mut self.ai;
        let tick = self.tick.checked_add(1).ok_or(StepError::LastTick)?;
        self.tick = tick;
        ai.views.clear();
        ai.views.extend(
            self.pigs
                .iter()
                .enumerate()
                .map(|(index, pig)| view(index, pig, &self.ground)),
        );
        ai.woken.clear();
        ai.woken.resize(self.pigs.len(), false);
        for mob in self.woken.drain(..) {
            if let Some(woken) = usize::try_from(mob.0)
                .ok()
                .and_then(|index| ai.woken.get_mut(index))
            {
                *woken = true;
            }
        }
        ai.players.rebuild(self.players.iter().copied());
        for row in &mut ai.rows {
            if let Some(intents) = row.pending.take() {
                Self::apply(&mut self.pigs, row.mob, intents);
            }
        }
        let brain_tick = BrainTick {
            tick,
            seed: ai.seed,
            max_lag: ai.max_lag,
            wake: ai.wake,
            views: &ai.views,
            woken: &ai.woken,
            players: &ai.players,
            world: &self.ground,
        };
        let evaluations =
            run(&mut ai.rows, &brain_tick, &mut ai.scratch).map_err(StepError::Rows)?;
        ai.evaluations += evaluations as u64;
        self.decisions += ai.rows.iter().filter(|row| row.pending.is_some()).count() as u64;
        self.hot_step(tick);
        Ok(tick)
    }

    #[must_use]
    pub const fn tick(&self) -> u64 {
        self.tick.saturating_add(1)
    }

    #[must_use]
    pub const fn evaluations(&self) -> u64 {
        self.ai.evaluations
    }
    #[must_use]
    pub const fn decisions(&self) -> u64 {
        self.decisions
    }

    #[must_use]
    pub fn walking(&self) -> usize {
        self.pigs.iter().filter(|pig| pig.walk.is_some()).count()
    }

    #[must_use]
    pub fn state_hash(&self, scope: HashScope) -> u64 {
        let mut hasher = StateHasher::default();
        for pig in &self.pigs {
            pig.position.x.to_bits().hash(&mut hasher);
            pig.position.z.to_bits().hash(&mut hasher);
            pig.path.hash(&mut hasher);
            pig.idle_time.hash(&mut hasher);
            pig.damage.hash(&mut hasher);
            pig.panic.hash(&mut hasher);
        }
        for row in &self.ai.rows {
            row.mob.hash(&mut hasher);
            if scope == HashScope::Everything {
                row.wake.hash(&mut hasher);
            }
            row.brain.hash(&mut hasher);
        }
        hasher.finish()
    }

    pub fn hurt(&mut self, index: usize, cause: DamageCause) {
        let tick = self.tick;
        if let Some(pig) = self.pigs.get_mut(index) {
            pig.damage = Some(DamageRecord { tick, cause });
            pig.idle_time = 0;
            self.woken.push(mob(index));
        }
    }

    #[must_use]
    pub fn pig(&self, index: usize) -> Option<PenPig> {
        self.pigs.get(index).map(|pig| PenPig {
            walk_speed: pig.walk.map(|walk| walk.per_tick),
            walk_target: pig.walk.map(|walk| walk.target),
            look: match pig.look {
                Look::Idle => PenLook::Idle,
                Look::At { .. } => PenLook::AtPlayer,
                Look::Around => PenLook::Around,
            },
            panic: pig.panic,
        })
    }

    pub fn place_pig(&mut self, index: usize, position: DVec3) {
        if let Some(pig) = self.pigs.get_mut(index) {
            pig.position = position;
        }
    }

    pub fn flood(&mut self, pond: Pond) {
        self.ground.pond = Some(pond);
    }

    pub fn set_on_fire(&mut self, index: usize, on_fire: bool) {
        if let Some(pig) = self.pigs.get_mut(index) {
            pig.on_fire = on_fire;
        }
    }

    pub fn set_players(&mut self, players: Vec<PlayerRow>) {
        self.players = players;
    }

    fn apply(pigs: &mut [HostPig], mob: EntityId, intents: Intents) {
        let Some(pig) = usize::try_from(mob.0)
            .ok()
            .and_then(|index| pigs.get_mut(index))
        else {
            return;
        };
        match intents.path {
            Some(PathIntent::Walk {
                ticket,
                target,
                speed_modifier,
            }) => {
                let speed = f64::from(speed_modifier) * PIG_SPEED;
                pig.walk = Some(Walk {
                    target,
                    per_tick: speed * speed * GRASS_WALK,
                });
                pig.path = running(ticket);
            }
            Some(PathIntent::Clear { ticket }) => {
                pig.walk = None;
                pig.path = ended(ticket);
            }
            None => {}
        }
        match intents.look {
            Some(LookIntent::At { hold, .. }) => pig.look = Look::At { hold },
            Some(LookIntent::Around { .. }) => pig.look = Look::Around,
            Some(LookIntent::EndAround) if pig.look == Look::Around => pig.look = Look::Idle,
            Some(LookIntent::EndAround) | None => {}
        }
        if let Some(panic) = intents.panic {
            pig.panic = panic;
        }
    }

    fn hot_step(&mut self, tick: u64) {
        let seed = WorldSeed(self.config.seed);
        for (index, pig) in self.pigs.iter_mut().enumerate() {
            let mob = mob(index);
            let mut wake = false;
            if let Some(walk) = pig.walk {
                let dx = walk.target.x - pig.position.x;
                let dz = walk.target.z - pig.position.z;
                let distance = libm::sqrt(dx * dx + dz * dz);
                if distance <= walk.per_tick {
                    pig.position = walk.target;
                    pig.walk = None;
                    pig.path.progress = Progress::Ended;
                    wake = true;
                } else {
                    let share = walk.per_tick / distance;
                    pig.position.x += dx * share;
                    pig.position.z += dz * share;
                }
            }
            pig.look = match pig.look {
                Look::At { hold } if hold > 1 => Look::At { hold: hold - 1 },
                Look::At { .. } => Look::Idle,
                look => look,
            };
            let idle_time = match self.config.idle {
                IdleRule::AlwaysNear => 0,
                IdleRule::AlwaysFar => FAR_IDLE,
                IdleRule::FromPlayers => {
                    let near = self.players.iter().any(|player| {
                        player.is_qualified()
                            && player.position.distance_squared(pig.position)
                                < IDLE_RESET_RANGE * IDLE_RESET_RANGE
                    });
                    if near {
                        0
                    } else {
                        pig.idle_time.saturating_add(1)
                    }
                }
            };
            if idle_time == 0 && pig.idle_time >= STROLL_IDLE_LIMIT {
                wake = true;
            }
            pig.idle_time = idle_time;
            if KeyedRandom::new(seed, &pig.key, tick, HURT).chance(self.config.hurt_chance) {
                pig.damage = Some(DamageRecord {
                    tick,
                    cause: DamageCause::Panic,
                });
                pig.idle_time = 0;
                wake = true;
            }
            if wake {
                self.woken.push(mob);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenPig {
    pub walk_speed: Option<f64>,
    pub walk_target: Option<DVec3>,
    pub look: PenLook,
    pub panic: Panic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PenLook {
    Idle,
    AtPlayer,
    Around,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HashScope {
    Everything,
    Decisions,
}

fn mob(index: usize) -> EntityId {
    EntityId(index as u64)
}

const fn running(ticket: Ticket) -> Applied {
    Applied {
        ticket,
        progress: Progress::Running,
    }
}

const fn ended(ticket: Ticket) -> Applied {
    Applied {
        ticket,
        progress: Progress::Ended,
    }
}

fn view(index: usize, pig: &HostPig, ground: &FlatGround) -> MobView {
    let in_water = ground
        .pond
        .is_some_and(|pond| pond.holds(BlockPos::from(pig.position)));
    let marks = [
        (pig.panic == Panic::Panicking, MobFlags::IN_PANIC),
        (in_water, MobFlags::IN_WATER),
        (pig.on_fire, MobFlags::ON_FIRE),
    ];
    let flags = marks.into_iter().filter(|(set, _)| *set).fold(
        MobFlags::ALIVE.union(MobFlags::ON_GROUND),
        |flags, (_, flag)| flags.union(flag),
    );
    MobView {
        mob: mob(index),
        key: pig.key,
        position: pig.position,
        eye_height: EntityTypeData::PIG.eye_height,
        flags,
        idle_time: pig.idle_time,
        damage: pig.damage,
        disabled: ControlFlags::NONE,
        path: pig.path,
    }
}

struct StateHasher(u64);

impl Default for StateHasher {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Hasher for StateHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}
