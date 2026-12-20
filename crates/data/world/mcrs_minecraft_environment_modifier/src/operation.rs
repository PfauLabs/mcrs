use core::fmt;

use mcrs_minecraft_numeric::{max_f32, min_f32};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    Override,
    Add,
    Subtract,
    Multiply,
    Minimum,
    Maximum,
    AlphaBlend,
    BlendToGray,
    And,
    Nand,
    Or,
    Nor,
    Xor,
    Xnor,
    Append,
    Overlay,
}

impl Operation {
    const ALL: [Operation; 16] = [
        Operation::Override,
        Operation::Add,
        Operation::Subtract,
        Operation::Multiply,
        Operation::Minimum,
        Operation::Maximum,
        Operation::AlphaBlend,
        Operation::BlendToGray,
        Operation::And,
        Operation::Nand,
        Operation::Or,
        Operation::Nor,
        Operation::Xor,
        Operation::Xnor,
        Operation::Append,
        Operation::Overlay,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Operation::Override => "override",
            Operation::Add => "add",
            Operation::Subtract => "subtract",
            Operation::Multiply => "multiply",
            Operation::Minimum => "minimum",
            Operation::Maximum => "maximum",
            Operation::AlphaBlend => "alpha_blend",
            Operation::BlendToGray => "blend_to_gray",
            Operation::And => "and",
            Operation::Nand => "nand",
            Operation::Or => "or",
            Operation::Nor => "nor",
            Operation::Xor => "xor",
            Operation::Xnor => "xnor",
            Operation::Append => "append",
            Operation::Overlay => "overlay",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Operation> {
        Operation::ALL
            .into_iter()
            .find(|operation| operation.name() == name)
    }

    #[must_use]
    pub fn float(self, subject: f32, argument: f32) -> Option<f32> {
        Some(match self {
            Operation::Add => subject + argument,
            Operation::Subtract => subject - argument,
            Operation::Multiply => subject * argument,
            Operation::Minimum => min_f32(subject, argument),
            Operation::Maximum => max_f32(subject, argument),
            _ => return None,
        })
    }

    #[must_use]
    pub fn integer(self, subject: i32, argument: i32) -> Option<i32> {
        Some(match self {
            Operation::Add => subject.wrapping_add(argument),
            Operation::Subtract => subject.wrapping_sub(argument),
            Operation::Multiply => subject.wrapping_mul(argument),
            Operation::Minimum => subject.min(argument),
            Operation::Maximum => subject.max(argument),
            _ => return None,
        })
    }

    #[must_use]
    pub fn boolean(self, subject: bool, argument: bool) -> Option<bool> {
        Some(match self {
            Operation::And => subject && argument,
            Operation::Nand => !(subject && argument),
            Operation::Or => subject || argument,
            Operation::Nor => !(subject || argument),
            Operation::Xor => subject != argument,
            Operation::Xnor => subject == argument,
            _ => return None,
        })
    }

    #[must_use]
    pub fn rgb(self, subject: [f32; 3], argument: [f32; 3]) -> Option<[f32; 3]> {
        let mut out = subject;
        for (slot, argument) in out.iter_mut().zip(argument) {
            *slot = match self {
                Operation::Add => (*slot + argument).min(1.0),
                Operation::Subtract => (*slot - argument).max(0.0),
                Operation::Multiply => *slot * argument,
                _ => return None,
            };
        }
        Some(out)
    }

    #[must_use]
    pub fn argb_with_rgb(self, subject: [f32; 4], argument: [f32; 3]) -> Option<[f32; 4]> {
        if !matches!(self, Operation::Add | Operation::Subtract) {
            return None;
        }
        let [red, green, blue, alpha] = subject;
        let [red, green, blue] = self.rgb([red, green, blue], argument)?;
        Some([red, green, blue, alpha])
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
