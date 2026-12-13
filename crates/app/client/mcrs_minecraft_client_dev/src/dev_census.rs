use std::time::Duration;

use bevy::prelude::*;
use mcrs_minecraft_engine_column_lifecycle::{ColumnSample, ColumnStage};

use mcrs_minecraft_gui_debug::JoinedTraces;

#[derive(Resource)]
pub struct Census {
    interval: Duration,
    next: Duration,
    started: std::time::Instant,
}

impl Census {
    pub fn every(seconds: f32) -> Self {
        Self {
            interval: Duration::try_from_secs_f32(seconds.max(0.05)).unwrap_or(Duration::MAX),
            next: Duration::ZERO,
            started: std::time::Instant::now(),
        }
    }
}

pub fn due(census: Res<Census>, time: Res<Time>) -> bool {
    time.elapsed() >= census.next
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the log line is built once per census interval, and only when the census knob is set"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(7))]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "the next deadline is always later than the current one, so the write is a real change"
    )
)]
pub fn census(
    mut census: ResMut<Census>,
    time: Res<Time>,
    mut samples: Local<Vec<ColumnSample>>,
    mut sent: Local<Vec<Duration>>,
    traces: JoinedTraces,
) {
    census.next = time.elapsed() + census.interval;

    traces.snapshot(&mut samples);
    let mut counts = [0usize; ColumnStage::ALL.len()];
    sent.clear();
    for sample in &samples {
        if let Some(count) = counts.get_mut(sample.stage as usize) {
            *count += 1;
        }
        if let Some(after) = sample.sent_after {
            sent.push(after);
        }
    }
    sent.sort_unstable();
    let quantile = |sorted: &[Duration], at: f32| -> f32 {
        let index = (sorted.len().saturating_sub(1) as f32 * at).round() as usize;
        sorted
            .get(index)
            .map_or(f32::NAN, |duration| duration.as_secs_f32() * 1000.0)
    };
    let tally = ColumnStage::ALL
        .iter()
        .map(|stage| {
            format!(
                "{}={}",
                stage.label(),
                counts.get(*stage as usize).copied().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut hop = Vec::new();
    let hops = ColumnStage::ALL
        .iter()
        .skip(1)
        .map(|stage| {
            hop.clear();
            hop.extend(samples.iter().filter_map(|sample| sample.hop(*stage)));
            hop.sort_unstable();
            format!(
                "{}={:.0}/{:.0}",
                stage.label(),
                quantile(&hop, 0.5),
                quantile(&hop, 0.95)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    info!(
        target: "census",
        "census t={:.1}s traced={} {tally} sent_p50={:.0}ms sent_p95={:.0}ms hop_p50/p95 {hops}",
        census.started.elapsed().as_secs_f32(),
        samples.len(),
        quantile(&sent, 0.5),
        quantile(&sent, 0.95),
    );
}
