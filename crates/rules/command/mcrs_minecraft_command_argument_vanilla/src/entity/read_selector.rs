use super::error::EntityError;
use super::options::read_options;
use super::selector::{KINDS, Target};
use super::state::{Next, SelectorResult, State, error, rewind};
use mcrs_command_reader::{Reader, StringArgument, StringValue};
use mcrs_minecraft_command::Source;
use uuid::Uuid;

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

pub(crate) fn read_selector<'a, L>(
    reader: &mut Reader<'a>,
    source: &Source<'_, L>,
    state: &mut State<'a>,
) -> SelectorResult<()> {
    let start = reader.cursor();
    state.stop_at(Next::NameOrSelector, start);
    if reader.accept('@') {
        if !source.level.can_use_selectors() {
            return error(EntityError::SelectorNotAllowed, start);
        }
        state.stop_at(Next::Kind, start);
        let Some(letter) = reader.peek() else {
            return error(EntityError::SelectorMissing, reader.cursor());
        };
        let Some(entry) = KINDS.iter().find(|entry| entry.text.ends_with(letter)) else {
            return error(EntityError::SelectorUnknown(letter), reader.cursor());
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
        _ => return rewind(reader, start, EntityError::EntityInvalid),
    };
    state.target = target;
    let criteria = &mut state.criteria;
    criteria.includes_entities = matches!(target, Target::Uuid(_));
    criteria.max_results = Some(1);
    Ok(())
}
