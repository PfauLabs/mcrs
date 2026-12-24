use mcrs_minecraft_tab_list::TextId;
use mcrs_minecraft_text::RawText;

#[derive(Debug, Default)]
pub(crate) struct TabTexts {
    texts: Vec<(TextId, RawText<'static>)>,
    last: u64,
}

impl TabTexts {
    pub(crate) fn get(&self, id: TextId) -> Option<&RawText<'static>> {
        let at = self
            .texts
            .binary_search_by_key(&id.0, |(id, _)| id.0)
            .ok()?;
        self.texts.get(at).map(|(_, text)| text)
    }

    pub(crate) fn replace(
        &mut self,
        held: Option<TextId>,
        text: Option<&RawText<'static>>,
    ) -> Option<TextId> {
        if text == held.and_then(|held| self.get(held)) {
            return held;
        }
        if let Some(held) = held {
            self.texts.retain(|(id, _)| *id != held);
        }
        let text = text?.clone();
        self.last += 1;
        let id = TextId(self.last);
        self.texts.push((id, text));
        Some(id)
    }
}
