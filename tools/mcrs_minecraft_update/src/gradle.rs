use std::path::Path;
use std::process::Command;

use crate::error::UpdateError;

pub fn utf8(path: &Path) -> Result<&str, UpdateError> {
    path.to_str()
        .ok_or_else(|| UpdateError::NotUtf8(path.to_path_buf()))
}

pub fn arguments(task: &str, properties: &[(&str, impl AsRef<str>)]) -> Vec<String> {
    let mut arguments = vec![
        task.to_owned(),
        "--console=plain".into(),
        "--no-daemon".into(),
    ];
    arguments.extend(
        properties
            .iter()
            .map(|(name, value)| format!("-P{name}={}", value.as_ref())),
    );
    arguments
}

pub fn run(
    project: &Path,
    task: &str,
    properties: &[(&str, impl AsRef<str>)],
) -> Result<(), UpdateError> {
    let wrapper = if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    };
    let status = Command::new(project.join(wrapper))
        .args(arguments(task, properties))
        .current_dir(project)
        .status()
        .map_err(|source| UpdateError::GradleSpawn {
            task: task.to_owned(),
            source,
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::GradleFailed {
            task: task.to_owned(),
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_value_with_spaces_quotes_and_a_semicolon_stays_one_argument() {
        let value = "/tmp/a b\"c';d";
        assert_eq!(
            arguments("dumpReports", &[("reportsOut", value), ("other", "1")]),
            [
                "dumpReports",
                "--console=plain",
                "--no-daemon",
                "-PreportsOut=/tmp/a b\"c';d",
                "-Pother=1",
            ]
        );
    }
}
