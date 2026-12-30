use alloc::borrow::ToOwned;
use alloc::string::String;

use crate::setting_error::{SettingError, SettingOutcome, SettingProblem};

pub(crate) struct Reader<'a, L, R> {
    pub(crate) lookup: &'a L,
    report: &'a mut R,
    pub(crate) refused: bool,
}

impl<'a, L: Fn(&str) -> Option<String>, R: FnMut(SettingError)> Reader<'a, L, R> {
    pub(crate) fn new(lookup: &'a L, report: &'a mut R) -> Self {
        Self {
            lookup,
            report,
            refused: false,
        }
    }

    pub(crate) fn read<T>(
        &mut self,
        name: &'static str,
        expected: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        self.read_with(name, expected, SettingOutcome::KeepsDefault, parse)
    }

    pub(crate) fn read_or_stop<T>(
        &mut self,
        name: &'static str,
        expected: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        self.read_with(name, expected, SettingOutcome::StopsStart, parse)
    }

    fn read_with<T>(
        &mut self,
        name: &'static str,
        expected: &str,
        outcome: SettingOutcome,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let value = (self.lookup)(name)?;
        let parsed = parse(value.trim());
        if parsed.is_none() {
            self.report(
                name,
                SettingProblem::Unreadable {
                    value,
                    expected: expected.to_owned(),
                },
                outcome,
            );
        }
        parsed
    }

    pub(crate) fn conflict(&mut self, name: &'static str, conflict: &'static str) {
        self.report(
            name,
            SettingProblem::Conflict(conflict),
            SettingOutcome::StopsStart,
        );
    }

    fn report(&mut self, name: &'static str, problem: SettingProblem, outcome: SettingOutcome) {
        self.refused |= outcome == SettingOutcome::StopsStart;
        (self.report)(SettingError {
            name,
            problem,
            outcome,
        });
    }

    pub(crate) fn flag(&mut self, name: &'static str, default: bool) -> bool {
        self.read(name, "on or off", flag).unwrap_or(default)
    }
}

pub(crate) fn flag(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Some(true),
        "off" | "0" | "false" | "no" => Some(false),
        _ => None,
    }
}
