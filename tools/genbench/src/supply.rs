use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Supply {
    pub generator_lines: u32,
    pub cell_lines: u32,
    pub interval_us: u64,
    pub busy_us: u64,
    pub receive_us: u64,
    pub finish_us: u64,
    pub dispatch_us: u64,
    pub pack_tasks: u64,
    pub pack_work_us: u64,
    pub in_flight_max: u64,
    pub queued_max: u64,
    pub ready_max: u64,
    pub parked_max: u64,
    pub staged_bytes_max: u64,
    pub staged_max: u64,
    pub staged_bytes_per_entry: u64,
    pub fill_columns: u64,
    pub refills: u64,
    pub evicted: u64,
    pub cell_landed: u64,
    pub cell_landed_max: u64,
    pub cell_held_gets_max: u64,
    pub cell_deferred_max: u64,
}

struct Line<'a> {
    kind: &'a str,
    pairs: Vec<(&'a str, &'a str)>,
}

impl Line<'_> {
    fn value(&self, key: &str) -> u64 {
        self.pairs
            .iter()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0)
    }
}

fn lines(log: &str) -> impl Iterator<Item = Line<'_>> {
    const MARK: &str = "column_supply: ";
    log.lines().filter_map(|line| {
        let rest = &line[line.find(MARK)? + MARK.len()..];
        let mut words = rest.split_whitespace();
        let kind = words.next()?;
        let pairs = words.filter_map(|word| word.split_once('=')).collect();
        Some(Line { kind, pairs })
    })
}

pub fn parse(log: &str) -> Supply {
    let mut supply = Supply::default();
    let mut staged_bytes = 0u64;
    let mut staged = 0u64;
    for line in lines(log) {
        match line.kind {
            "generator" => {
                supply.generator_lines += 1;
                supply.interval_us += line.value("interval_us");
                supply.busy_us += line.value("busy_us");
                supply.receive_us += line.value("receive_us");
                supply.finish_us += line.value("finish_us");
                supply.dispatch_us += line.value("dispatch_us");
                supply.pack_tasks += line.value("pack_tasks");
                supply.pack_work_us += line.value("pack_work_us");
                supply.in_flight_max = supply.in_flight_max.max(line.value("in_flight"));
                supply.queued_max = supply.queued_max.max(line.value("queued_max"));
                supply.ready_max = supply.ready_max.max(line.value("ready_max"));
                supply.parked_max = supply.parked_max.max(line.value("parked"));
                supply.staged_bytes_max = supply.staged_bytes_max.max(line.value("staged_bytes"));
                supply.staged_max = supply.staged_max.max(line.value("staged"));
                staged_bytes += line.value("staged_bytes");
                staged += line.value("staged");
                supply.fill_columns += line.value("fill_columns");
                supply.refills += line.value("refills");
                supply.evicted += line.value("evicted");
            }
            "cell" => {
                supply.cell_lines += 1;
                supply.cell_landed += line.value("landed");
                supply.cell_landed_max = supply.cell_landed_max.max(line.value("landed_max"));
                supply.cell_held_gets_max =
                    supply.cell_held_gets_max.max(line.value("waiting_max"));
                supply.cell_deferred_max = supply.cell_deferred_max.max(line.value("deferred"));
            }
            _ => {}
        }
    }
    supply.staged_bytes_per_entry = staged_bytes.checked_div(staged).unwrap_or(0);
    supply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_and_maxima_cover_both_kinds_and_skip_other_lines() {
        let log = "\
INFO other: noise a=1
 2026 INFO world{x}: column_supply: generator dimension=minecraft:overworld interval_us=1000 busy_us=10 dispatch_us=4 pack_tasks=3 in_flight=40 queued_max=7 ready_max=90 staged_bytes=100
INFO column_supply: generator dimension=minecraft:overworld interval_us=500 busy_us=20 dispatch_us=6 pack_tasks=5 in_flight=30 queued_max=16 ready_max=12 staged_bytes=50
INFO column_supply: cell passes=20 landed=8 landed_max=5 waiting_max=11
INFO column_supply: cell passes=20 landed=4 landed_max=6 waiting_max=3
";
        let supply = parse(log);
        assert_eq!((supply.generator_lines, supply.cell_lines), (2, 2));
        assert_eq!(
            (
                supply.interval_us,
                supply.busy_us,
                supply.dispatch_us,
                supply.pack_tasks
            ),
            (1500, 30, 10, 8)
        );
        assert_eq!(
            (supply.in_flight_max, supply.queued_max, supply.ready_max),
            (40, 16, 90)
        );
        assert_eq!(supply.staged_bytes_max, 100);
        assert_eq!(
            (
                supply.cell_landed,
                supply.cell_landed_max,
                supply.cell_held_gets_max
            ),
            (12, 6, 11)
        );
    }
}
