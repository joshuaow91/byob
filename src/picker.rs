use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// Arguments are data. Keep paths and repo names out of the AppleScript source.
fn dialog(script: &str, args: &[&str]) -> Result<String> {
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("Missing AppleScript stdin")?
        .write_all(script.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    let mut text = String::new();
    output.stdout.as_slice().read_to_string(&mut text)?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok(text)
}

pub fn choices(prompt: &str, labels: &[String]) -> Result<Vec<usize>> {
    let choices: Vec<String> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| format!("{}. {label}", index + 1))
        .collect();
    let mut args = vec![prompt];
    args.extend(choices.iter().map(String::as_str));
    let result = dialog(
        r#"
        on run argv
            set entries to items 2 thru -1 of argv
            set picked to choose from list entries with title "BYOB" with prompt (item 1 of argv)
            if picked is false then return ""
            repeat with rowNumber from 1 to (count entries)
                if picked contains (item rowNumber of entries) then return rowNumber
            end repeat
        end run
    "#,
        &args,
    )?;
    if result.is_empty() {
        return Ok(Vec::new());
    }
    let index = result.parse::<usize>()?;
    if index == 0 || index > labels.len() {
        return Err("Picker returned an invalid index".into());
    }
    Ok(vec![index - 1])
}

#[derive(Serialize)]
struct RepoPickerInput<'a> {
    launcher: PathBuf,
    root: Option<&'a Path>,
    app: Option<DesktopApp>,
    favorites: &'a BTreeSet<PathBuf>,
    defaults: &'a BTreeSet<PathBuf>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopApp {
    Claude,
    Codex,
}

#[derive(Deserialize)]
pub struct RepoPickerResult {
    pub root: Option<PathBuf>,
    pub app: Option<DesktopApp>,
    pub project_name: String,
    pub reuse_worktrees: bool,
    pub selected: BTreeSet<PathBuf>,
    pub favorites: BTreeSet<PathBuf>,
}

pub fn repositories(
    executable: &Path,
    root: Option<&Path>,
    app: Option<DesktopApp>,
    favorites: &BTreeSet<PathBuf>,
    defaults: &BTreeSet<PathBuf>,
) -> Result<RepoPickerResult> {
    let input = serde_json::to_vec(&RepoPickerInput {
        launcher: std::env::current_exe()?,
        root,
        app,
        favorites,
        defaults,
    })?;
    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not launch the BYOB repo picker: {error}. Install it with scripts/install-macos.sh."))?;
    child
        .stdin
        .take()
        .ok_or("Missing repo picker stdin")?
        .write_all(&input)?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err("The BYOB repo picker exited early".into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub fn open_workspace(app: DesktopApp, workspace: &Path, home: &Path) -> Result<()> {
    let (cli, action) = match app {
        DesktopApp::Claude => ("claude", "--desktop"),
        DesktopApp::Codex => ("codex", "app"),
    };
    let local_cli = home.join(".local/bin").join(cli);
    let executable = if local_cli.is_file() {
        local_cli.as_path()
    } else {
        Path::new(cli)
    };
    let mut command = Command::new(executable);
    command.arg(action).current_dir(workspace);
    if app == DesktopApp::Codex {
        command.arg(workspace);
    }
    let launch_error = |error: &str| {
        format!(
            "Workspace created at {}, but {cli} could not open it: {error}",
            workspace.display()
        )
    };
    let output = command
        .output()
        .map_err(|error| launch_error(&error.to_string()))?;
    if !output.status.success() {
        let details = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        return Err(launch_error(String::from_utf8_lossy(details).trim()).into());
    }
    Ok(())
}
