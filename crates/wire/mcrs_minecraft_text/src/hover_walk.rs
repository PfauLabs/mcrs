use crate::{HoverEvent, Text, TextContent, TextTypes, TranslateArg};

impl<I: TextTypes> Text<I> {
    pub fn try_for_each_hover<E>(
        &self,
        visit: &mut impl FnMut(&HoverEvent<I>) -> Result<(), E>,
    ) -> Result<(), E> {
        if let Some(hover) = &self.style.hover_event {
            visit(hover)?;
            match hover {
                HoverEvent::ShowText { value } => value.try_for_each_hover(visit)?,
                HoverEvent::ShowEntity {
                    name: Some(name), ..
                } => name.try_for_each_hover(visit)?,
                HoverEvent::ShowEntity { name: None, .. } | HoverEvent::ShowItem(_) => {}
            }
        }
        match &self.content {
            TextContent::Translate { with, .. } => {
                for arg in with {
                    if let TranslateArg::Text(text) = arg {
                        text.try_for_each_hover(visit)?;
                    }
                }
            }
            TextContent::EntityNames {
                separator: Some(text),
                ..
            }
            | TextContent::Nbt {
                separator: Some(text),
                ..
            }
            | TextContent::Object {
                fallback: Some(text),
                ..
            } => text.try_for_each_hover(visit)?,
            TextContent::Text { .. }
            | TextContent::Keybind { .. }
            | TextContent::ScoreboardValue { .. }
            | TextContent::EntityNames {
                separator: None, ..
            }
            | TextContent::Nbt {
                separator: None, ..
            }
            | TextContent::Object { fallback: None, .. } => {}
        }
        self.extra
            .iter()
            .try_for_each(|text| text.try_for_each_hover(visit))
    }
}
