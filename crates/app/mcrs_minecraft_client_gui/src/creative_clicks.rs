use crate::creative_grid::CreativeGrid;
use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

#[derive(SystemParam)]
pub(crate) struct CreativeClicks<'w> {
    screen: Option<Res<'w, CreativeScreenState>>,
    content: Option<Res<'w, CreativeTabContent>>,
}

impl CreativeClicks<'_> {
    pub(crate) fn grid(&self) -> Option<CreativeGrid<'_>> {
        Some(CreativeGrid {
            state: self.screen.as_deref()?,
            content: self.content.as_deref()?,
        })
    }
}
