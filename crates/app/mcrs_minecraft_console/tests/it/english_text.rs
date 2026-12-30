use mcrs_minecraft_text::Text;
use mcrs_minecraft_text_flatten::plain_text;

use crate::embedded_server::ENGLISH;

#[test]
fn a_renamed_key_answers_with_its_new_text() {
    let given: Text = Text::translate(
        "commands.effect.give.success.single",
        vec![Text::text("1"), Text::text("Alice")],
    );

    assert_eq!(
        plain_text(&*ENGLISH, &given),
        "Applied 1 effect(s) to Alice"
    );
}
