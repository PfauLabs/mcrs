#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    Comments,
    RegistryModel,
    Parity,
    Fmt,
    Clippy,
    EcsLint,
    Test,
    LayerDependencies,
    ExampleDependencies,
    Keys,
    CrateMap,
    Debt,
    UnusedDependencies,
}

impl Check {
    pub const fn name(self) -> &'static str {
        match self {
            Check::Comments => "comments",
            Check::RegistryModel => "registry-model",
            Check::Parity => "parity",
            Check::Fmt => "fmt",
            Check::Clippy => "clippy",
            Check::EcsLint => "ecs-lint",
            Check::Test => "test",
            Check::LayerDependencies => "layer-dependencies",
            Check::ExampleDependencies => "example-dependencies",
            Check::Keys => "keys",
            Check::CrateMap => "crate-map",
            Check::Debt => "debt",
            Check::UnusedDependencies => "unused-dependencies",
        }
    }

    pub const fn needs_lint_driver(self) -> bool {
        matches!(
            self,
            Check::ExampleDependencies | Check::Keys | Check::EcsLint | Check::Test
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    Edit,
    Commit,
    Quick,
    Push,
    Lint,
    Clippy,
    Test,
    Full,
    Gpu,
}

impl Trigger {
    pub const ALL: [Trigger; 9] = [
        Trigger::Edit,
        Trigger::Commit,
        Trigger::Quick,
        Trigger::Push,
        Trigger::Lint,
        Trigger::Clippy,
        Trigger::Test,
        Trigger::Full,
        Trigger::Gpu,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Trigger::Edit => "edit",
            Trigger::Commit => "commit",
            Trigger::Quick => "quick",
            Trigger::Push => "push",
            Trigger::Lint => "lint",
            Trigger::Clippy => "clippy",
            Trigger::Test => "test",
            Trigger::Full => "full",
            Trigger::Gpu => "gpu",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Trigger::Edit => "after a file is written: formatting of the changed files",
            Trigger::Commit => {
                "before a commit: no comments outside examples, no registry identity written by hand, fixture parity, formatting"
            }
            Trigger::Quick => {
                "while you work: no comments outside examples, formatting of the changed files, the ECS lints of the changed crates without their dependents"
            }
            Trigger::Push => {
                "before a push: the commit checks and the ECS lints of the workspace; ci runs clippy and the tests"
            }
            Trigger::Lint => {
                "in CI on every pull request and every push to main: first the checks that compile nothing (the commit checks over the whole branch, the crate map, the direct dependencies of each layer, no unused dependency of a manifest, the dependency policy of each example), then the key sources regenerated when an input of the generator changed, then the ECS lints of the workspace, then the lint baseline: no more expectations of clippy and the ECS lints than on the base, and korsai must report exactly the findings of .korsai-baseline.json"
            }
            Trigger::Clippy => "in CI on every pull request and every push to main: clippy",
            Trigger::Test => {
                "in CI on every pull request and every push to main: the tests of the changed crates and their dependents"
            }
            Trigger::Full => "the whole test suite, exhaustive sweeps included",
            Trigger::Gpu => "the tests that need a Metal GPU",
        }
    }

    pub const fn is_local(self) -> bool {
        match self {
            Trigger::Edit | Trigger::Commit | Trigger::Quick | Trigger::Push => true,
            Trigger::Lint | Trigger::Clippy | Trigger::Test | Trigger::Full | Trigger::Gpu => false,
        }
    }

    pub fn parse(name: &str) -> Option<Trigger> {
        Trigger::ALL.into_iter().find(|t| t.name() == name)
    }
}

pub const fn checks(trigger: Trigger) -> &'static [Check] {
    use Check::{
        Clippy, Comments, CrateMap, Debt, EcsLint, ExampleDependencies, Fmt, Keys,
        LayerDependencies, Parity, RegistryModel, Test, UnusedDependencies,
    };
    match trigger {
        Trigger::Edit => &[Fmt],
        Trigger::Commit => &[Comments, RegistryModel, Parity, Fmt],
        Trigger::Quick => &[Comments, Fmt, EcsLint],
        Trigger::Push => &[Comments, RegistryModel, Parity, Fmt],
        Trigger::Lint => &[
            Comments,
            RegistryModel,
            Parity,
            Fmt,
            CrateMap,
            LayerDependencies,
            UnusedDependencies,
            ExampleDependencies,
            Keys,
            EcsLint,
            Debt,
        ],
        Trigger::Clippy => &[Clippy],
        Trigger::Test | Trigger::Full | Trigger::Gpu => &[Test],
    }
}

pub fn from_args(args: &[String]) -> Result<Trigger, String> {
    match args {
        [] => Err("missing trigger".to_owned()),
        [name] if name.is_empty() => Err("the trigger is empty".to_owned()),
        [name] => Trigger::parse(name).ok_or_else(|| format!("unknown trigger {name:?}")),
        more => Err(format!(
            "expected exactly one trigger, got {}: {}",
            more.len(),
            more.join(" ")
        )),
    }
}

pub fn usage() -> String {
    let mut text = String::from("usage: run-checks <trigger>\n");
    for (heading, local) in [
        ("triggers that run on this machine", true),
        ("triggers that run in CI or on demand", false),
    ] {
        text.push_str(&format!("\n{heading}:\n"));
        for trigger in Trigger::ALL.into_iter().filter(|t| t.is_local() == local) {
            text.push_str(&format!(
                "  {:<15}{}\n",
                trigger.name(),
                trigger.description()
            ));
        }
    }
    text
}
