use super::criteria::{Criteria, KINDS, SORTS, Target};
use super::error::EntityError;
use super::invertible::Invertible;
use super::option_key::KEYS;
use super::options::read_options;
use super::selector::Selector;
use super::state::{Next, SelectorResult, State, error, rewind};
use mcrs_command_reader::{Argument, ArgumentType, Reader, StringArgument, StringValue};
use mcrs_command_syntax::{SuggestionBuilder, SuggestionText};
use mcrs_minecraft_command::{
    Lookup, Source, prefixed_identifier_matches, suggest_prefixed, text_matches,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_game_mode::GameMode;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityArgument {
    pub single: bool,
    pub players_only: bool,
}

impl EntityArgument {
    pub const ONE_ENTITY: Self = Self {
        single: true,
        players_only: false,
    };
    pub const ENTITIES: Self = Self {
        single: false,
        players_only: false,
    };
    pub const ONE_PLAYER: Self = Self {
        single: true,
        players_only: true,
    };
    pub const PLAYERS: Self = Self {
        single: false,
        players_only: true,
    };
}

impl EntityArgument {
    fn check(&self, criteria: &Criteria, start: usize) -> SelectorResult<()> {
        if self.single && criteria.max_results.is_none_or(|max| max > 1) {
            let kind = if self.players_only {
                EntityError::PlayerTooMany
            } else {
                EntityError::EntityTooMany
            };
            return error(kind, start);
        }
        if self.players_only && criteria.includes_entities && !criteria.current_entity {
            return error(EntityError::PlayerEntities, start);
        }
        Ok(())
    }

    pub fn suggest<'t, L: Lookup>(
        &self,
        source: &'t Source<'_, L>,
        builder: &mut SuggestionBuilder<'t, '_, &'static str>,
    ) {
        let input = builder.input();
        let start = builder.start();
        let mut reader = Reader::at(input, start);
        let mut state = State::new();
        let _ = read_selector(&mut reader, source, &mut state);
        let next = state.stop.next;
        let selectors = source.level.can_use_selectors();
        let mut at = builder.at(state.stop.cursor);
        let remaining = at.remaining();
        if next == Next::Kind || next == Next::NameOrSelector && selectors {
            let kinds = KINDS.iter().map(|entry| (entry.text, Some(entry.tooltip)));
            suggest_prefixed(&mut at, &[""], kinds, text_starts);
        }
        match next {
            Next::NameOrSelector | Next::Name => {
                at.suggest_matching(source.lookup.player_names(), text_matches);
            }
            Next::Kind => {}
            Next::Open => at.suggest(SuggestionText::new("["), None),
            Next::Key => {
                for entry in &KEYS {
                    let text = SuggestionText::concat(entry.name, "=");
                    if state.available(entry.key) && text.starts_with(remaining) {
                        at.suggest(text, Some(entry.tooltip));
                    }
                }
            }
            Next::AfterValue => {
                at.suggest(SuggestionText::new(","), None);
                at.suggest(SuggestionText::new("]"), None);
            }
            Next::Sort => {
                let sorts = SORTS.iter().map(|&(name, _)| (name, None));
                suggest_prefixed(&mut at, &[""], sorts, text_starts);
            }
            Next::GameMode => {
                let names = GameMode::ALL.iter().map(|mode| (mode.name(), None));
                let prefixes = state.modes.prefixes();
                suggest_prefixed(&mut at, prefixes, names, text_starts);
            }
            Next::Type => {
                let prefixes = state.types.prefixes();
                let types = EntityType::ALL
                    .iter()
                    .map(|entity_type| (entity_type.as_static_str(), None));
                suggest_prefixed(&mut at, prefixes, types, prefixed_identifier_matches);
                if state.types != Invertible::Single {
                    let tags = source
                        .lookup
                        .tags(ENTITY_TYPE.location())
                        .map(|tag| (tag, None));
                    suggest_prefixed(&mut at, &["#", "!#"], tags, prefixed_identifier_matches);
                }
            }
            Next::Nothing => {}
        }
    }
}

fn text_starts(remaining: &str, prefix: &str, id: &str) -> bool {
    SuggestionText::concat(prefix, id).starts_with(remaining)
}

impl ArgumentType for EntityArgument {
    type Value<'a> = Selector<'a>;
    type Error = EntityError;
}

impl<L> Argument<Source<'_, L>> for EntityArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &Source<'_, L>,
    ) -> SelectorResult<Selector<'a>> {
        let start = reader.cursor();
        let input = reader.input();
        let mut state = State::new();
        read_selector(reader, source, &mut state)?;
        self.check(&state.criteria, start)?;
        Ok(Selector {
            target: state.target,
            criteria: state.criteria,
            input,
            options: state.options,
        })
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

fn read_selector<'a, L>(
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
