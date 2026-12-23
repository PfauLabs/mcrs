const MCRS_TICK: &str = "mcrs_tick: micros=";
const AVERAGE: &str = "Average time per tick: ";
const PERCENTILES: &str = "Percentiles: P50: ";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TickWindow {
    pub average: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
}

pub(crate) fn tick_windows<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<TickWindow> {
    let mut windows = Vec::new();
    let mut average = None;
    for line in lines {
        if let Some((_, rest)) = line.split_once(AVERAGE) {
            average = millis(rest);
        } else if let Some((_, rest)) = line.split_once(PERCENTILES) {
            let mut parts = rest.split(" P9").map(millis);
            let (Some(average), Some(Some(p50)), Some(Some(p95)), Some(Some(p99))) =
                (average.take(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            windows.push(TickWindow {
                average,
                p50,
                p95,
                p99,
            });
        }
    }
    windows
}

fn millis(text: &str) -> Option<f64> {
    let (number, _) = text.split_once("ms")?;
    number.rsplit(' ').next()?.parse().ok()
}

#[must_use]
pub(crate) fn mcrs_tick_millis(line: &str) -> Option<f64> {
    let (_, micros) = line.split_once(MCRS_TICK)?;
    let micros: f64 = micros.trim().parse().ok()?;
    Some(micros / 1e3)
}

#[must_use]
pub(crate) fn nearest_rank(sorted: &[f64], quantile: f64) -> f64 {
    let index = (quantile * sorted.len() as f64).ceil() as usize;
    sorted.get(index.saturating_sub(1)).copied().unwrap_or(0.0)
}

#[must_use]
pub(crate) fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

#[must_use]
pub(crate) fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
