use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};

use crate::{ItemValue, Text};
use mcrs_minecraft_codec::validated;
use mcrs_minecraft_codec::{
    Bounded, CompactList, NonEmpty, Validate, default_true, is_default, is_true,
};
use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef, data_value};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_registries::{
    Named, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, registry_value,
};
use mcrs_minecraft_text::field_name;
type ClickEvent<M> = mcrs_minecraft_text::ClickEvent<ItemValue<M>>;
use mcrs_minecraft_item_component_key::dialog_action_type_keys::DialogActionType;
use serde::de::value::{MapDeserializer, StrDeserializer};
use serde::de::{self, Error as _, IntoDeserializer};
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

type ButtonWidth = Bounded<1, 1024, 150>;
type ControlWidth = Bounded<1, 1024, 200>;
type ItemSize = Bounded<1, 256, 16>;
type Columns = Bounded<1, { i32::MAX }, 2>;
type MaxLength = Bounded<1, { i32::MAX }, 32>;
type Positive = Bounded<1, { i32::MAX }, 1>;
type Height = Bounded<1, 512, 1>;

macro_rules! text_default {
    ($make:ident, $is:ident, $text:literal) => {
        fn $make() -> String {
            $text.to_owned()
        }

        fn $is(value: &String) -> bool {
            value == $text
        }
    };
}

text_default!(true_text, is_true_text, "true");
text_default!(false_text, is_false_text, "false");
text_default!(generic_value, is_generic_value, "options.generic_value");

fn is_variable_name(name: &str) -> bool {
    name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterAction {
    #[default]
    Close,
    None,
    WaitForResponse,
}

impl AfterAction {
    fn unpauses(self) -> bool {
        self != AfterAction::None
    }
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlainMessage<M: Refs = Resolved> {
    pub contents: Text<M>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ControlWidth,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Description<M: Refs = Resolved>(pub PlainMessage<M>);

impl<'de> Deserialize<'de> for Description<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[data_value]
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Message(PlainMessage<Named>),
            Contents(Text<Named>),
        }

        Ok(Description(match Repr::deserialize(d)? {
            Repr::Message(message) => message,
            Repr::Contents(contents) => PlainMessage {
                contents,
                width: ControlWidth::default(),
            },
        }))
    }
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemBody<M: Refs = Resolved> {
    pub item: ItemValue<M>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<Description<M>>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_decorations: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_tooltip: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ItemSize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: ItemSize,
}

#[registry_value]
#[data_value(registry = mcrs_minecraft_item_component_key::dialog_body_type_keys::DialogBodyType)]
#[derive(Debug, Clone, PartialEq)]
pub enum DialogBody<M: Refs = Resolved> {
    Item(ItemBody<M>),
    PlainMessage(PlainMessage<M>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct InputKey(String);

impl<'de> Deserialize<'de> for InputKey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let key = String::deserialize(d)?;
        if !is_variable_name(&key) {
            return Err(D::Error::custom(format_args!(
                "{key} is not a valid input name"
            )));
        }
        Ok(InputKey(key))
    }
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BooleanInput<M: Refs = Resolved> {
    pub key: InputKey,
    pub label: Text<M>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub initial: bool,
    #[serde(default = "true_text", skip_serializing_if = "is_true_text")]
    pub on_true: String,
    #[serde(default = "false_text", skip_serializing_if = "is_false_text")]
    pub on_false: String,
}

validated!(NumberRangeInput<Named>);

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct NumberRangeInput<M: Refs = Resolved> {
    pub key: InputKey,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ControlWidth,
    pub label: Text<M>,
    #[serde(default = "generic_value", skip_serializing_if = "is_generic_value")]
    pub label_format: String,
    pub start: f32,
    pub end: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<f32>,
    #[serde(
        default,
        deserialize_with = "positive_step",
        skip_serializing_if = "Option::is_none"
    )]
    pub step: Option<f32>,
}

fn positive_step<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    positive_float(d).map(Some)
}

pub(crate) fn positive_float<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let value = f32::deserialize(d)?;
    if value.total_cmp(&0.0).is_gt() && value.total_cmp(&f32::MAX).is_le() {
        Ok(value)
    } else {
        let value = mcrs_minecraft_snbt::java_float(value);
        Err(D::Error::custom(format_args!(
            "Value must be positive: {value}"
        )))
    }
}

impl<M: Refs> Validate for NumberRangeInput<M> {
    fn validate(&self) -> Result<(), String> {
        if let Some(initial) = self.initial {
            let low = self.start.min(self.end);
            let high = self.start.max(self.end);
            if !(low..=high).contains(&initial) {
                return Err(format!(
                    "Initial value {initial} is outside of range [{low}, {high}]"
                ));
            }
        }
        Ok(())
    }
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct OptionEntry<M: Refs = Resolved> {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<Text<M>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub initial: bool,
}

impl Serialize for OptionEntry<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        OptionEntry::serialize(self, s)
    }
}

impl<'de> Deserialize<'de> for OptionEntry<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(d)?;
        if let Some(id) = value.as_ref().as_str() {
            return Ok(OptionEntry {
                id: id.to_owned(),
                display: None,
                initial: false,
            });
        }
        if value.as_ref().kind() != DataKind::Map {
            return Err(D::Error::custom("expected an option id or an option"));
        }
        OptionEntry::deserialize(value.into_deserializer())
    }
}

validated!(SingleOptionInput<Named>);

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct SingleOptionInput<M: Refs = Resolved> {
    pub key: InputKey,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ControlWidth,
    pub options: NonEmpty<OptionEntry<M>>,
    pub label: Text<M>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub label_visible: bool,
}

impl<M: Refs> Validate for SingleOptionInput<M> {
    fn validate(&self) -> Result<(), String> {
        if self
            .options
            .0
            .iter()
            .filter(|option| option.initial)
            .count()
            > 1
        {
            return Err("Multiple initial values".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Multiline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lines: Option<Positive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Height>,
}

validated!(TextInput<Named>);

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct TextInput<M: Refs = Resolved> {
    pub key: InputKey,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ControlWidth,
    pub label: Text<M>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub label_visible: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub initial: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_length: MaxLength,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiline: Option<Multiline>,
}

impl<M: Refs> Validate for TextInput<M> {
    fn validate(&self) -> Result<(), String> {
        let length = self.initial.encode_utf16().count();
        if i64::try_from(length).is_ok_and(|length| length > i64::from(self.max_length.0)) {
            return Err("Default text length exceeds allowed size".into());
        }
        Ok(())
    }
}

#[registry_value]
#[data_value(registry = mcrs_minecraft_item_component_key::input_control_type_keys::InputControlType)]
#[derive(Debug, Clone, PartialEq)]
pub enum Input<M: Refs = Resolved> {
    Boolean(BooleanInput<M>),
    NumberRange(NumberRangeInput<M>),
    SingleOption(SingleOptionInput<M>),
    Text(TextInput<M>),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct CommandTemplate(String);

fn check_template(input: &str) -> Result<(), String> {
    let mut start = 0;
    let mut cursor = 0;
    while let Some(found) = input[cursor..].find('$').map(|at| at + cursor) {
        if input.as_bytes().get(found + 1) == Some(&b'(') {
            let Some(end) = input[found + 1..].find(')').map(|at| at + found + 1) else {
                return Err("Unterminated macro variable".into());
            };
            let name = &input[found + 2..end];
            if !is_variable_name(name) {
                return Err(format!("Invalid macro variable name '{name}'"));
            }
            start = end + 1;
            cursor = start;
        } else {
            cursor = found + 1;
        }
    }
    if start == 0 {
        return Err("No variables in macro".into());
    }
    Ok(())
}

impl<'de> Deserialize<'de> for CommandTemplate {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let template = String::deserialize(d)?;
        check_template(&template).map_err(|reason| {
            D::Error::custom(format_args!(
                "Failed to parse template {template}: {reason}"
            ))
        })?;
        Ok(CommandTemplate(template))
    }
}

#[data_value(registry = mcrs_minecraft_item_component_key::dialog_action_type_keys::DialogActionType, unsupported(OpenUrl, RunCommand, SuggestCommand, ShowDialog, ChangePage, CopyToClipboard, Custom))]
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicAction {
    #[data_value(DynamicRunCommand)]
    RunCommand { template: CommandTemplate },
    #[data_value(DynamicCustom)]
    Custom {
        id: ResourceLocationBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        additions: Option<NbtCompound>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action<M: Refs = Resolved> {
    Static(ClickEvent<M>),
    Dynamic(DynamicAction),
}

impl Resolve for Action {
    type Named = Action<Named>;

    fn resolve<C: Resolver>(named: Action<Named>, ctx: &C) -> Result<Self, ResolveError> {
        Ok(match named {
            Action::Static(event) => Action::Static(Resolve::resolve(event, ctx)?),
            Action::Dynamic(action) => Action::Dynamic(action),
        })
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Action<Named>, ResolveError> {
        Ok(match self {
            Action::Static(event) => Action::Static(event.name(names)?),
            Action::Dynamic(action) => Action::Dynamic(action.clone()),
        })
    }
}

impl Serialize for Action<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Action::Dynamic(action) => action.serialize(s),
            Action::Static(event) => {
                let mut written = to_nbt_compound(event).map_err(S::Error::custom)?;
                let (_, name) = written
                    .child_tags
                    .extract_if(.., |(key, _)| key == field_name::ACTION)
                    .next()
                    .ok_or_else(|| S::Error::custom("a click event writes no action"))?;
                let NbtTag::String(name) = name else {
                    return Err(S::Error::custom("a click event writes a non-string action"));
                };
                let mut child_tags = Vec::with_capacity(written.child_tags.len() + 1);
                child_tags.push((
                    field_name::TYPE.to_owned(),
                    NbtTag::String(format!("minecraft:{name}")),
                ));
                child_tags.append(&mut written.child_tags);
                written.child_tags = child_tags;
                written.serialize(s)
            }
        }
    }
}

fn click_fields<E: de::Error>(
    value: DataValueRef<'_>,
    action: Option<&str>,
) -> Result<DataValue, E> {
    let replaced =
        |key: &str| action.is_some() && (key == field_name::TYPE || key == field_name::ACTION);
    if let Some(NbtTag::Compound(compound)) = value.as_nbt() {
        let mut compound = compound.clone();
        compound.child_tags.retain(|(key, _)| !replaced(key));
        if let Some(action) = action {
            let action = NbtTag::String(action.to_owned());
            compound
                .child_tags
                .push((field_name::ACTION.to_owned(), action));
        }
        return Ok(DataValue::from(NbtTag::Compound(compound)));
    }
    let mut fields: Vec<(&str, DataValue)> = Vec::new();
    for (key, field) in value.entries().into_iter().flatten() {
        fields.retain(|(known, _)| *known != key);
        if field.kind() != DataKind::Null && !replaced(key) {
            fields.push((key, field.read()?));
        }
    }
    if let Some(action) = action {
        let action = DataValue::deserialize(StrDeserializer::<E>::new(action))?;
        fields.push((field_name::ACTION, action));
    }
    DataValue::deserialize(MapDeserializer::new(fields.into_iter()))
}

impl<'de> Deserialize<'de> for Action<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(d)?;
        let kind = value
            .as_ref()
            .get(field_name::TYPE)
            .ok_or_else(|| D::Error::missing_field(field_name::TYPE))?;
        let Some(kind) = kind.as_str() else {
            return Err(D::Error::custom("'type' is not a string"));
        };
        let entry = DialogActionType::deserialize(StrDeserializer::<D::Error>::new(kind))?;

        match entry {
            DialogActionType::DynamicRunCommand | DialogActionType::DynamicCustom => {
                return click_fields::<D::Error>(value.as_ref(), None)?
                    .read::<DynamicAction, D::Error>()
                    .map(Action::Dynamic);
            }
            DialogActionType::OpenUrl
            | DialogActionType::RunCommand
            | DialogActionType::SuggestCommand
            | DialogActionType::ShowDialog
            | DialogActionType::ChangePage
            | DialogActionType::CopyToClipboard
            | DialogActionType::Custom => {}
        }
        let kind = entry.location();
        click_fields::<D::Error>(value.as_ref(), Some(kind.path()))?
            .read::<ClickEvent<Named>, D::Error>()
            .map(Action::Static)
    }
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionButton<M: Refs = Resolved> {
    pub label: Text<M>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<Text<M>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ButtonWidth,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action<M>>,
}

fn ok_button<M: Refs>() -> ActionButton<M> {
    ActionButton {
        label: Text::translate("gui.ok", Vec::new()),
        tooltip: None,
        width: ButtonWidth::default(),
        action: None,
    }
}

fn is_ok_button<M: Refs>(button: &ActionButton<M>) -> bool {
    *button == ok_button()
}

macro_rules! dialog_type {
    ($name:ident { $($field:tt)* }) => {
        validated!($name<Named>);

        #[registry_value]
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(remote = "Self")]
        pub struct $name<M: Refs = Resolved> {
            pub title: Text<M>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub external_title: Option<Text<M>>,
            #[serde(default = "default_true", skip_serializing_if = "is_true")]
            pub can_close_with_escape: bool,
            #[serde(default = "default_true", skip_serializing_if = "is_true")]
            pub pause: bool,
            #[serde(default, skip_serializing_if = "is_default")]
            pub after_action: AfterAction,
            #[serde(default, skip_serializing_if = "is_default")]
            pub body: CompactList<DialogBody<M>>,
            #[serde(default, skip_serializing_if = "Vec::is_empty")]
            pub inputs: Vec<Input<M>>,
            $($field)*
        }

        impl<M: Refs> Validate for $name<M> {
            fn validate(&self) -> Result<(), String> {
                if self.pause && !self.after_action.unpauses() {
                    return Err(
                        "Dialogs that pause the game must use after_action values that unpause it after user action!"
                            .into(),
                    );
                }
                Ok(())
            }
        }
    };
}

dialog_type!(Notice {
    #[serde(default = "ok_button", skip_serializing_if = "is_ok_button")]
    pub action: ActionButton<M>,
});

dialog_type!(Confirmation {
    pub yes: ActionButton<M>,
    pub no: ActionButton<M>,
});

dialog_type!(MultiAction {
    pub actions: NonEmpty<ActionButton<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<M>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub columns: Columns,
});

dialog_type!(ServerLinks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<M>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub columns: Columns,
    #[serde(default, skip_serializing_if = "is_default")]
    pub button_width: ButtonWidth,
});

dialog_type!(DialogList {
    pub dialogs: M::Set<mcrs_minecraft_item_component_key::registry_keys::Dialog>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<M>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub columns: Columns,
    #[serde(default, skip_serializing_if = "is_default")]
    pub button_width: ButtonWidth,
});

#[registry_value]
#[data_value(registry = mcrs_minecraft_item_component_key::dialog_type_keys::DialogType)]
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog<M: Refs = Resolved> {
    Notice(Notice<M>),
    Confirmation(Confirmation<M>),
    MultiAction(MultiAction<M>),
    ServerLinks(ServerLinks<M>),
    DialogList(DialogList<M>),
}

impl RegistryValue for Dialog {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::Dialog;
}

pub type DialogRef<M = Resolved> = mcrs_minecraft_registries::Ref<
    M,
    mcrs_minecraft_item_component_key::registry_keys::Dialog,
    Dialog<M>,
>;

impl<M: Refs> mcrs_minecraft_text::TextTypes for ItemValue<M> {
    type EntityKey = M::Id<mcrs_minecraft_entity_type_key::entity_type_keys::EntityType>;
    type Dialog = DialogRef<M>;
}
