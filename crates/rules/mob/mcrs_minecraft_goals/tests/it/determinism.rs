use glam::DVec3;
use mcrs_minecraft_brain::BrainRow;
use mcrs_minecraft_brain::BrainTick;
use mcrs_minecraft_brain::PlayerFlags;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_brain::RowMismatch;
use mcrs_minecraft_brain::WakeMode;
use mcrs_minecraft_brain::run_brains;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::PigBrain;
use mcrs_minecraft_mob_fixtures::FlatGround;
use mcrs_minecraft_mob_fixtures::HashScope;
use mcrs_minecraft_mob_fixtures::IdleRule;
use mcrs_minecraft_mob_fixtures::PenConfig;
use mcrs_minecraft_mob_fixtures::PigPen;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_random::WorldSeed;
use rayon::ThreadPool;
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;

fn scene() -> PenConfig {
    PenConfig {
        side: 256,
        pigs: 4_000,
        players: 12,
        hurt_chance: 1.0 / 400.0,
        idle: IdleRule::FromPlayers,
        seed: 0x5EED,
    }
}

fn pen_on_rows(config: PenConfig, wake: WakeMode) -> PigPen {
    PigPen::on_rows(config, WorldSeed(0x5EED), 2, wake)
}

fn run_split(
    pool: &ThreadPool,
    rows_per_task: usize,
    rows: &mut [BrainRow<PigBrain>],
    tick: &BrainTick<'_, FlatGround>,
) -> Result<usize, RowMismatch> {
    pool.install(|| {
        rows.par_chunks_mut(rows_per_task)
            .zip(tick.views.par_chunks(rows_per_task))
            .zip(tick.woken.par_chunks(rows_per_task))
            .map_init(Vec::new, |players, ((rows, views), woken)| {
                run_brains(
                    rows,
                    &BrainTick {
                        views,
                        woken,
                        ..*tick
                    },
                    players,
                )
            })
            .try_reduce(|| 0, |left, right| Ok(left + right))
    })
}

fn run_on(
    pool: &ThreadPool,
    ticks: u32,
    rows_per_task: usize,
    scope: HashScope,
    wake: WakeMode,
) -> Vec<u64> {
    let mut pen = pen_on_rows(scene(), wake);
    (0..ticks)
        .map(|_| {
            pen.step_rows(|rows, tick, _| run_split(pool, rows_per_task, rows, tick))
                .unwrap();
            pen.state_hash(scope)
        })
        .collect()
}

fn assert_thread_layouts_agree(ticks: u32, layouts: &[(usize, usize)]) -> u64 {
    let (serial, decisions) = {
        let mut pen = pen_on_rows(scene(), WakeMode::Sleep);
        let hashes: Vec<u64> = (0..ticks)
            .map(|_| {
                pen.step_rows(run_brains).unwrap();
                pen.state_hash(HashScope::Everything)
            })
            .collect();
        (hashes, pen.decisions())
    };
    for &(threads, rows_per_task) in layouts {
        let pool = ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let hashes = run_on(
            &pool,
            ticks,
            rows_per_task,
            HashScope::Everything,
            WakeMode::Sleep,
        );
        let first_difference = hashes.iter().zip(&serial).position(|(a, b)| a != b);
        assert_eq!(
            first_difference, None,
            "{threads} threads with {rows_per_task} rows per task"
        );
    }
    decisions
}

fn walk_and_hit(pen: &mut PigPen, tick: u64, hit_tick: u64) {
    let mut players: Vec<PlayerRow> = (0..2)
        .map(|index| PlayerRow {
            player: EntityId(100 + index),
            key: EntityUuid::from_u128(u128::from(100 + index) << 64 | 1),
            position: DVec3::new(f64::from(index as u32) * 200.0 + 20.0, 0.0, 30.0),
            eye_height: 1.62,
            flags: PlayerFlags::ALIVE,
            visibility: 1.0,
            vehicle: None,
        })
        .collect();
    players.push(PlayerRow {
        player: EntityId(7),
        key: EntityUuid::from_u128(7 << 64 | 1),
        position: DVec3::new(tick as f64 * 0.4, 0.0, 128.0),
        eye_height: 1.62,
        flags: PlayerFlags::ALIVE,
        visibility: 0.8,
        vehicle: None,
    });
    pen.set_players(players);
    if tick == hit_tick {
        for index in 0..300 {
            pen.hurt(index, DamageCause::Panic);
        }
    }
}

fn run_scene(wake: WakeMode, ticks: u32, hit_tick: u64) -> (Vec<u64>, u64) {
    let config = PenConfig {
        hurt_chance: 1.0 / 2000.0,
        players: 0,
        ..scene()
    };
    let mut pen = pen_on_rows(config, wake);
    let hashes = (0..ticks)
        .map(|_| {
            let tick = pen.tick();
            walk_and_hit(&mut pen, tick, hit_tick);
            pen.step_rows(run_brains).unwrap();
            pen.state_hash(HashScope::Decisions)
        })
        .collect();
    (hashes, pen.evaluations())
}

fn assert_sleep_matches_poll(ticks: u32, hit_tick: u64) {
    let (sleep, asleep) = run_scene(WakeMode::Sleep, ticks, hit_tick);
    let (poll, awake) = run_scene(WakeMode::Poll, ticks, hit_tick);
    let first_difference = sleep.iter().zip(&poll).position(|(a, b)| a != b);
    assert_eq!(
        first_difference, None,
        "the first tick where sleep and poll differ"
    );
    assert!(
        asleep * 5 < awake,
        "sleep runs a fraction of the polled evaluations: {asleep} against {awake}"
    );
}

#[test]
fn one_and_eight_threads_give_equal_hashes_in_a_short_run() {
    let decisions = assert_thread_layouts_agree(40, &[(1, 64), (8, 1)]);
    assert!(decisions > 0, "the scene makes decisions");
}

#[test]
fn sleep_gives_the_decisions_of_polling_in_a_short_walk() {
    assert_sleep_matches_poll(40, 20);
}

mod exhaustive {
    use super::*;

    #[test]
    fn one_eight_and_sixteen_threads_give_equal_hashes_in_each_tick() {
        let decisions =
            assert_thread_layouts_agree(200, &[(1, 64), (8, 1), (8, 3), (16, 2), (16, 7)]);
        assert!(decisions > 1_000, "the scene makes decisions");
    }

    #[test]
    fn sleep_gives_the_decisions_of_polling_tick_for_tick_with_fewer_evaluations() {
        assert_sleep_matches_poll(640, 150);
    }
}
