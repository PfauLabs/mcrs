use bevy::prelude::*;
use mcrs_minecraft_chat_client::overlay_alpha;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;

#[derive(Resource, Clone, Debug, Default)]
pub struct Overlay {
    entry: Option<(Text<Named>, u64)>,
}

impl Overlay {
    pub fn set(&mut self, message: Text<Named>, now: u64) {
        self.entry = Some((message, now));
    }

    #[must_use]
    pub fn fades_between(&self, earlier: u64, later: u64) -> bool {
        let alpha = |at: u64| self.shown(at).map(|(_, alpha)| alpha);
        alpha(earlier) != alpha(later)
    }

    #[must_use]
    pub fn shown(&self, now: u64) -> Option<(&Text<Named>, u8)> {
        let (message, set_at) = self.entry.as_ref()?;
        Some((message, overlay_alpha(now.saturating_sub(*set_at))?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_shows_for_three_seconds_and_fades_in_the_last() {
        let text = Text::plain("a");
        let mut overlay = Overlay::default();
        overlay.set(text.clone(), 5);
        assert_eq!(overlay.shown(45), Some((&text, 255)));
        assert_eq!(overlay.shown(55), Some((&text, 127)));
        assert_eq!(overlay.shown(65), None);
    }
}
