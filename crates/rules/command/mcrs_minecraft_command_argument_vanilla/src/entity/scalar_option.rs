use super::bounds::{is_negative, read_bounds};
use super::error::EntityError;
use super::option_key::Key;
use super::selector::SORTS;
use super::state::{SelectorResult, State, rewind};
use mcrs_command_reader::{NumberArgument, Reader, StringArgument};
use mcrs_minecraft_command_argument::by_name;

pub(crate) fn read_scalar(
    reader: &mut Reader<'_>,
    state: &mut State<'_>,
    key: Key,
) -> SelectorResult<()> {
    let start = reader.cursor();
    let input = reader.input();
    let criteria = &mut state.criteria;
    match key {
        Key::Distance => {
            let bounds = read_bounds::<f64>(reader)?;
            if is_negative(&bounds) {
                return rewind(reader, start, EntityError::DistanceNegative);
            }
            criteria.distance = Some(bounds);
            criteria.world_limited = true;
        }
        Key::Level => {
            let bounds = read_bounds::<i32>(reader)?;
            if is_negative(&bounds) {
                return rewind(reader, start, EntityError::LevelNegative);
            }
            criteria.level = Some(bounds);
            criteria.includes_entities = false;
        }
        Key::X | Key::Y | Key::Z | Key::Dx | Key::Dy | Key::Dz => {
            let value = NumberArgument::<f64>::read(reader)?;
            let slot = match key {
                Key::X => &mut criteria.origin[0],
                Key::Y => &mut criteria.origin[1],
                Key::Z => &mut criteria.origin[2],
                Key::Dx => &mut criteria.size[0],
                Key::Dy => &mut criteria.size[1],
                _ => &mut criteria.size[2],
            };
            *slot = Some(value);
            criteria.world_limited = true;
        }
        Key::XRotation => criteria.x_rotation = Some(read_bounds::<f32>(reader)?),
        Key::YRotation => criteria.y_rotation = Some(read_bounds::<f32>(reader)?),
        Key::Limit => {
            let limit = NumberArgument::<i32>::read(reader)?;
            if limit < 1 {
                return rewind(reader, start, EntityError::LimitTooSmall);
            }
            criteria.max_results = u32::try_from(limit).ok();
            state.limit_set = true;
        }
        Key::Sort => {
            let word = StringArgument::Word.read(reader)?.span;
            let Some(order) = by_name(&SORTS, word.text(input)) else {
                return rewind(reader, start, EntityError::SortIrreversible(word));
            };
            criteria.order = order;
            state.sort_set = true;
        }
        _ => {}
    }
    Ok(())
}
