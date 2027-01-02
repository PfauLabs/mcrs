use crate::{DeadPlayers, SelectionBuffers, VanillaContext, select};
use mcrs_minecraft_command_argument_vanilla::{MessagePart, MessageText, PartError, Selector};
use mcrs_minecraft_command_context::{CommandFailure, Invocation};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_text::{Color, Style, Text};

pub fn join_names(mut names: impl ExactSizeIterator<Item = Text>) -> Text {
    if names.len() == 1
        && let Some(name) = names.next()
    {
        return name;
    }
    let mut joined = Text::plain("");
    for (index, name) in names.enumerate() {
        if index > 0 {
            joined = joined.child(Text::from(", ").styled(Style::new().color(Color::GRAY)));
        }
        joined = joined.child(name);
    }
    joined
}

fn selected_names(
    context: &VanillaContext,
    state: &SourceState,
    selector: &Selector<'_>,
    found: &mut SelectionBuffers,
) -> Result<Text, CommandFailure> {
    found.with(|selection| {
        select(context, state, selector, DeadPlayers::Select, selection)?;
        Ok(join_names(
            selection.iter().map(|entity| entity.display_name()),
        ))
    })
}

pub fn message_content(
    context: &VanillaContext,
    call: &Invocation,
    message: MessageText<'_>,
    found: &mut SelectionBuffers,
) -> Result<Text, CommandFailure> {
    let source = context.source(&call.source)?;
    let mut content: Option<Text> = None;
    message
        .parts(&source, |part| {
            content = Some(match (content.take(), part) {
                (None, MessagePart::Text(text)) => Text::plain(text.to_owned()),
                (Some(content), MessagePart::Text(text)) => {
                    content.child(Text::plain(text.to_owned()))
                }
                (content, MessagePart::Selector(selector)) => content
                    .unwrap_or_else(|| Text::plain(""))
                    .child(selected_names(context, &call.source, selector, found)?),
            });
            Ok(())
        })
        .map_err(|error| match error {
            PartError::Part(failure) => failure,
            PartError::Syntax(_) => CommandFailure::failed(),
        })?;
    Ok(content.unwrap_or_default())
}
