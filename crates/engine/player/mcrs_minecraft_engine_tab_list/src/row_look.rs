use alloc::borrow::ToOwned;

use mcrs_minecraft_text::{IntoText, RawText, Text};

use crate::tab_look::TabLookPartsItem;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowLook {
    pub name: Option<RawText<'static>>,
    pub order: i32,
    pub ping: Option<i32>,
    pub frame: Option<TabFrame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabFrame {
    pub header: RawText<'static>,
    pub footer: RawText<'static>,
}

impl TabFrame {
    pub fn blank() -> Option<Self> {
        let blank = encoded(&Text::text(""))?;
        Some(Self {
            header: blank.clone(),
            footer: blank,
        })
    }
}

impl TabLookPartsItem<'_, '_> {
    #[must_use]
    pub fn row_look(&self, username: &str) -> RowLook {
        RowLook {
            name: self.display_name(username),
            order: self.order.map_or(0, |order| order.0),
            ping: self.ping.map(|ping| ping.0),
            frame: self.frame(),
        }
    }

    fn display_name(&self, username: &str) -> Option<RawText<'static>> {
        match (self.prefix, self.name) {
            (None, None) => None,
            (None, Some(name)) => encoded(&name.0),
            (Some(prefix), name) => {
                let name =
                    name.map_or_else(|| Text::text(username.to_owned()), |name| name.0.clone());
                encoded(&Text::text("").add_child(prefix.0.clone()).add_child(name))
            }
        }
    }

    fn frame(&self) -> Option<TabFrame> {
        if self.header.is_none() && self.footer.is_none() {
            return None;
        }
        let blank = Text::text("");
        Some(TabFrame {
            header: encoded(self.header.map_or(&blank, |header| &header.0))?,
            footer: encoded(self.footer.map_or(&blank, |footer| &footer.0))?,
        })
    }
}

fn encoded(text: &Text) -> Option<RawText<'static>> {
    RawText::from_text(text)
        .inspect_err(|error| tracing::warn!("a tab list text did not encode: {error:#}"))
        .ok()
}
