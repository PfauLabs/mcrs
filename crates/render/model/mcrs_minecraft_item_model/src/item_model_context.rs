use crate::item_model_asset::{DisplayContext, HumanoidArm};
use mcrs_minecraft_model_file::model_file::DisplayContext as ModelDisplayContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ItemModelContext {
    pub display: DisplayContext,
    pub using_item: bool,
    pub use_ticks: u32,
    pub use_duration: u32,
    pub main_hand: HumanoidArm,
}

impl ItemModelContext {
    #[must_use]
    pub const fn new(display: DisplayContext) -> Self {
        Self {
            display,
            using_item: false,
            use_ticks: 0,
            use_duration: 0,
            main_hand: HumanoidArm::Right,
        }
    }

    #[must_use]
    pub const fn with_using(mut self, using_item: bool, use_ticks: u32, use_duration: u32) -> Self {
        self.using_item = using_item;
        self.use_ticks = use_ticks;
        self.use_duration = use_duration;
        self
    }

    #[must_use]
    pub const fn with_main_hand(mut self, main_hand: HumanoidArm) -> Self {
        self.main_hand = main_hand;
        self
    }
}

#[must_use]
pub const fn model_display_context(display: DisplayContext) -> Option<ModelDisplayContext> {
    match display {
        DisplayContext::None => None,
        DisplayContext::ThirdpersonLefthand => Some(ModelDisplayContext::ThirdPersonLeftHand),
        DisplayContext::ThirdpersonRighthand => Some(ModelDisplayContext::ThirdPersonRightHand),
        DisplayContext::FirstpersonLefthand => Some(ModelDisplayContext::FirstPersonLeftHand),
        DisplayContext::FirstpersonRighthand => Some(ModelDisplayContext::FirstPersonRightHand),
        DisplayContext::Head => Some(ModelDisplayContext::Head),
        DisplayContext::Gui => Some(ModelDisplayContext::Gui),
        DisplayContext::Ground => Some(ModelDisplayContext::Ground),
        DisplayContext::Fixed => Some(ModelDisplayContext::Fixed),
        DisplayContext::OnShelf => Some(ModelDisplayContext::OnShelf),
    }
}

#[must_use]
pub const fn is_left_hand_context(display: DisplayContext) -> bool {
    matches!(
        display,
        DisplayContext::FirstpersonLefthand | DisplayContext::ThirdpersonLefthand
    )
}
