use libm::floor;

use crate::key_modifiers::KeyModifiers;
use crate::saturate;
use crate::widget_id::WidgetId;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_gui_geometry::SLIDER_HANDLE_WIDTH;

const LAST_POSITION: f64 = 0.999_99_f32 as f64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slider {
    position: f64,
    scale: Scale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scale {
    Continuous,
    Range { min: i32, max: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderStep {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderInput {
    Pointer { x: f64 },
    Step(SliderStep),
    Release,
}

impl Slider {
    fn position_at(bounds: GuiRect, x: f64) -> f64 {
        let half_handle = f64::from(SLIDER_HANDLE_WIDTH / 2);
        (x - (f64::from(bounds.x) + half_handle)) / travel(bounds)
    }

    #[must_use]
    pub fn continuous(position: f64) -> Self {
        Self::at(Scale::Continuous, position)
    }

    #[must_use]
    pub fn range(min: i32, max: i32, value: i32) -> Option<Self> {
        if min >= max {
            return None;
        }
        let scale = Scale::Range { min, max };
        Some(Self::at(scale, scale.position_of(f64::from(value))))
    }

    #[must_use]
    pub const fn position(&self) -> f64 {
        self.position
    }

    #[must_use]
    pub fn value(&self) -> Option<i32> {
        match self.scale {
            Scale::Range { .. } => Some(self.option_value() as i32),
            Scale::Continuous => None,
        }
    }

    pub fn handle(&self, bounds: GuiRect) -> GuiRect {
        let travel = i64::from(bounds.width) - i64::from(SLIDER_HANDLE_WIDTH);
        let offset = (self.position * travel as f64) as i64;
        GuiRect::new(
            saturate::saturate(i64::from(bounds.x) + offset),
            bounds.y,
            SLIDER_HANDLE_WIDTH,
            bounds.height,
        )
    }

    fn move_to(&mut self, widget: WidgetId, position: f64) -> Option<WidgetEvent> {
        let position = clamp_unit(position);
        if position == self.position {
            return None;
        }
        self.position = position;
        Some(WidgetEvent::ValueChanged { widget })
    }

    fn step(&mut self, widget: WidgetId, step: SliderStep, bounds: GuiRect) -> Option<WidgetEvent> {
        let sign = match step {
            SliderStep::Down => -1.0,
            SliderStep::Up => 1.0,
        };
        let target = match self.scale {
            Scale::Continuous => self.position + sign / travel(bounds),
            Scale::Range { .. } => self.scale.position_of(self.option_value() + sign),
        };
        self.move_to(widget, target)
    }

    pub fn apply(
        &mut self,
        widget: WidgetId,
        bounds: GuiRect,
        input: SliderInput,
    ) -> Option<WidgetEvent> {
        match input {
            SliderInput::Pointer { x } => self.move_to(widget, Self::position_at(bounds, x)),
            SliderInput::Step(step) => self.step(widget, step, bounds),
            SliderInput::Release => {
                self.snap();
                None
            }
        }
    }

    pub fn adopt(&mut self, built: &Self) {
        if self.scale == built.scale {
            self.position = built.position;
        }
    }

    fn snap(&mut self) {
        self.position = clamp_unit(self.scale.position_of(self.option_value()));
    }

    fn at(scale: Scale, position: f64) -> Self {
        Self {
            position: clamp_unit(position),
            scale,
        }
    }

    fn option_value(&self) -> f64 {
        let unit = if self.position >= 1.0 {
            LAST_POSITION
        } else {
            self.position
        };
        match self.scale {
            Scale::Continuous => self.position,
            Scale::Range { min, max } => {
                floor(f64::from(min) + unit * (f64::from(max) + 1.0 - f64::from(min)))
            }
        }
    }
}

impl Scale {
    fn position_of(self, value: f64) -> f64 {
        match self {
            Self::Continuous => value,
            Self::Range { min, max } => {
                let (min, max) = (f64::from(min), f64::from(max));
                if value == min {
                    0.0
                } else if value == max {
                    1.0
                } else {
                    (value + 0.5 - min) / (max + 1.0 - min)
                }
            }
        }
    }
}

fn travel(bounds: GuiRect) -> f64 {
    f64::from(bounds.width) - f64::from(SLIDER_HANDLE_WIDTH)
}

fn clamp_unit(position: f64) -> f64 {
    if position < 0.0 {
        0.0
    } else {
        position.min(1.0)
    }
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetEvent {
    Activated {
        widget: WidgetId,
        modifiers: KeyModifiers,
    },
    ValueChanged {
        widget: WidgetId,
    },
    FocusChanged {
        focused: Option<WidgetId>,
    },
    SelectionChanged {
        widget: WidgetId,
        row: Option<usize>,
    },
    RowActivated {
        widget: WidgetId,
        row: usize,
    },
    TabChanged {
        widget: WidgetId,
        tab: usize,
    },
}
