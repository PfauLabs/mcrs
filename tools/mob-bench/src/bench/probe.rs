use glam::DVec3;

use crate::bench::scene::SAMPLE_PREFIX;

const GAME_TIME: [&str; 2] = ["The game time is ", "The time is "];
const COUNT: [&str; 2] = ["Test passed. Count: ", "Test passed, count: "];
const ENTITY_DATA: &str = " has the following entity data: ";
const SPRINT: &str = "Sprint completed with ";
const DAMAGE: [&str; 2] = ["Applied ", " damage to "];

#[must_use]
pub(crate) fn game_time(line: &str) -> Option<i64> {
    let (_, rest) = GAME_TIME
        .iter()
        .find_map(|marker| line.split_once(marker))?;
    rest.split(' ').next()?.trim().parse().ok()
}

#[must_use]
pub(crate) fn count(line: &str) -> Option<usize> {
    let (_, rest) = COUNT.iter().find_map(|marker| line.split_once(marker))?;
    rest.trim().parse().ok()
}

#[must_use]
pub(crate) fn count_or_zero(line: &str) -> Option<usize> {
    if line.trim_end().ends_with("Test failed") {
        return Some(0);
    }
    count(line)
}

#[must_use]
pub(crate) fn damage_applied(line: &str) -> bool {
    line.split_once(DAMAGE[0])
        .is_some_and(|(_, rest)| rest.contains(DAMAGE[1]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SamplePosition {
    pub index: usize,
    pub position: DVec3,
}

#[must_use]
pub(crate) fn sample_position(line: &str) -> Option<SamplePosition> {
    let (head, data) = line.split_once(ENTITY_DATA)?;
    let (_, index) = head.rsplit_once(SAMPLE_PREFIX)?;
    let index: usize = index.parse().ok()?;
    let inner = data.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut axes = inner
        .split(',')
        .map(|axis| axis.trim().trim_end_matches('d').parse::<f64>().ok());
    let (Some(Some(x)), Some(Some(y)), Some(Some(z))) = (axes.next(), axes.next(), axes.next())
    else {
        return None;
    };
    Some(SamplePosition {
        index,
        position: DVec3::new(x, y, z),
    })
}

#[must_use]
pub(crate) fn sprint_millis(line: &str) -> Option<f64> {
    let (_, rest) = line.split_once(SPRINT)?;
    let (_, rest) = rest.split_once(", or ")?;
    let (number, _) = rest.split_once(" ms")?;
    number.trim().parse().ok()
}
