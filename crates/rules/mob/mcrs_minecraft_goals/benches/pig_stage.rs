use std::time::Duration;
use std::time::Instant;

use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use mcrs_minecraft_brain::BrainRow;
use mcrs_minecraft_brain::BrainTick;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_brain::WakeMode;
use mcrs_minecraft_brain::run_brains;
use mcrs_minecraft_goals::PigBrain;
use mcrs_minecraft_mob_fixtures::FlatGround;
use mcrs_minecraft_mob_fixtures::IdleRule;
use mcrs_minecraft_mob_fixtures::PenConfig;
use mcrs_minecraft_mob_fixtures::PigPen;
use mcrs_minecraft_mob_fixtures::StepError;
use mcrs_minecraft_random::WorldSeed;
use rayon::ThreadPool;
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;

const PIGS: u32 = 50_000;
const WARM_UP_TICKS: u32 = 300;
const REPORT_TICKS: u32 = 400;

fn pen(wake: WakeMode, idle: IdleRule) -> Result<PigPen, StepError> {
    let config = PenConfig {
        side: 1024,
        pigs: PIGS,
        players: 64,
        hurt_chance: 1.0 / 4000.0,
        idle,
        seed: 0xBE7C4,
    };
    let mut pen = PigPen::on_rows(config, WorldSeed(0xBE7C4), 2, wake);
    for _ in 0..WARM_UP_TICKS {
        pen.step_rows(run_brains)?;
    }
    Ok(pen)
}

fn timed_step(pen: &mut PigPen, pool: &ThreadPool, threads: usize) -> Result<Duration, StepError> {
    let mut elapsed = Duration::ZERO;
    pen.step_rows(
        |rows: &mut [BrainRow<PigBrain>],
         tick: &BrainTick<'_, FlatGround>,
         _: &mut Vec<PlayerRow>| {
            let per_task = rows.len().div_ceil(threads * 4).max(1);
            let start = Instant::now();
            let evaluations = pool.install(|| {
                rows.par_chunks_mut(per_task)
                    .zip(tick.views.par_chunks(per_task))
                    .zip(tick.woken.par_chunks(per_task))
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
            });
            elapsed = start.elapsed();
            evaluations
        },
    )?;
    Ok(elapsed)
}

fn report(
    wake: WakeMode,
    idle: IdleRule,
    pool: &ThreadPool,
    threads: usize,
) -> Result<(), StepError> {
    let mut pen = pen(wake, idle)?;
    let (evaluations, decisions) = (pen.evaluations(), pen.decisions());
    let mut walking = 0;
    let mut stage = Duration::ZERO;
    for _ in 0..REPORT_TICKS {
        stage += timed_step(&mut pen, pool, threads)?;
        walking += pen.walking();
    }
    let ticks = f64::from(REPORT_TICKS);
    let evaluations = (pen.evaluations() - evaluations) as f64 / ticks;
    let decisions = (pen.decisions() - decisions) as f64 / ticks;
    let per_tick = stage.as_secs_f64() / ticks;
    eprintln!(
        "{wake:?}, {idle:?}, {threads} threads: {evaluations:.0} evaluations ({:.2}% of the pigs) and \
         {decisions:.0} decisions in a tick, {:.0} walking; stage {:.3} ms a tick, {:.2} M \
         decisions/s, {:.2} M evaluations/s",
        evaluations / f64::from(PIGS) * 100.0,
        walking as f64 / ticks,
        per_tick * 1e3,
        decisions / per_tick / 1e6,
        evaluations / per_tick / 1e6,
    );
    Ok(())
}

fn pig_stage(criterion: &mut Criterion) {
    for threads in [1, 8, 16] {
        let Ok(pool) = ThreadPoolBuilder::new().num_threads(threads).build() else {
            eprintln!("no pool of {threads} threads");
            continue;
        };
        let reports = [
            (WakeMode::Sleep, IdleRule::AlwaysNear),
            (WakeMode::Poll, IdleRule::AlwaysNear),
            (WakeMode::Sleep, IdleRule::FromPlayers),
        ];
        for (wake, idle) in reports {
            if let Err(error) = report(wake, idle, &pool, threads) {
                eprintln!("{wake:?}, {idle:?}, {threads} threads: the pen fails with {error:?}");
            }
        }
        let mut pen = match pen(WakeMode::Sleep, IdleRule::AlwaysNear) {
            Ok(pen) => pen,
            Err(error) => {
                eprintln!("{threads} threads: the pen fails with {error:?}");
                continue;
            }
        };
        let mut failure = None;
        criterion.bench_function(
            &format!("stage tick of 50k pigs, {threads} threads"),
            |bencher| {
                bencher.iter_custom(|iterations| {
                    let mut total = Duration::ZERO;
                    for _ in 0..iterations {
                        match timed_step(&mut pen, &pool, threads) {
                            Ok(elapsed) => total += elapsed,
                            Err(error) => {
                                failure = Some(error);
                                break;
                            }
                        }
                    }
                    total
                });
            },
        );
        if let Some(error) = failure {
            eprintln!("{threads} threads: the timed step fails with {error:?}");
        }
    }
}

criterion_group!(benches, pig_stage);
criterion_main!(benches);
