#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTimeMarker {
    pub ticks: u32,
    pub period_ticks: Option<u32>,
    pub show_in_commands: bool,
}

impl ClockTimeMarker {
    #[must_use]
    pub fn occurs_at(&self, total_ticks: i64) -> bool {
        let ticks = i64::from(self.ticks);
        match self.period_ticks.map(i64::from) {
            Some(period) => total_ticks % period == ticks,
            None => total_ticks == ticks,
        }
    }

    #[must_use]
    pub fn next_after(&self, total_ticks: i64) -> i64 {
        let ticks = i64::from(self.ticks);
        match self.period_ticks.map(i64::from) {
            Some(period) => {
                let delta = ticks - total_ticks % period;
                if delta > 0 {
                    total_ticks.saturating_add(delta)
                } else {
                    total_ticks.saturating_add(period + delta)
                }
            }
            None => ticks,
        }
    }
}
