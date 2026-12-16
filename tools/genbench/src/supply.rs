use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Supply {
    pub generator_lines: u32,
    pub cell_lines: u32,
    pub interval_us: u64,
    pub busy_us: u64,
    pub dispatch_us: u64,
    pub pack_us: u64,
    pub full_us: u64,
    pub full_passes: u64,
    pub parked_at_full: u64,
    pub parked_at_full_max: u64,
    pub waiting_max: u64,
    pub in_flight_max: u64,
    pub parked_max: u64,
    pub slots: u64,
    pub staged_bytes_max: u64,
    pub cell_landed: u64,
    pub cell_landed_max: u64,
    pub cell_waiting_gets_max: u64,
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
    for line in lines(log) {
        match line.kind {
            "generator" => {
                supply.generator_lines += 1;
                supply.interval_us += line.value("interval_us");
                supply.busy_us += line.value("busy_us");
                supply.dispatch_us += line.value("dispatch_us");
                supply.pack_us += line.value("pack_us");
                supply.full_us += line.value("full_us");
                supply.full_passes += line.value("full_passes");
                supply.parked_at_full += line.value("parked_at_full");
                supply.parked_at_full_max = supply
                    .parked_at_full_max
                    .max(line.value("parked_at_full_max"));
                supply.waiting_max = supply.waiting_max.max(line.value("waiting_max"));
                supply.in_flight_max = supply.in_flight_max.max(line.value("in_flight"));
                supply.parked_max = supply.parked_max.max(line.value("parked"));
                supply.slots = supply.slots.max(line.value("slots"));
                supply.staged_bytes_max = supply.staged_bytes_max.max(line.value("staged_bytes"));
            }
            "cell" => {
                supply.cell_lines += 1;
                supply.cell_landed += line.value("landed");
                supply.cell_landed_max = supply.cell_landed_max.max(line.value("landed_max"));
                supply.cell_waiting_gets_max =
                    supply.cell_waiting_gets_max.max(line.value("waiting_max"));
            }
            _ => {}
        }
    }
    supply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_and_maxima_cover_both_kinds_and_skip_other_lines() {
        let log = "\
INFO other: noise a=1
 2026 INFO world{x}: column_supply: generator dimension=minecraft:overworld interval_us=1000 busy_us=10 full_us=5 parked_at_full=3 parked_at_full_max=2 waiting_max=7 slots=64 in_flight=40 staged_bytes=100
INFO column_supply: generator dimension=minecraft:overworld interval_us=500 busy_us=20 full_us=1 parked_at_full=4 parked_at_full_max=9 waiting_max=2 slots=64 in_flight=60 staged_bytes=50
INFO column_supply: cell passes=20 landed=8 landed_max=5 waiting_max=11
INFO column_supply: cell passes=20 landed=4 landed_max=6 waiting_max=3
";
        let supply = parse(log);
        assert_eq!((supply.generator_lines, supply.cell_lines), (2, 2));
        assert_eq!(
            (supply.interval_us, supply.busy_us, supply.full_us),
            (1500, 30, 6)
        );
        assert_eq!((supply.parked_at_full, supply.parked_at_full_max), (7, 9));
        assert_eq!(
            (supply.waiting_max, supply.in_flight_max, supply.slots),
            (7, 60, 64)
        );
        assert_eq!(supply.staged_bytes_max, 100);
        assert_eq!(
            (
                supply.cell_landed,
                supply.cell_landed_max,
                supply.cell_waiting_gets_max
            ),
            (12, 6, 11)
        );
    }
}
