use core::fmt;

use crate::field_problem::{DiagnosticKind, FieldProblem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackDiagnostic {
    pub context: String,
    pub problem: FieldProblem,
}

impl PackDiagnostic {
    #[must_use]
    pub const fn kind(&self) -> DiagnosticKind {
        self.problem.kind()
    }
}

impl fmt::Display for PackDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind() {
            DiagnosticKind::ContentError => "content error",
            DiagnosticKind::LoadError => "load error",
            DiagnosticKind::LoadWarning => "load warning",
            DiagnosticKind::Unsupported => "unsupported",
        };
        write!(formatter, "{kind} in {}: {}", self.context, self.problem)
    }
}
