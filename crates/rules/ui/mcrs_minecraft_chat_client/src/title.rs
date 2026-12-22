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
    const fn updated(self, _sent: Self) -> Self {
        self
    }

    const fn total(self) -> u64 {
        0
    }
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
        self.restart();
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

    pub fn advance(&mut self) {}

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

    const fn opacity(&self, _partial_tick: f32) -> u8 {
        0
    }

    fn restart(&mut self) {
        self.ticks_left = self.times.total();
    }
}
