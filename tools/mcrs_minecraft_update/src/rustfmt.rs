use std::io::Write;
use std::process::{Command, Stdio};

pub fn rustfmt(path: &str, text: &str) -> Result<String, String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{path}: rustfmt: {error}"))?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| format!("{path}: rustfmt has no stdin"))
        .and_then(|mut stdin| {
            stdin
                .write_all(text.as_bytes())
                .map_err(|error| format!("{path}: rustfmt: {error}"))
        });
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{path}: rustfmt: {error}"))?;
    written?;
    if !output.status.success() {
        return Err(format!(
            "{path}: rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("{path}: rustfmt: {error}"))
}
