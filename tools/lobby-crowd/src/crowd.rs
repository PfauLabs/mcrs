use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::heads::Heads;
use crate::link::Link;
use crate::schedule::client_protocols;
use mcrs_minecraft_lobby_scenario::Clock;
use mcrs_minecraft_lobby_scenario::Scenario;
use mcrs_minecraft_lobby_scenario::own_usage;
use mcrs_minecraft_lobby_scenario::{ClientSample, JoinRecord, Loss, PacketCount, Probe};

pub(crate) const GAME_PACKETS: &[&str] =
    mcrs_minecraft_protocol_clientbound::table::game_clientbound::NAMES;
const LATE_US: u64 = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Stay,
    Rejoin,
    Leave,
}

#[derive(Default)]
struct Slot {
    order: AtomicU8,
    is_online: AtomicU8,
    shown_players: AtomicU32,
}

#[derive(Default)]
struct PacketRow {
    count: AtomicU64,
    bytes: AtomicU64,
}

pub struct Crowd {
    pub address: SocketAddr,
    pub clock: Clock,
    pub scenario: Scenario,
    link: Arc<Link>,
    heads: Heads,
    protocols: Vec<i32>,
    slots: Vec<Slot>,
    bot_ticks: AtomicU64,
    late_bot_ticks: AtomicU64,
    most_late_us: AtomicU64,
    packets: Vec<PacketRow>,
    finished_joins: AtomicU64,
    joins: Mutex<Vec<JoinRecord>>,
    losses: Mutex<Vec<Loss>>,
    probes: Mutex<Vec<Probe>>,
}

fn lock<T>(cell: &Mutex<T>) -> MutexGuard<'_, T> {
    cell.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Crowd {
    pub fn new(address: SocketAddr, clock: Clock, scenario: Scenario) -> Self {
        Self {
            address,
            clock,
            link: Arc::new(Link::new(scenario.link)),
            heads: Heads::default(),
            protocols: client_protocols(&scenario),
            slots: (0..scenario.most_players())
                .map(|_| Slot::default())
                .collect(),
            scenario,
            bot_ticks: AtomicU64::new(0),
            late_bot_ticks: AtomicU64::new(0),
            most_late_us: AtomicU64::new(0),
            packets: GAME_PACKETS.iter().map(|_| PacketRow::default()).collect(),
            finished_joins: AtomicU64::new(0),
            joins: Mutex::default(),
            losses: Mutex::default(),
            probes: Mutex::default(),
        }
    }

    pub(crate) fn link(&self) -> &Arc<Link> {
        &self.link
    }

    pub(crate) fn heads(&self) -> &Heads {
        &self.heads
    }

    pub(crate) fn protocol(&self, bot: usize) -> i32 {
        self.protocols.get(bot).copied().unwrap_or_default()
    }

    pub fn order(&self, bot: usize, order: Order) {
        if let Some(slot) = self.slots.get(bot) {
            slot.order.store(order as u8, Ordering::Relaxed);
        }
    }

    pub(crate) fn take_order(&self, bot: usize) -> Order {
        let taken = self.slots.get(bot).map(|slot| {
            if slot.order.load(Ordering::Relaxed) == 0 {
                0
            } else {
                slot.order.swap(0, Ordering::Relaxed)
            }
        });
        match taken {
            Some(1) => Order::Rejoin,
            Some(2) => Order::Leave,
            _ => Order::Stay,
        }
    }

    pub(crate) fn set_online(&self, bot: usize, online: bool) {
        if let Some(slot) = self.slots.get(bot) {
            slot.is_online.store(u8::from(online), Ordering::Relaxed);
            slot.shown_players.store(0, Ordering::Relaxed);
        }
    }

    pub(crate) fn sees(&self, bot: usize, players: usize) {
        if let Some(slot) = self.slots.get(bot) {
            slot.shown_players.store(
                u32::try_from(players).unwrap_or(u32::MAX),
                Ordering::Relaxed,
            );
        }
    }

    pub fn online_bots(&self) -> Vec<usize> {
        let slots = self.slots.iter().enumerate();
        slots
            .filter(|(_, slot)| slot.is_online.load(Ordering::Relaxed) == 1)
            .map(|(bot, _)| bot)
            .collect()
    }

    pub fn finished_joins(&self) -> u64 {
        self.finished_joins.load(Ordering::Relaxed)
    }

    pub(crate) fn ticked(&self, late_us: u64) {
        self.bot_ticks.fetch_add(1, Ordering::Relaxed);
        if late_us > LATE_US {
            self.late_bot_ticks.fetch_add(1, Ordering::Relaxed);
        }
        self.most_late_us.fetch_max(late_us, Ordering::Relaxed);
    }

    pub(crate) fn received(&self, id: i32, bytes: usize) {
        let row = usize::try_from(id).ok();
        if let Some(row) = row.and_then(|row| self.packets.get(row)) {
            row.count.fetch_add(1, Ordering::Relaxed);
            row.bytes.fetch_add(bytes as u64, Ordering::Relaxed);
        }
    }

    pub(crate) fn joined(&self, record: JoinRecord) {
        lock(&self.joins).push(record);
        self.finished_joins.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn lost(&self, bot: usize, reason: String) {
        lock(&self.losses).push(Loss {
            at_us: self.clock.now(),
            bot,
            reason,
        });
    }

    pub(crate) fn probed(&self, probes: Vec<Probe>) {
        lock(&self.probes).extend(probes);
    }

    pub fn sample(&self) -> ClientSample {
        let usage = own_usage(self.clock).unwrap_or_default();
        let mut online = 0;
        let mut shown = 0;
        let mut shown_max = 0;
        for slot in &self.slots {
            if slot.is_online.load(Ordering::Relaxed) == 1 {
                online += 1;
                let seen = u64::from(slot.shown_players.load(Ordering::Relaxed));
                shown += seen;
                shown_max = seen.max(shown_max);
            }
        }
        ClientSample {
            at_us: self.clock.now(),
            online,
            shown_players: shown,
            shown_players_max: shown_max,
            received_bytes: self.link.wire.received.load(Ordering::Relaxed),
            sent_bytes: self.link.wire.sent.load(Ordering::Relaxed),
            bot_ticks: self.bot_ticks.load(Ordering::Relaxed),
            late_bot_ticks: self.late_bot_ticks.load(Ordering::Relaxed),
            most_late_us: self.most_late_us.swap(0, Ordering::Relaxed),
            cpu_us: usage.cpu_us,
            rss_bytes: usage.rss_bytes,
        }
    }

    pub fn packet_counts(&self) -> Vec<PacketCount> {
        GAME_PACKETS
            .iter()
            .zip(&self.packets)
            .map(|(name, row)| PacketCount {
                name: (*name).to_owned(),
                count: row.count.load(Ordering::Relaxed),
                bytes: row.bytes.load(Ordering::Relaxed),
            })
            .collect()
    }

    pub fn take_records(&self) -> (Vec<JoinRecord>, Vec<Loss>, Vec<Probe>) {
        let mut joins = std::mem::take(&mut *lock(&self.joins));
        joins.sort_unstable_by_key(|join| (join.scheduled_us, join.bot));
        let mut probes = std::mem::take(&mut *lock(&self.probes));
        probes.sort_unstable_by_key(|probe| probe.scheduled_us);
        (joins, std::mem::take(&mut *lock(&self.losses)), probes)
    }
}
