use super::error::EntityError;
use super::invertible::{Invertible, read_negation};
use super::list_option::ListOption;
use super::state::{SelectorResult, State, rewind};
use mcrs_command_reader::Reader;
use mcrs_command_syntax::StringSpan;
use mcrs_minecraft_command::{SpannedIdentifier, read_identifier};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy)]
pub(crate) struct TypeTag<'a> {
    pub(crate) tag: ResourceLocation<'a>,
    pub(crate) start: usize,
}

pub(crate) fn read_type<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
    key_span: StringSpan,
    visit: &mut impl FnMut(ListOption<'a>),
) -> SelectorResult<Option<TypeTag<'a>>> {
    let inapplicable = EntityError::OptionsInapplicable(key_span);
    let start = reader.cursor();
    let negated = read_negation(reader);
    reader.skip_whitespace();
    if reader.accept('#') {
        reader.skip_whitespace();
        if state.types == Invertible::Single {
            return rewind(reader, start, inapplicable);
        }
        let tag = read_identifier(reader)?.identifier;
        state.types = Invertible::Multiple;
        visit(ListOption::TypeTag { tag, negated });
        return Ok(Some(TypeTag { tag, start }));
    }
    if !state.types.allows(negated) {
        return rewind(reader, start, inapplicable);
    }
    let SpannedIdentifier { identifier, span } = read_identifier(reader)?;
    let Some(entity_type) = entity_type(identifier) else {
        return rewind(reader, start, EntityError::TypeInvalid(span));
    };
    if !negated {
        state.criteria.type_limit = Some(entity_type);
        if entity_type == EntityType::Player {
            state.criteria.includes_entities = false;
        }
    }
    state.types = Invertible::after(negated);
    visit(ListOption::Type {
        entity_type,
        negated,
    });
    Ok(None)
}

fn entity_type(id: ResourceLocation<'_>) -> Option<EntityType> {
    EntityType::ALL
        .iter()
        .copied()
        .find(|entity_type| id == entity_type.as_static_str())
}
