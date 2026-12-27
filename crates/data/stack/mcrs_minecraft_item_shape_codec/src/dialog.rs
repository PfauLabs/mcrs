use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_codec::{
    Bounded, CompactList, NonEmpty, Validate, cut_bounded, default_true, is_default, is_true,
};
use mcrs_minecraft_data_value::{DataKind, DataValue, Held, ReadHeld, data_value, read_held};
use mcrs_minecraft_item_component_key::dialog_action_type_keys::DialogActionType;
use mcrs_minecraft_item_component_key::registry_keys;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_text::{ClickEvent, ItemHover, Text, TextSerde, field_name};
use serde::de::Error as _;
use serde::de::SeqAccess;
use serde::de::value::{MapDeserializer, StrDeserializer};
use serde::ser::{Error as _, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

pub enum DialogPart<'a, I: TextSerde> {
    Text(&'a Text<I>),
    Item(&'a I),
    Click(&'a ClickEvent<I>),
    Dialog(&'a I::Dialog),
    Tag(&'a TagKeyBuf<registry_keys::Dialog>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DialogSet<I: TextSerde = ItemHover> {
    Tag(TagKeyBuf<registry_keys::Dialog>),
    List(Box<[I::Dialog]>),
}

impl<I: TextSerde> Serialize for DialogSet<I> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            DialogSet::Tag(tag) => serializer.collect_str(&format_args!("#{}", tag.as_str())),
            DialogSet::List(dialogs) => match &**dialogs {
                [dialog] => dialog.serialize(serializer),
                dialogs => {
                    let mut seq = serializer.serialize_seq(Some(dialogs.len()))?;
                    for dialog in dialogs {
                        seq.serialize_element(dialog)?;
                    }
                    seq.end()
                }
            },
        }
    }
}

impl<'de, I: TextSerde> Deserialize<'de> for DialogSet<I> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, I: TextSerde> ReadHeld<'de> for DialogSet<I> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        let one = |dialog| DialogSet::List(Box::new([dialog]));
        match held.kind() {
            DataKind::Map => held.read().map(one),
            DataKind::String => {
                let text = held.read::<String>()?;
                match text.strip_prefix('#') {
                    Some(tag) => ResourceLocationBuf::read(tag)
                        .map(|tag| DialogSet::Tag(TagKeyBuf::from_location(tag)))
                        .map_err(A::Error::custom),
                    None => I::Dialog::deserialize(StrDeserializer::new(&text)).map(one),
                }
            }
            _ => held.read().map(DialogSet::List),
        }
    }
}

type ButtonWidth = Bounded<1, 1024, 150>;
type ControlWidth = Bounded<1, 1024, 200>;
type ItemSize = Bounded<1, 256, 16>;
type Columns = Bounded<1, { i32::MAX }, 2>;
type MaxLength = Bounded<1, { i32::MAX }, 32>;
type Positive = Bounded<1, { i32::MAX }, 1>;
type Height = Bounded<1, 512, 1>;

macro_rules! validated_part {
    ($name:ident) => {
        impl<'de, I: TextSerde> Deserialize<'de> for $name<I> {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = <$name<I>>::deserialize(deserializer)?;
                value.validate().map_err(D::Error::custom)?;
                Ok(value)
            }
        }

        impl<I: TextSerde> Serialize for $name<I> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                <$name<I>>::serialize(self, serializer)
            }
        }
    };
}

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

fn some_cut_bounded<
    'de,
    D: Deserializer<'de>,
    const MIN: i32,
    const MAX: i32,
    const DEFAULT: i32,
>(
    d: D,
) -> Result<Option<Bounded<MIN, MAX, DEFAULT>>, D::Error> {
    cut_bounded(d).map(Some)
}

fn is_letter_or_digit(c: char) -> bool {
    matches!(
        c.general_category(),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::DecimalNumber
    )
}

fn is_variable_name(name: &str) -> bool {
    name.chars()
        .all(|c| c == '_' || (c.len_utf16() == 1 && is_letter_or_digit(c)))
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct PlainMessage<I: TextSerde = ItemHover> {
    pub contents: Text<I>,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ControlWidth,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct Description<I: TextSerde = ItemHover>(pub PlainMessage<I>);

impl<'de, I: TextSerde> Deserialize<'de> for Description<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[data_value]
        #[derive(Deserialize)]
        #[serde(untagged, bound(deserialize = "I: TextSerde"))]
        enum Repr<I: TextSerde> {
            Message(PlainMessage<I>),
            Contents(Text<I>),
        }

        Ok(Description(match Repr::<I>::deserialize(d)? {
            Repr::Message(message) => message,
            Repr::Contents(contents) => PlainMessage {
                contents,
                width: ControlWidth::default(),
            },
        }))
    }
}

fn item_template<'de, I: TextSerde, D: Deserializer<'de>>(d: D) -> Result<I, D::Error> {
    let value = DataValue::deserialize(d)?;
    if let Some(id) = value.as_ref().as_str() {
        let map = MapDeserializer::<_, serde::de::value::Error>::new(core::iter::once(("id", id)));
        return I::deserialize(map).map_err(D::Error::custom);
    }
    I::deserialize(value.as_ref().into_deserializer()).map_err(D::Error::custom)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct ItemBody<I: TextSerde = ItemHover> {
    #[serde(deserialize_with = "item_template")]
    pub item: I,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<Description<I>>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_decorations: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_tooltip: bool,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ItemSize,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub height: ItemSize,
}

#[data_value(registry = mcrs_minecraft_item_component_key::dialog_body_type_keys::DialogBodyType)]
#[derive(Debug, Clone, PartialEq)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub enum DialogBody<I: TextSerde = ItemHover> {
    Item(ItemBody<I>),
    PlainMessage(PlainMessage<I>),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct BooleanInput<I: TextSerde = ItemHover> {
    pub key: InputKey,
    pub label: Text<I>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub initial: bool,
    #[serde(default = "true_text", skip_serializing_if = "is_true_text")]
    pub on_true: String,
    #[serde(default = "false_text", skip_serializing_if = "is_false_text")]
    pub on_false: String,
}

validated_part!(NumberRangeInput);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct NumberRangeInput<I: TextSerde = ItemHover> {
    pub key: InputKey,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ControlWidth,
    pub label: Text<I>,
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

fn positive_float<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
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

impl<I: TextSerde> Validate for NumberRangeInput<I> {
    fn validate(&self) -> Result<(), String> {
        let values = [Some(self.start), Some(self.end), self.initial];
        if let Some(value) = values
            .into_iter()
            .flatten()
            .find(|value| !value.is_finite())
        {
            let value = mcrs_minecraft_snbt::java_float(value);
            return Err(format!("Value must be finite: {value}"));
        }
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct OptionEntry<I: TextSerde = ItemHover> {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<Text<I>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub initial: bool,
}

impl<I: TextSerde> Serialize for OptionEntry<I> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        OptionEntry::serialize(self, s)
    }
}

impl<'de, I: TextSerde> Deserialize<'de> for OptionEntry<I> {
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
        OptionEntry::deserialize(value.as_ref().into_deserializer()).map_err(D::Error::custom)
    }
}

validated_part!(SingleOptionInput);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct SingleOptionInput<I: TextSerde = ItemHover> {
    pub key: InputKey,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ControlWidth,
    pub options: NonEmpty<OptionEntry<I>>,
    pub label: Text<I>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub label_visible: bool,
}

impl<I: TextSerde> Validate for SingleOptionInput<I> {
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some_cut_bounded"
    )]
    pub max_lines: Option<Positive>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some_cut_bounded"
    )]
    pub height: Option<Height>,
}

validated_part!(TextInput);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct TextInput<I: TextSerde = ItemHover> {
    pub key: InputKey,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ControlWidth,
    pub label: Text<I>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub label_visible: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub initial: String,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub max_length: MaxLength,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiline: Option<Multiline>,
}

impl<I: TextSerde> Validate for TextInput<I> {
    fn validate(&self) -> Result<(), String> {
        let length = self.initial.encode_utf16().count();
        if i64::try_from(length).is_ok_and(|length| length > i64::from(self.max_length.0)) {
            return Err("Default text length exceeds allowed size".into());
        }
        Ok(())
    }
}

#[data_value(registry = mcrs_minecraft_item_component_key::input_control_type_keys::InputControlType)]
#[derive(Debug, Clone, PartialEq)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub enum Input<I: TextSerde = ItemHover> {
    Boolean(BooleanInput<I>),
    NumberRange(NumberRangeInput<I>),
    SingleOption(SingleOptionInput<I>),
    Text(TextInput<I>),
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
pub enum Action<I: TextSerde = ItemHover> {
    Static(ClickEvent<I>),
    Dynamic(DynamicAction),
}

impl<I: TextSerde> Serialize for Action<I> {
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

impl<'de, I: TextSerde> Deserialize<'de> for Action<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut value = DataValue::deserialize(d)?;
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
                value.insert(field_name::TYPE, entry.as_static_str());
                return value.read().map(Action::Dynamic);
            }
            DialogActionType::OpenUrl
            | DialogActionType::RunCommand
            | DialogActionType::SuggestCommand
            | DialogActionType::ShowDialog
            | DialogActionType::ChangePage
            | DialogActionType::CopyToClipboard
            | DialogActionType::Custom => {}
        }
        value.insert(field_name::ACTION, entry.location().path());
        value.read().map(Action::Static)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct ActionButton<I: TextSerde = ItemHover> {
    pub label: Text<I>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<Text<I>>,
    #[serde(
        default,
        skip_serializing_if = "is_default",
        deserialize_with = "cut_bounded"
    )]
    pub width: ButtonWidth,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action<I>>,
}

fn ok_button<I: TextSerde>() -> ActionButton<I> {
    ActionButton {
        label: Text::translate("gui.ok", Vec::new()),
        tooltip: None,
        width: ButtonWidth::default(),
        action: None,
    }
}

fn is_ok_button<I: TextSerde>(button: &ActionButton<I>) -> bool {
    *button == ok_button()
}

macro_rules! dialog_type {
    ($name:ident { $($field:tt)* }) => {
        validated_part!($name);

                #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(remote = "Self")]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
        pub struct $name<I: TextSerde = ItemHover> {
            pub title: Text<I>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub external_title: Option<Text<I>>,
            #[serde(default = "default_true", skip_serializing_if = "is_true")]
            pub can_close_with_escape: bool,
            #[serde(default = "default_true", skip_serializing_if = "is_true")]
            pub pause: bool,
            #[serde(default, skip_serializing_if = "is_default")]
            pub after_action: AfterAction,
            #[serde(default, skip_serializing_if = "is_default")]
            pub body: CompactList<DialogBody<I>>,
            #[serde(default, skip_serializing_if = "Vec::is_empty")]
            pub inputs: Vec<Input<I>>,
            $($field)*
        }

        impl<I: TextSerde> Validate for $name<I> {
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
    pub action: ActionButton<I>,
});

dialog_type!(Confirmation {
    pub yes: ActionButton<I>,
    pub no: ActionButton<I>,
});

dialog_type!(MultiAction {
    pub actions: NonEmpty<ActionButton<I>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<I>>,
    #[serde(default, skip_serializing_if = "is_default", deserialize_with = "cut_bounded")]
    pub columns: Columns,
});

dialog_type!(ServerLinks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<I>>,
    #[serde(default, skip_serializing_if = "is_default", deserialize_with = "cut_bounded")]
    pub columns: Columns,
    #[serde(default, skip_serializing_if = "is_default", deserialize_with = "cut_bounded")]
    pub button_width: ButtonWidth,
});

dialog_type!(DialogList {
    pub dialogs: DialogSet<I>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_action: Option<ActionButton<I>>,
    #[serde(default, skip_serializing_if = "is_default", deserialize_with = "cut_bounded")]
    pub columns: Columns,
    #[serde(default, skip_serializing_if = "is_default", deserialize_with = "cut_bounded")]
    pub button_width: ButtonWidth,
});

#[data_value(registry = mcrs_minecraft_item_component_key::dialog_type_keys::DialogType)]
#[derive(Debug, Clone, PartialEq)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub enum Dialog<I: TextSerde = ItemHover> {
    Notice(Notice<I>),
    Confirmation(Confirmation<I>),
    MultiAction(MultiAction<I>),
    ServerLinks(ServerLinks<I>),
    DialogList(DialogList<I>),
}

impl<I: TextSerde> Dialog<I> {
    pub fn try_for_each_part<E>(
        &self,
        visit: &mut impl FnMut(DialogPart<'_, I>) -> Result<(), E>,
    ) -> Result<(), E> {
        match self {
            Dialog::Notice(dialog) => {
                walk_header(
                    &dialog.title,
                    &dialog.external_title,
                    &dialog.body,
                    &dialog.inputs,
                    visit,
                )?;
                dialog.action.walk(visit)
            }
            Dialog::Confirmation(dialog) => {
                walk_header(
                    &dialog.title,
                    &dialog.external_title,
                    &dialog.body,
                    &dialog.inputs,
                    visit,
                )?;
                dialog.yes.walk(visit)?;
                dialog.no.walk(visit)
            }
            Dialog::MultiAction(dialog) => {
                walk_header(
                    &dialog.title,
                    &dialog.external_title,
                    &dialog.body,
                    &dialog.inputs,
                    visit,
                )?;
                dialog
                    .actions
                    .0
                    .iter()
                    .chain(&dialog.exit_action)
                    .try_for_each(|button| button.walk(visit))
            }
            Dialog::ServerLinks(dialog) => {
                walk_header(
                    &dialog.title,
                    &dialog.external_title,
                    &dialog.body,
                    &dialog.inputs,
                    visit,
                )?;
                dialog
                    .exit_action
                    .iter()
                    .try_for_each(|button| button.walk(visit))
            }
            Dialog::DialogList(dialog) => {
                walk_header(
                    &dialog.title,
                    &dialog.external_title,
                    &dialog.body,
                    &dialog.inputs,
                    visit,
                )?;
                match &dialog.dialogs {
                    DialogSet::Tag(tag) => visit(DialogPart::Tag(tag))?,
                    DialogSet::List(dialogs) => {
                        for dialog in dialogs {
                            visit(DialogPart::Dialog(dialog))?;
                        }
                    }
                }
                dialog
                    .exit_action
                    .iter()
                    .try_for_each(|button| button.walk(visit))
            }
        }
    }
}

fn walk_header<I: TextSerde, E>(
    title: &Text<I>,
    external_title: &Option<Text<I>>,
    body: &CompactList<DialogBody<I>>,
    inputs: &[Input<I>],
    visit: &mut impl FnMut(DialogPart<'_, I>) -> Result<(), E>,
) -> Result<(), E> {
    visit(DialogPart::Text(title))?;
    if let Some(title) = external_title {
        visit(DialogPart::Text(title))?;
    }
    for element in &body.0 {
        match element {
            DialogBody::Item(body) => {
                visit(DialogPart::Item(&body.item))?;
                if let Some(description) = &body.description {
                    visit(DialogPart::Text(&description.0.contents))?;
                }
            }
            DialogBody::PlainMessage(message) => visit(DialogPart::Text(&message.contents))?,
        }
    }
    for input in inputs {
        match input {
            Input::Boolean(input) => visit(DialogPart::Text(&input.label))?,
            Input::NumberRange(input) => visit(DialogPart::Text(&input.label))?,
            Input::SingleOption(input) => {
                visit(DialogPart::Text(&input.label))?;
                for display in input
                    .options
                    .0
                    .iter()
                    .filter_map(|option| option.display.as_ref())
                {
                    visit(DialogPart::Text(display))?;
                }
            }
            Input::Text(input) => visit(DialogPart::Text(&input.label))?,
        }
    }
    Ok(())
}

impl<I: TextSerde> ActionButton<I> {
    fn walk<E>(&self, visit: &mut impl FnMut(DialogPart<'_, I>) -> Result<(), E>) -> Result<(), E> {
        visit(DialogPart::Text(&self.label))?;
        if let Some(tooltip) = &self.tooltip {
            visit(DialogPart::Text(tooltip))?;
        }
        match &self.action {
            Some(Action::Static(event)) => visit(DialogPart::Click(event)),
            Some(Action::Dynamic(_)) | None => Ok(()),
        }
    }
}
