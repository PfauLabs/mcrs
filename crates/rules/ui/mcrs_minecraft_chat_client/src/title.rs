#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleTimes {
    pub fade_in: i32,
    pub stay: i32,
    pub fade_out: i32,
}

impl Default for TitleTimes {
    fn default() -> Self {
        Self {
            fade_in: 10,
            stay: 70,
            fade_out: 20,
        }
    }
}

impl TitleTimes {
    const fn updated(self, sent: Self) -> Self {
        const fn pick(current: i32, sent: i32) -> i32 {
            if sent < 0 { current } else { sent }
        }
        Self {
            fade_in: pick(self.fade_in, sent.fade_in),
            stay: pick(self.stay, sent.stay),
            fade_out: pick(self.fade_out, sent.fade_out),
        }
    }

    fn total(self) -> u64 {
        ticks(self.fade_in) + ticks(self.stay) + ticks(self.fade_out)
    }
}

fn ticks(time: i32) -> u64 {
    u64::try_from(time).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownTitle<'a, M> {
    pub title: &'a M,
    pub subtitle: Option<&'a M>,
    pub opacity: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TitleShow<M> {
    title: Option<M>,
    subtitle: Option<M>,
    times: TitleTimes,
    ticks_left: u64,
}

impl<M> Default for TitleShow<M> {
    fn default() -> Self {
        Self {
            title: None,
            subtitle: None,
            times: TitleTimes::default(),
            ticks_left: 0,
        }
    }
}

impl<M> TitleShow<M> {
    pub fn set_title(&mut self, title: M) {
        self.title = Some(title);
        self.restart();
    }

    pub fn set_subtitle(&mut self, subtitle: M) {
        self.subtitle = Some(subtitle);
    }

    pub fn set_times(&mut self, sent: TitleTimes) {
        self.times = self.times.updated(sent);
        if self.ticks_left > 0 {
            self.restart();
        }
    }

    pub fn clear(&mut self) {
        self.title = None;
        self.subtitle = None;
        self.ticks_left = 0;
    }

    pub fn clear_and_reset_times(&mut self) {
        self.clear();
        self.times = TitleTimes::default();
    }

    pub fn advance(&mut self) {
        let Some(left) = self.ticks_left.checked_sub(1) else {
            return;
        };
        self.ticks_left = left;
        if left == 0 {
            self.title = None;
            self.subtitle = None;
        }
    }

    #[must_use]
    pub fn shown(&self, partial_tick: f32) -> Option<ShownTitle<'_, M>> {
        if self.ticks_left == 0 {
            return None;
        }
        Some(ShownTitle {
            title: self.title.as_ref()?,
            subtitle: self.subtitle.as_ref(),
            opacity: self.opacity(partial_tick),
        })
    }

    #[must_use]
    pub const fn ticks_left(&self) -> u64 {
        self.ticks_left
    }

    fn opacity(&self, partial_tick: f32) -> u8 {
        let fade_out = ticks(self.times.fade_out);
        let partial = f64::from(partial_tick);
        let opacity = if self.ticks_left > ticks(self.times.stay) + fade_out {
            let passed = self.times.total().saturating_sub(self.ticks_left);
            255.0 * (passed as f64 + partial) / f64::from(self.times.fade_in)
        } else if self.ticks_left <= fade_out {
            255.0 * (self.ticks_left as f64 - partial) / f64::from(self.times.fade_out)
        } else {
            255.0
        };
        opacity as u8
    }

    fn restart(&mut self) {
        self.ticks_left = self.times.total();
        if self.ticks_left == 0 {
            self.title = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    enum Step {
        Title,
        Subtitle,
        Times(i32, i32, i32),
        Ticks(u32),
    }

    #[derive(Debug, PartialEq)]
    struct Seen {
        ticks_left: u64,
        opacity: Option<u8>,
        title: Option<&'static str>,
        subtitle: Option<&'static str>,
    }

    fn seen(ticks_left: u64, opacity: Option<u8>, title: bool, subtitle: bool) -> Seen {
        Seen {
            ticks_left,
            opacity,
            title: title.then_some("title"),
            subtitle: subtitle.then_some("subtitle"),
        }
    }

    #[test]
    fn a_title_show_counts_its_ticks_and_fades() {
        use Step::{Subtitle, Ticks, Times, Title};

        let cases: [(&str, &[Step], Seen); 11] = [
            (
                "start values",
                &[Title, Subtitle],
                seen(100, Some(12), true, true),
            ),
            (
                "fade-in",
                &[Title, Ticks(5)],
                seen(95, Some(140), true, false),
            ),
            (
                "stay",
                &[Title, Ticks(50)],
                seen(50, Some(255), true, false),
            ),
            (
                "fade-out",
                &[Title, Ticks(90)],
                seen(10, Some(121), true, false),
            ),
            (
                "the end removes both texts",
                &[Title, Subtitle, Ticks(100)],
                seen(0, None, false, false),
            ),
            (
                "the sum 0 keeps the subtitle",
                &[Subtitle, Title, Times(0, 0, 0), Ticks(1)],
                seen(0, None, false, true),
            ),
            (
                "times without a show start no count",
                &[Subtitle, Times(1, 1, 1), Ticks(3)],
                seen(0, None, false, true),
            ),
            (
                "times in a show start it again",
                &[Title, Ticks(50), Times(10, 70, 20)],
                seen(100, Some(12), true, false),
            ),
            (
                "a negative time keeps its value",
                &[Times(-1, 5, -1), Title],
                seen(35, Some(12), true, false),
            ),
            (
                "a very large stay",
                &[Times(10, i32::MAX, 20), Title, Ticks(1000)],
                seen(2_147_482_677, Some(255), true, false),
            ),
            (
                "a sum above the range of the fields",
                &[Times(i32::MAX, i32::MAX, i32::MAX), Title],
                seen(6_442_450_941, Some(0), true, false),
            ),
        ];
        for (name, steps, expected) in cases {
            let mut show = TitleShow::default();
            for &step in steps {
                match step {
                    Title => show.set_title("title"),
                    Subtitle => show.set_subtitle("subtitle"),
                    Times(fade_in, stay, fade_out) => show.set_times(TitleTimes {
                        fade_in,
                        stay,
                        fade_out,
                    }),
                    Ticks(count) => (0..count).for_each(|_| show.advance()),
                }
            }
            let actual = Seen {
                ticks_left: show.ticks_left(),
                opacity: show.shown(0.5).map(|shown| shown.opacity),
                title: show.title,
                subtitle: show.subtitle,
            };
            assert_eq!(actual, expected, "{name}");
        }
    }
}
