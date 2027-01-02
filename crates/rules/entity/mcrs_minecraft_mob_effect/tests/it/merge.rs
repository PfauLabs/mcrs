use mcrs_minecraft_mob_effect::{EffectChange, EffectOutcome};

use crate::common::{KIND, Level, chain, effect, effects_of, infinite, level, with_flags};

struct Row {
    name: &'static str,
    before: &'static [Level],
    added: Level,
    outcome: EffectOutcome,
    after: &'static [Level],
}

const ROWS: &[Row] = &[
    Row {
        name: "a new kind is added",
        before: &[],
        added: level(0, 100),
        outcome: EffectOutcome::Changed,
        after: &[level(0, 100)],
    },
    Row {
        name: "stronger and shorter keeps the old effect as hidden",
        before: &[level(0, 200)],
        added: level(1, 100),
        outcome: EffectOutcome::Changed,
        after: &[level(1, 100), level(0, 200)],
    },
    Row {
        name: "stronger and longer replaces without a hidden effect",
        before: &[level(0, 100)],
        added: level(1, 200),
        outcome: EffectOutcome::Changed,
        after: &[level(1, 200)],
    },
    Row {
        name: "stronger and finite hides an infinite effect",
        before: &[infinite(0)],
        added: level(1, 100),
        outcome: EffectOutcome::Changed,
        after: &[level(1, 100), infinite(0)],
    },
    Row {
        name: "stronger pushes the previous hidden effect one level down",
        before: &[level(0, 300), level(1, 200)],
        added: level(2, 100),
        outcome: EffectOutcome::Changed,
        after: &[level(2, 100), level(1, 200), level(0, 300)],
    },
    Row {
        name: "same amplifier and longer extends the duration",
        before: &[level(1, 100)],
        added: level(1, 200),
        outcome: EffectOutcome::Changed,
        after: &[level(1, 200)],
    },
    Row {
        name: "weaker and longer waits as the hidden effect",
        before: &[level(1, 100)],
        added: level(0, 300),
        outcome: EffectOutcome::Unchanged,
        after: &[level(1, 100), level(0, 300)],
    },
    Row {
        name: "weaker and longer merges into the existing hidden effect",
        before: &[level(1, 200), level(2, 100)],
        added: level(0, 300),
        outcome: EffectOutcome::Unchanged,
        after: &[level(2, 100), level(1, 200), level(0, 300)],
    },
    Row {
        name: "weaker and shorter does nothing",
        before: &[level(1, 100)],
        added: level(0, 50),
        outcome: EffectOutcome::Unchanged,
        after: &[level(1, 100)],
    },
    Row {
        name: "same amplifier and shorter keeps the duration",
        before: &[level(1, 100)],
        added: level(1, 50),
        outcome: EffectOutcome::Unchanged,
        after: &[level(1, 100)],
    },
    Row {
        name: "a shorter repeat changes only the visible and icon flags",
        before: &[level(1, 100)],
        added: with_flags(level(1, 50), false, false, false),
        outcome: EffectOutcome::Changed,
        after: &[with_flags(level(1, 100), false, false, false)],
    },
    Row {
        name: "a non-ambient repeat clears the ambient flag",
        before: &[with_flags(level(1, 100), true, true, true)],
        added: level(1, 50),
        outcome: EffectOutcome::Changed,
        after: &[level(1, 100)],
    },
    Row {
        name: "an ambient repeat that changes nothing keeps the old ambient flag",
        before: &[level(1, 100)],
        added: with_flags(level(1, 50), true, true, true),
        outcome: EffectOutcome::Unchanged,
        after: &[level(1, 100)],
    },
    Row {
        name: "a changed merge takes the ambient flag of the added effect",
        before: &[level(0, 100)],
        added: with_flags(level(1, 200), true, true, true),
        outcome: EffectOutcome::Changed,
        after: &[with_flags(level(1, 200), true, true, true)],
    },
];

#[test]
fn an_added_effect_merges_into_the_effect_of_the_same_kind() {
    for row in ROWS {
        let mut effects = effects_of(row.before);
        let mut changes = Vec::new();
        let outcome = effects.add(effect(row.added), &mut changes);

        assert_eq!(outcome, row.outcome, "{}", row.name);
        assert_eq!(chain(&effects), row.after, "{}", row.name);
        let expected = match (outcome, row.before.is_empty(), effects.get(KIND)) {
            (EffectOutcome::Changed, true, Some(top)) => vec![EffectChange::Added(top.snapshot())],
            (EffectOutcome::Changed, false, Some(top)) => {
                vec![EffectChange::Updated(top.snapshot())]
            }
            _ => Vec::new(),
        };
        assert_eq!(changes, expected, "{}", row.name);
    }
}
