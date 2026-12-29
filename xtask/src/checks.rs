use crate::metadata::{Kind, Workspace};
use crate::scope::{self, Head, Scope};
use crate::trigger::{Check, Trigger};
use crate::{keys, parity};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type Outcome = Result<String, String>;

fn is_actions(value: Option<&str>) -> bool {
    value == Some("true")
}

pub const CARGO_MACHETE_VERSION: &str = "0.10.1";

struct Changes {
    base_ref: String,
    paths: Vec<String>,
    scope: Scope,
}

pub struct Context {
    trigger: Trigger,
    root: PathBuf,
    base_ref: String,
    head: Head,
    actions: bool,
    base: OnceCell<Result<String, String>>,
    workspace: OnceCell<Result<Workspace, String>>,
    changes: OnceCell<Result<Changes, String>>,
}

impl Context {
    pub fn new(trigger: Trigger, root: PathBuf, base_ref: String, head: Head) -> Context {
        Context {
            trigger,
            root,
            base_ref,
            head,
            actions: is_actions(std::env::var("GITHUB_ACTIONS").ok().as_deref()),
            base: OnceCell::new(),
            workspace: OnceCell::new(),
            changes: OnceCell::new(),
        }
    }

    fn workspace(&self) -> Result<&Workspace, String> {
        self.workspace
            .get_or_init(|| Workspace::load(&self.root))
            .as_ref()
            .map_err(Clone::clone)
    }

    fn base(&self) -> Result<&str, String> {
        self.base
            .get_or_init(|| {
                scope::resolve_base(&self.root, &self.base_ref, &self.head)
                    .map_err(|e| e.to_string())
            })
            .as_ref()
            .map(String::as_str)
            .map_err(Clone::clone)
    }

    fn changes(&self) -> Result<&Changes, String> {
        self.changes
            .get_or_init(|| self.compute_changes())
            .as_ref()
            .map_err(Clone::clone)
    }

    fn compute_changes(&self) -> Result<Changes, String> {
        let workspace = self.workspace()?;
        let base = self.base()?;
        let paths = scope::changed_paths(&self.root, base, &self.head)?;
        let bump = scope::touches_root_manifests(&paths)
            .then(|| scope::manifest_texts(&self.root, base, &self.head))
            .flatten()
            .and_then(|texts| scope::version_bump(workspace, &texts));
        if let Some(bump) = &bump {
            println!(
                "Cargo.toml and Cargo.lock: workspace version {} to {} only",
                bump.from, bump.to
            );
        }
        let scope = scope::scope(workspace, &paths, bump.is_some());
        Ok(Changes {
            base_ref: self.base_ref.clone(),
            paths,
            scope,
        })
    }

    fn exec(&self, program: &str, args: &[&str]) -> Result<bool, String> {
        let shown = format!("{program} {}", args.join(" "));
        println!("$ {}", shown.trim_end());
        Command::new(program)
            .args(args)
            .current_dir(&self.root)
            .status()
            .map(|status| status.success())
            .map_err(|e| format!("could not run {program}: {e}; install it and put it on PATH"))
    }
}

fn verdict(passed: bool, condition: &str, fix: &str) -> Outcome {
    if passed {
        Ok(String::new())
    } else {
        Err(format!("{condition}; {fix}"))
    }
}

fn gpu_packages(workspace: &Workspace) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = workspace
        .packages
        .iter()
        .filter(|p| {
            p.dependencies
                .iter()
                .any(|d| d.name == "wgpu" && d.kind != Kind::Dev)
        })
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Err(
            "no workspace crate depends on wgpu; add the crate that holds the GPU tests".to_owned(),
        );
    }
    Ok(names)
}

fn local_only_packages(workspace: &Workspace) -> Vec<String> {
    let mut names: Vec<String> = workspace
        .packages
        .iter()
        .filter(|p| p.dependencies.iter().any(|d| d.name == "wgpu"))
        .map(|p| p.name.clone())
        .collect();
    loop {
        let before = names.len();
        for p in &workspace.packages {
            if !names.contains(&p.name)
                && p.dependencies
                    .iter()
                    .any(|d| d.local && names.contains(&d.name))
            {
                names.push(p.name.clone());
            }
        }
        if names.len() == before {
            break;
        }
    }
    names.sort();
    names
}

impl Context {
    pub fn preflight(&self, check: Check) -> Result<(), String> {
        match check {
            Check::Keys => keys::require_clean(&self.root, &self.changed_since_base()?),
            _ => Ok(()),
        }
    }

    fn changed_since_base(&self) -> Result<Vec<String>, String> {
        scope::changed_paths(&self.root, self.base()?, &self.head)
    }

    pub fn run(&self, check: Check) -> Outcome {
        match check {
            Check::Comments => crate::comments::check(&self.root, &self.head),
            Check::RegistryModel => self.registry_model(),
            Check::Parity => self.parity_check(),
            Check::Fmt => self.fmt(),
            Check::Keys => keys::check(&self.root, &self.head, &self.changed_since_base()?, || {
                self.exec("cargo", &keys::GENERATE)
            }),
            Check::Clippy => self.clippy(),
            Check::Test => self.test(),
            Check::LayerDependencies => crate::layer_dependencies::check(self.workspace()?),
            Check::ExampleDependencies => crate::dependency_tree::check_examples(&self.root),
            Check::CrateMap => crate::crate_map::check(&self.root),
            Check::Debt => crate::debt::check(&self.root, &self.head, self.base()?),
            Check::UnusedDependencies => self.unused_dependencies(),
        }
    }

    fn selection(&self) -> Result<Scope, String> {
        Ok(self
            .changes()?
            .scope
            .clone()
            .with_dependents(self.workspace()?))
    }

    fn unused_dependencies(&self) -> Outcome {
        let version = Command::new("cargo-machete")
            .arg("--version")
            .output()
            .map_err(|e| {
                format!(
                    "could not run cargo machete: {e}; run cargo install cargo-machete --locked --version {CARGO_MACHETE_VERSION}"
                )
            })?;
        let version = String::from_utf8_lossy(&version.stdout);
        if version.trim() != CARGO_MACHETE_VERSION {
            return Err(format!(
                "cargo machete reports {:?}, the check needs {CARGO_MACHETE_VERSION}; run cargo install cargo-machete --locked --version {CARGO_MACHETE_VERSION}",
                version.trim()
            ));
        }
        verdict(
            self.exec("cargo-machete", &[])?,
            "a manifest lists a dependency that its crate does not use",
            "remove it, or list it under [package.metadata.cargo-machete] ignored when a macro or a feature needs it",
        )
    }

    fn registry_model(&self) -> Outcome {
        if self.trigger != Trigger::Commit {
            return keys::check_registry_model(&self.root, &self.head, &keys::Selection::Every);
        }
        let changed = scope::changed_paths(&self.root, self.base()?, &self.head)?;
        keys::check_registry_model(&self.root, &self.head, &keys::Selection::Changed(&changed))
    }

    fn parity_check(&self) -> Outcome {
        let base = self.base()?;
        let changed = scope::changed_paths(&self.root, base, &self.head)?;
        let selection = if self.trigger == Trigger::Commit {
            parity::Selection::Changed(&changed)
        } else {
            parity::Selection::Every
        };
        let annotate = self.actions.then_some(changed.as_slice());
        parity::check(&self.root, base, &self.head, selection, annotate)
    }

    fn fmt(&self) -> Outcome {
        const CONDITION: &str = "files need formatting";
        const FIX: &str = "run cargo fmt --all";
        if !matches!(
            self.trigger,
            Trigger::Edit | Trigger::Commit | Trigger::Quick
        ) {
            return verdict(
                self.exec("cargo", &["fmt", "--all", "--check"])?,
                CONDITION,
                FIX,
            );
        }
        let workspace = self.workspace()?;
        let staged = self.trigger == Trigger::Commit;
        let (paths, base_ref) = if staged {
            (
                scope::staged_paths(&self.root, self.base()?)?,
                self.base_ref.as_str(),
            )
        } else {
            let changes = self.changes()?;
            (changes.paths.clone(), changes.base_ref.as_str())
        };
        let mut by_edition: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for path in paths
            .iter()
            .filter(|p| p.ends_with(".rs") && (staged || self.root.join(p).exists()))
        {
            let owner = workspace
                .owner(path)
                .or_else(|| workspace.root_package())
                .ok_or_else(|| format!("no package owns {path}; add it to a workspace crate"))?;
            by_edition
                .entry(owner.edition.as_str())
                .or_default()
                .push(path);
        }
        if by_edition.is_empty() {
            println!("no Rust file changed since {base_ref}");
            return Ok(String::new());
        }
        let mut passed = true;
        for (edition, files) in by_edition {
            if staged {
                for file in files {
                    passed &= self.rustfmt_index(edition, file)?;
                }
                continue;
            }
            let mut args = vec![
                "--check",
                "--edition",
                edition,
                "--config",
                "skip_children=true",
            ];
            args.extend(files);
            passed &= self.exec("rustfmt", &args)?;
        }
        verdict(passed, CONDITION, FIX)
    }

    fn rustfmt_index(&self, edition: &str, path: &str) -> Result<bool, String> {
        let blob = crate::git::run(&self.root, &["show", &format!(":{path}")])
            .map_err(|e| e.to_string())?;
        println!("$ rustfmt --edition {edition} < :{path}");
        let mut child = Command::new("rustfmt")
            .args(["--edition", edition, "--config", "skip_children=true"])
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not run rustfmt: {e}; install it and put it on PATH"))?;
        let mut stdin = child.stdin.take().ok_or("rustfmt has no standard input")?;
        stdin
            .write_all(&blob)
            .map_err(|e| format!("could not pass {path} to rustfmt: {e}"))?;
        drop(stdin);
        let formatted = child
            .wait_with_output()
            .map_err(|e| format!("could not wait for rustfmt: {e}"))?;
        let clean = formatted.status.success() && formatted.stdout == blob;
        if !clean {
            println!("{path}: the staged contents are not formatted");
        }
        Ok(clean)
    }

    fn clippy(&self) -> Outcome {
        verdict(
            self.exec(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--lib",
                    "--bins",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
            )?,
            "clippy reported diagnostics in library or binary code",
            "resolve the diagnostics above",
        )?;
        let mut args = vec!["clippy", "--workspace"];
        args.extend([
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
            "-A",
            "clippy::disallowed_methods",
        ]);
        verdict(
            self.exec("cargo", &args)?,
            "clippy reported diagnostics",
            "resolve the diagnostics above",
        )?;
        verdict(
            self.exec(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--features",
                    "mcrs_minecraft_client/dev",
                    "--",
                    "-D",
                    "warnings",
                    "-A",
                    "clippy::disallowed_methods",
                ],
            )?,
            "clippy reported diagnostics for the client with its dev feature",
            "resolve the diagnostics above",
        )?;
        verdict(
            self.exec(
                "cargo",
                &[
                    "clippy",
                    "--package",
                    "mcrs_minecraft_server",
                    "--lib",
                    "--locked",
                    "--no-default-features",
                    "--features",
                    "client-jar",
                    "--config",
                    "resolver.feature-unification=\"selected\"",
                    "--",
                    "-D",
                    "warnings",
                ],
            )?,
            "clippy reported diagnostics for the server without its optional parts",
            "resolve the diagnostics above",
        )
    }

    fn test(&self) -> Outcome {
        let (profile, selection) = match self.trigger {
            Trigger::Full => ("full", Scope::Workspace),
            Trigger::Gpu => ("gpu", Scope::Packages(gpu_packages(self.workspace()?)?)),
            _ => {
                let changes = self.changes()?;
                let selection = self.selection()?;
                if selection == Scope::Packages(Vec::new()) {
                    println!(
                        "no crate changed since {}; nothing to test",
                        changes.base_ref
                    );
                    return Ok(String::new());
                }
                let hosted =
                    std::env::var_os("RUNNER_ENVIRONMENT").is_some_and(|v| v == "github-hosted");
                (if hosted { "ci-hosted" } else { "ci" }, selection)
            }
        };
        let local_only = if std::env::var_os("CI").is_some() && self.trigger != Trigger::Gpu {
            local_only_packages(self.workspace()?)
        } else {
            Vec::new()
        };
        let mut args = vec!["nextest", "run", "--profile", profile, "--locked"];
        match &selection {
            Scope::Workspace => {
                args.push("--workspace");
                for name in &local_only {
                    args.extend(["--exclude", name.as_str()]);
                }
            }
            Scope::Packages(names) => {
                let kept: Vec<&String> = names.iter().filter(|n| !local_only.contains(n)).collect();
                if kept.is_empty() {
                    println!("only crates that are tested locally changed; nothing to test here");
                    return Ok(String::new());
                }
                if self.trigger != Trigger::Gpu {
                    args.push("--no-tests=pass");
                }
                for name in kept {
                    args.extend(["-p", name.as_str()]);
                }
            }
        }
        let passed = self.exec("cargo", &args)?;
        let core_selected = match &selection {
            Scope::Workspace => true,
            Scope::Packages(names) => names.iter().any(|n| {
                n == "mcrs_minecraft_core" || n == "mcrs_minecraft_resource" || n == "mcrs_voxel"
            }),
        };
        if !passed || self.trigger == Trigger::Gpu || !core_selected {
            return verdict(
                passed,
                "a test failed, or a run of the whole workspace or of the GPU tests ran no test",
                "fix the failing tests above",
            );
        }
        verdict(
            self.exec(
                "cargo",
                &[
                    "test",
                    "--doc",
                    "--locked",
                    "-p",
                    "mcrs_minecraft_core",
                    "-p",
                    "mcrs_minecraft_resource",
                    "-p",
                    "mcrs_voxel",
                ],
            )?,
            "a core, resource or voxel doctest failed",
            "fix the doctests above",
        )
    }
}

pub fn root_of(start: &Path) -> Result<PathBuf, String> {
    let top = crate::git::text(start, &["rev-parse", "--show-toplevel"])
        .map_err(|e| format!("{e}; run this from inside the repository"))?;
    Ok(PathBuf::from(top.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::Package;
    use crate::scope::tests::Repo;

    fn context(repo: &Repo, trigger: Trigger) -> Context {
        let ctx = Context::new(trigger, repo.0.clone(), "base".to_owned(), Head::Worktree);
        let workspace = Workspace {
            packages: vec![Package {
                name: "x".to_owned(),
                dir: "crates/x".to_owned(),
                edition: "2024".to_owned(),
                description: None,
                dependencies: Vec::new(),
            }],
        };
        ctx.workspace.set(Ok(workspace)).unwrap();
        ctx
    }

    #[test]
    fn parity_judges_the_changed_files_locally_and_every_file_elsewhere() {
        let claim = "#[test]\nfn vanilla_value() {\n    assert_eq!(got(), 1);\n}\n";
        let repo = Repo::new("parity-selection");
        repo.init();
        repo.write("crates/x/src/old.rs", claim);
        repo.commit("base");
        repo.git(&["branch", "base"]);
        repo.write("crates/x/src/new.rs", claim);
        let detail = |trigger| context(&repo, trigger).run(Check::Parity);
        let one = Ok("1 files; 1 vanilla claims outside parity files".to_owned());
        let both = Ok("2 files; 2 vanilla claims outside parity files".to_owned());
        assert_eq!(detail(Trigger::Commit), one);
        assert_eq!(detail(Trigger::Lint), both);
    }

    #[test]
    fn the_commit_trigger_formats_what_is_staged_and_nothing_else() {
        let repo = Repo::new("fmt-staged");
        repo.init();
        repo.write("crates/x/src/lib.rs", "fn a() {}\n");
        repo.commit("base");
        repo.git(&["branch", "base"]);
        let formats = |trigger| context(&repo, trigger).run(Check::Fmt).is_ok();
        let draft = "crates/x/src/draft.rs";

        repo.write(draft, "fn   b( ){ }\n");
        assert!(formats(Trigger::Commit), "an untracked file was checked");
        assert!(!formats(Trigger::Edit));

        repo.git(&["add", draft]);
        repo.write(draft, "fn b() {}\n");
        assert!(
            !formats(Trigger::Commit),
            "the worktree copy was checked instead of the staged one"
        );

        repo.git(&["add", draft]);
        repo.write(draft, "fn   b( ){ }\n");
        assert!(
            formats(Trigger::Commit),
            "an unstaged edit was checked instead of the staged copy"
        );
    }
}
