use mcrs_command_reader::Reader;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Invertible {
    #[default]
    None,
    Single,
    Multiple,
}

impl Invertible {
    pub(crate) fn allows(self, negated: bool) -> bool {
        if negated {
            self != Invertible::Single
        } else {
            self == Invertible::None
        }
    }

    #[must_use]
    pub fn prefixes(self) -> &'static [&'static str] {
        match self {
            Invertible::None => &["", "!"],
            Invertible::Multiple => &["!"],
            Invertible::Single => &[],
        }
    }

    pub(crate) fn after(negated: bool) -> Self {
        if negated {
            Invertible::Multiple
        } else {
            Invertible::Single
        }
    }
}

pub(crate) fn read_negation(reader: &mut Reader<'_>) -> bool {
    reader.skip_whitespace();
    let negated = reader.accept('!');
    if negated {
        reader.skip_whitespace();
    }
    negated
}
