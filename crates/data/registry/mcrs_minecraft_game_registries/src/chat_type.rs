use mcrs_minecraft_item::ItemValue;
use mcrs_minecraft_registries::{Refs, Registries, Resolved, registry_value};
use mcrs_minecraft_text::{Text, TextTypes};
use serde::{Deserialize, Serialize};

pub type Style<M = Resolved> = mcrs_minecraft_text::Style<ItemValue<M>>;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatType<M: Refs = Resolved> {
    pub chat: ChatDecoration<M>,
    pub narration: ChatDecoration<M>,
}

impl mcrs_minecraft_resource::RegistryValue for ChatType {
    type Registry = crate::registry_keys::ChatType;
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatDecoration<M: Refs = Resolved> {
    pub translation_key: String,
    pub parameters: Vec<ChatParameter>,
    #[serde(default, skip_serializing_if = "Style::is_empty")]
    pub style: Style<M>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatParameter {
    Sender,
    Target,
    Content,
}

impl<M: Refs> ChatDecoration<M> {
    fn decorate<I: TextTypes>(
        &self,
        sender: &Text<I>,
        target: Option<&Text<I>>,
        content: Text<I>,
    ) -> Text<I> {
        let arguments = self
            .parameters
            .iter()
            .map(|parameter| match parameter {
                ChatParameter::Sender => sender.clone(),
                ChatParameter::Target => target.cloned().unwrap_or_default(),
                ChatParameter::Content => content.clone(),
            })
            .collect::<Vec<_>>();
        let mut text = Text::translate(self.translation_key.clone(), arguments);
        text.style = self.style.formatting();
        text
    }
}

pub fn decorate<I: TextTypes>(
    registries: Option<&Registries>,
    chat_type: u32,
    sender: &Text<I>,
    target: Option<&Text<I>>,
    content: Text<I>,
) -> Text<I> {
    let chat_type = registries
        .and_then(|registries| registries.registry::<ChatType>())
        .and_then(|registry| registry.values().get(chat_type as usize));
    match chat_type {
        Some(chat_type) => chat_type.chat.decorate(sender, target, content),
        None => content,
    }
}
