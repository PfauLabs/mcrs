use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::mem;

use crate::Decision;
use crate::IssuedDecisions;
use crate::Replica;
use crate::StageConfig;
use crate::TileBrains;
use crate::tile_brains::{BrainRow, BrainState};
use glam::DVec3;
use mcrs_minecraft_brain::Cadence;
use mcrs_minecraft_brain::MobBrain;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_brain::Turn;
use mcrs_minecraft_brain::WakeMode;
use mcrs_minecraft_brain::think;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_mob_view::MobView;

#[derive(Clone, Debug)]
pub struct Stage<B> {
    config: StageConfig,
    tiles: BTreeMap<TileKey, TileBrains<B>>,
    locations: BTreeMap<EntityId, Location>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Location {
    tile: TileKey,
    key: EntityUuid,
}

#[derive(Debug)]
pub struct TickContext<'a, W: ?Sized> {
    pub tick: u64,
    pub config: StageConfig,
    pub replica: &'a Replica,
    pub world: &'a W,
}

#[derive(Debug)]
pub struct TileWork<'a, B> {
    tile: TileKey,
    brains: &'a mut TileBrains<B>,
}

impl<B> Stage<B> {
    #[must_use]
    pub fn new(config: StageConfig) -> Self {
        Self {
            config,
            tiles: BTreeMap::new(),
            locations: BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn config(&self) -> &StageConfig {
        &self.config
    }

    pub fn spawn(
        &mut self,
        tile: TileKey,
        mob: EntityId,
        key: EntityUuid,
        cadence: Cadence,
        brain: B,
    ) {
        self.despawn(mob);
        let wake = cadence.next_evaluation(0);
        self.tiles.entry(tile).or_default().insert(BrainRow {
            key,
            state: BrainState {
                mob,
                cadence,
                wake,
                woken: false,
                brain,
            },
        });
        self.locations.insert(mob, Location { tile, key });
    }

    pub fn despawn(&mut self, mob: EntityId) -> Option<B> {
        let location = self.locations.remove(&mob)?;
        let tiles = self.tiles.get_mut(&location.tile)?;
        let removed = tiles.remove(&location.key);
        if tiles.is_empty() {
            self.tiles.remove(&location.tile);
        }
        removed.map(|removed| removed.state.brain)
    }

    pub fn relocate(&mut self, mob: EntityId, to: TileKey) {
        let Some(location) = self.locations.get_mut(&mob) else {
            return;
        };
        if location.tile == to {
            return;
        }
        let from = mem::replace(&mut location.tile, to);
        let key = location.key;
        let Some(tiles) = self.tiles.get_mut(&from) else {
            return;
        };
        let removed = tiles.remove(&key);
        if tiles.is_empty() {
            self.tiles.remove(&from);
        }
        if let Some(removed) = removed {
            self.tiles.entry(to).or_default().insert(removed);
        }
    }

    pub fn relocate_all(&mut self, moves: impl IntoIterator<Item = (EntityId, TileKey)>) {
        let mut leaving: BTreeMap<TileKey, Vec<EntityUuid>> = BTreeMap::new();
        let mut targets: BTreeMap<EntityUuid, TileKey> = BTreeMap::new();
        for (mob, to) in moves {
            let Some(location) = self.locations.get_mut(&mob) else {
                continue;
            };
            if location.tile == to {
                continue;
            }
            let from = mem::replace(&mut location.tile, to);
            leaving.entry(from).or_default().push(location.key);
            targets.insert(location.key, to);
        }
        let mut entering: BTreeMap<TileKey, Vec<BrainRow<B>>> = BTreeMap::new();
        for (from, mut keys) in leaving {
            let Some(tiles) = self.tiles.get_mut(&from) else {
                continue;
            };
            keys.sort_unstable();
            for removed in tiles.remove_all(&keys) {
                if let Some(&to) = targets.get(&removed.key) {
                    entering.entry(to).or_default().push(removed);
                }
            }
            if tiles.is_empty() {
                self.tiles.remove(&from);
            }
        }
        for (to, mut entries) in entering {
            entries.sort_by_key(|entry| entry.key);
            self.tiles.entry(to).or_default().insert_all(entries);
        }
    }

    #[must_use]
    pub fn tile_of(&self, mob: EntityId) -> Option<TileKey> {
        self.locations.get(&mob).map(|location| location.tile)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.locations.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.locations.is_empty()
    }

    pub fn tiles(&self) -> impl Iterator<Item = (TileKey, &TileBrains<B>)> {
        self.tiles.iter().map(|(&tile, brains)| (tile, brains))
    }

    #[must_use]
    pub fn evaluations(&self) -> u64 {
        self.tiles.values().map(TileBrains::evaluations).sum()
    }

    pub fn work(&mut self) -> Vec<TileWork<'_, B>> {
        self.tiles
            .iter_mut()
            .map(|(&tile, brains)| TileWork { tile, brains })
            .collect()
    }

    pub fn collect(&mut self, tick: u64) -> IssuedDecisions {
        let mut issued = IssuedDecisions {
            tick,
            tiles: BTreeMap::new(),
        };
        for (&tile, brains) in &mut self.tiles {
            if !brains.decisions.is_empty() {
                issued.tiles.insert(tile, mem::take(&mut brains.decisions));
            }
        }
        issued
    }
}

impl<B> TileWork<'_, B> {
    #[must_use]
    pub const fn tile(&self) -> TileKey {
        self.tile
    }

    pub fn run<W: ?Sized>(&mut self, cx: &TickContext<'_, W>)
    where
        B: MobBrain<W>,
    {
        let tick = cx.tick;
        let brains = &mut *self.brains;
        brains.decisions.clear();
        brains.near_players.clear();
        for fact in cx.replica.facts(self.tile, tick) {
            if let Some(at) = brains.position(fact.mob)
                && let Some(state) = brains.rows.value_mut(at)
            {
                state.woken = true;
            }
        }
        let views = cx.replica.views(self.tile, tick);
        let mut loaded_range: Option<f64> = None;
        let TileBrains {
            rows,
            near_players,
            decisions,
            evaluations,
        } = brains;
        for index in 0..rows.len() {
            let Some(key) = rows.get(index).map(|row| row.key) else {
                continue;
            };
            let Some(BrainState {
                mob,
                cadence,
                wake,
                woken,
                brain,
            }) = rows.value_mut(index)
            else {
                continue;
            };
            let woken = mem::take(woken);
            if !woken && *wake > tick {
                continue;
            }
            let full = cadence.is_full_evaluation(tick);
            let Some(view) = view_of(views, index, *mob, &key) else {
                if woken {
                    *wake = (*wake).min(cadence.next_evaluation(tick));
                }
                if *wake <= tick {
                    *wake =
                        cadence.next_evaluation(if full { tick.saturating_add(1) } else { tick });
                }
                continue;
            };
            let players: &[PlayerRow] = if full {
                let range = brain.rules().player_range;
                if loaded_range.is_none_or(|loaded| loaded < range) {
                    loaded_range = Some(range);
                    near_players.clear();
                    load_players(cx, views, range, near_players);
                }
                near_players
            } else {
                &[]
            };
            let turn = Turn {
                tick,
                seed: cx.config.seed(),
                max_lag: cx.config.max_lag(),
                cadence: *cadence,
                view,
                players,
                world: cx.world,
            };
            let Some(intents) = think(brain, wake, *cadence, woken, &turn) else {
                continue;
            };
            *evaluations += 1;
            if cx.config.wake() == WakeMode::Poll {
                *wake = turn.next_evaluation();
            }
            if !intents.is_empty() {
                decisions.push(Decision {
                    mob: *mob,
                    key,
                    issue_tick: tick,
                    intents,
                });
            }
        }
    }
}

fn view_of<'a>(
    views: &'a [MobView],
    index: usize,
    mob: EntityId,
    key: &EntityUuid,
) -> Option<&'a MobView> {
    if let Some(view) = views.get(index)
        && view.mob == mob
    {
        return Some(view);
    }
    let at = views.binary_search_by_key(key, |view| view.key).ok()?;
    views.get(at).filter(|view| view.mob == mob)
}

fn load_players<W: ?Sized>(
    cx: &TickContext<'_, W>,
    views: &[MobView],
    range: f64,
    out: &mut Vec<PlayerRow>,
) {
    let Some(table) = cx.replica.players(cx.tick) else {
        return;
    };
    if table.is_empty() {
        return;
    }
    let mut min = DVec3::new(f64::INFINITY, 0.0, f64::INFINITY);
    let mut max = DVec3::new(f64::NEG_INFINITY, 0.0, f64::NEG_INFINITY);
    for view in views {
        min.x = min.x.min(view.position.x);
        min.z = min.z.min(view.position.z);
        max.x = max.x.max(view.position.x);
        max.z = max.z.max(view.position.z);
    }
    if min.x > max.x {
        return;
    }
    let margin = range + 1.0;
    table.collect_in(
        DVec3::new(min.x - margin, 0.0, min.z - margin),
        DVec3::new(max.x + margin, 0.0, max.z + margin),
        out,
    );
}
