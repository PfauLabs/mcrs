use crate::criteria::{Criteria, KINDS, Target};
use crate::error::SelectorError;
use crate::list_option::ListOption;
use crate::options::{read_options, visit_options};
use crate::state::{Next, SelectorResult, State, error, rewind};
use mcrs_command_reader::{Reader, StringArgument, StringValue};
use mcrs_command_syntax::SyntaxError;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub struct Selector<'a> {
    target: Target<'a>,
    criteria: Criteria,
    input: &'a str,
    options: Option<usize>,
}

impl<'a> Selector<'a> {
    pub fn read(
        reader: &mut Reader<'a>,
        state: &mut State<'a>,
    ) -> Result<Self, SyntaxError<SelectorError>> {
        let input = reader.input();
        read_selector(reader, state)?;
        Ok(Selector {
            target: state.target,
            criteria: state.criteria,
            input,
            options: state.options,
        })
    }

    #[must_use]
    pub fn target(&self) -> Target<'a> {
        self.target
    }

    #[must_use]
    pub fn criteria(&self) -> &Criteria {
        &self.criteria
    }

    #[must_use]
    pub fn includes_entities(&self) -> bool {
        self.criteria.includes_entities
    }

    pub fn list_options(&self, mut each: impl FnMut(ListOption<'a>)) {
        let Some(at) = self.options else {
            return;
        };
        let mut reader = Reader::at(self.input, at);
        visit_options(&mut reader, &mut State::default(), &mut each);
    }
}

const MAX_NAME_BYTES: usize = 16;

enum UuidForm {
    NotUuid,
    Malformed,
    Valid(Uuid),
}

const UUID_LENGTH: usize = 36;

fn parse_uuid(text: &str) -> UuidForm {
    if text.matches('-').count() != 4 {
        return UuidForm::NotUuid;
    }
    match Uuid::try_parse(text) {
        Ok(uuid) if text.len() == UUID_LENGTH => UuidForm::Valid(uuid),
        _ => UuidForm::Malformed,
    }
}

fn uuid_form(value: &StringValue<'_>) -> UuidForm {
    if let Some(text) = value.as_unescaped() {
        return parse_uuid(text);
    }
    if value.chars().filter(|&c| c == '-').count() != 4 {
        return UuidForm::NotUuid;
    }
    UuidForm::Malformed
}

fn read_selector<'a>(reader: &mut Reader<'a>, state: &mut State<'a>) -> SelectorResult<()> {
    let start = reader.cursor();
    state.stop_at(Next::NameOrSelector, start);
    if reader.accept('@') {
        state.stop_at(Next::Kind, start);
        let Some(letter) = reader.peek() else {
            return error(SelectorError::SelectorMissing, reader.cursor());
        };
        let Some(entry) = KINDS.iter().find(|entry| entry.text.ends_with(letter)) else {
            return error(SelectorError::SelectorUnknown(letter), reader.cursor());
        };
        reader.set_cursor(reader.cursor() + letter.len_utf8());
        state.target = Target::Kind(entry.kind);
        state.criteria = entry.applied_to(state.criteria);
        state.stop_at(Next::Open, reader.cursor());
        if reader.accept('[') {
            state.options = Some(reader.cursor());
            read_options(reader, state)?;
        }
        return Ok(());
    }
    if reader.peek().is_some() {
        state.stop_at(Next::Name, start);
    }
    let string = StringArgument::Phrase.read(reader)?;
    let value = StringValue::new(reader.input(), string);
    let uuid = uuid_form(&value);
    let target = match uuid {
        UuidForm::Valid(uuid) => Target::Uuid(uuid),
        UuidForm::NotUuid if !value.is_empty() && value.len() <= MAX_NAME_BYTES => {
            Target::Name(value)
        }
        _ => return rewind(reader, start, SelectorError::EntityInvalid),
    };
    state.target = target;
    let criteria = &mut state.criteria;
    criteria.includes_entities = matches!(target, Target::Uuid(_));
    criteria.max_results = Some(1);
    Ok(())
}
