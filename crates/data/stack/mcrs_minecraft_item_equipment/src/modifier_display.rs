use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::tape::TextTape;
use serde::Serialize;
use serde::Serializer;
use serde::ser::SerializeMap;

const OVERRIDE_TEXT: u8 = 0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ModifierDisplay<'a> {
    #[default]
    Default,
    Hidden,
    Override(TextTape<'a>),
}

impl<'a> ModifierDisplay<'a> {
    pub(crate) fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Case { index, value }) = ValueView::of(value) else {
            return None;
        };
        match index {
            0 => Some(Self::Default),
            1 => Some(Self::Hidden),
            2 => {
                let Ok(ValueView::Record(record)) = ValueView::of(value) else {
                    return None;
                };
                match ValueView::of(record.field(OVERRIDE_TEXT).ok()?) {
                    Ok(ValueView::Leaf(Leaf::Text(text))) => Some(Self::Override(text)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

impl Serialize for ModifierDisplay<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Default => map.serialize_entry("type", "default")?,
            Self::Hidden => map.serialize_entry("type", "hidden")?,
            Self::Override(text) => {
                map.serialize_entry("type", "override")?;
                map.serialize_entry("value", text)?;
            }
        }
        map.end()
    }
}
