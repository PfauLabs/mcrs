use crate::{DeadPlayers, SelectionBuffers, VanillaContext, select_parsed};
use mcrs_minecraft_command_argument_vanilla::{MessagePart, MessageText};
use mcrs_minecraft_command_context::{CommandFailure, Invocation};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_selector::Selector;
use mcrs_minecraft_text::{Color, IntoText, Text};

pub fn joined_names(
    context: &VanillaContext,
    state: &SourceState,
    selector: &Selector<'_>,
    separator: &Text,
    found: &mut SelectionBuffers,
) -> Result<Text, CommandFailure> {
    found.with(|selection| {
        select_parsed(context, state, selector, DeadPlayers::Select, selection)?;
        let mut names = selection.iter().map(|entity| entity.display_name());
        if selection.len() < 2 {
            return Ok(names.next().unwrap_or_default());
        }
        let mut joined = Text::text("");
        for (index, name) in names.enumerate() {
            if index > 0 {
                joined = joined.add_child(separator.clone());
            }
            joined = joined.add_child(name);
        }
        Ok(joined)
    })
}

pub fn message_content(
    context: &VanillaContext,
    call: &Invocation,
    message: MessageText<'_>,
    found: &mut SelectionBuffers,
) -> Result<Text, CommandFailure> {
    let source = context.source(&call.source)?;
    let separator = ", ".color(Color::GRAY);
    let mut content: Option<Text> = None;
    let mut failure = None;
    message
        .parts(&source, |part| {
            if failure.is_some() {
                return;
            }
            content = Some(match (content.take(), part) {
                (None, MessagePart::Text(text)) => Text::text(text.to_owned()),
                (Some(content), MessagePart::Text(text)) => {
                    content.add_child(Text::text(text.to_owned()))
                }
                (content, MessagePart::Selector(selector)) => {
                    match joined_names(context, &call.source, selector, &separator, found) {
                        Ok(names) => content.unwrap_or_else(|| Text::text("")).add_child(names),
                        Err(error) => {
                            failure = Some(error);
                            return;
                        }
                    }
                }
            });
        })
        .map_err(|_| CommandFailure::failed())?;
    if let Some(failure) = failure {
        return Err(failure);
    }
    Ok(content.unwrap_or_default())
}
