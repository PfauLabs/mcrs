use mcrs_minecraft_fixtures::fixture;

pub enum GoldenSet {
    Changed,
    All,
}

pub struct GoldenCase {
    pub case: &'static str,
    pub kind: &'static str,
    pub nbt: String,
    pub wire: String,
    pub hash: i32,
}

const CHANGED_RECORDS: [(&str, &str); 7] = [
    ("cmd_empty", "custom_model_data"),
    ("cmd_full", "custom_model_data"),
    ("block_state_empty", "block_state"),
    ("block_state_one", "block_state"),
    ("lodestone_default", "lodestone_tracker"),
    ("lodestone_full", "lodestone_tracker"),
    ("lodestone_explicit", "lodestone_tracker"),
];

const OLDER_RECORDS: [(&str, &str); 5] = [
    ("tooltip_default", "tooltip_display"),
    ("tooltip_full", "tooltip_display"),
    ("food_min", "food"),
    ("food_full", "food"),
    ("item_model", "item_model"),
];

const HOLDERS: [(&str, &str); 9] = [
    ("piercing_weapon_default", "piercing_weapon"),
    ("piercing_weapon_explicit", "piercing_weapon"),
    ("piercing_weapon_full", "piercing_weapon"),
    ("trim_ref", "trim"),
    ("trim_inline", "trim"),
    ("trim_mixed", "trim"),
    ("instrument_ref", "instrument"),
    ("instrument_inline", "instrument"),
    ("instrument_inline_full", "instrument"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldenError {
    pub case: &'static str,
    pub field: &'static str,
}

impl core::fmt::Display for GoldenError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            formatter,
            "the golden of {} has no valid {}",
            self.case, self.field
        )
    }
}

impl core::error::Error for GoldenError {}

pub fn golden_cases(set: GoldenSet) -> Result<Vec<GoldenCase>, GoldenError> {
    let records = fixture("item_records").text();
    let holders = fixture("item_holders").text();
    let older: &[(&str, &str)] = match set {
        GoldenSet::Changed => &[],
        GoldenSet::All => &OLDER_RECORDS,
    };
    let sources: [(&str, &str, Vec<(&'static str, &'static str)>); 2] = [
        (
            &records,
            " = ",
            CHANGED_RECORDS.iter().chain(older).copied().collect(),
        ),
        (&holders, " ", HOLDERS.to_vec()),
    ];
    let mut cases = Vec::new();
    for (golden, separator, names) in sources {
        for (case, kind) in names {
            let field = |name: &'static str| -> Result<String, GoldenError> {
                let prefix = format!("{case} {name}{separator}");
                golden
                    .lines()
                    .find_map(|line| line.strip_prefix(&prefix))
                    .map(str::to_owned)
                    .ok_or(GoldenError { case, field: name })
            };
            cases.push(GoldenCase {
                case,
                kind,
                nbt: field("nbt")?,
                wire: field("wire")?,
                hash: field("hash")?.parse().map_err(|_| GoldenError {
                    case,
                    field: "hash",
                })?,
            });
        }
    }
    Ok(cases)
}
