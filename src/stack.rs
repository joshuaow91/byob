use crate::Result;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    stacks: Vec<Stack>,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stack {
    repo: String,
    profile: Option<String>,
    ready: bool,
    browser_url: Option<String>,
}

fn workspace_from(directory: &Path) -> Option<&Path> {
    directory
        .ancestors()
        .find(|path| path.join("byob.json").is_file())
}

fn connect(directory: &Path) -> io::Result<UnixStream> {
    let socket = fs::read_to_string(directory.join("standalone-endpoint"))?;
    UnixStream::connect(socket)
}

fn start_runtime(directory: &Path) -> Result<UnixStream> {
    let runtime = directory.join("runtime.cjs");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let mut node = Command::new("node");
    if runtime.is_file() {
        node.arg(runtime);
    } else {
        node.arg("-e").arg(include_str!("runtime.cjs"));
    }
    let log = directory.join("startup.log");
    let error_log = File::create(&log)?;
    let mut child = node
        .current_dir(directory)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(error_log)
        .spawn()?;
    for _ in 0..50 {
        if let Ok(stream) = connect(directory) {
            return Ok(stream);
        }
        if child.try_wait()?.is_some() {
            let details = fs::read_to_string(&log)?;
            return Err(format!("Stack runtime failed. {}", details.trim()).into());
        }
        sleep(Duration::from_millis(100));
    }
    Err(format!("The stack runtime did not start. See {}", log.display()).into())
}

pub fn run(action: &str, path: Option<&Path>) -> Result<()> {
    if !matches!(action, "dev" | "prod" | "status" | "stop") {
        return Err("Use byob run dev, prod, status, or stop.".into());
    }
    let current_dir = std::env::current_dir()?;
    let workspace = workspace_from(path.unwrap_or(&current_dir))
        .ok_or("Run BYOB from a workspace containing byob.json or pass its folder.")?
        .canonicalize()?;
    let directory = PathBuf::from(std::env::var_os("HOME").ok_or("Missing HOME directory")?)
        .join(".byob-stack");
    let mut stream = match connect(&directory) {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            if matches!(action, "status" | "stop") {
                println!("No BYOB stack runtime is reachable.");
                return Ok(());
            }
            start_runtime(&directory)?
        }
        Err(error) => return Err(error.into()),
    };
    let payload =
        serde_json::to_string(&serde_json::json!({ "workspace": workspace, "action": action }))?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    write!(
        stream,
        "POST /stack HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    )?;
    let mut bytes = String::new();
    stream.read_to_string(&mut bytes)?;
    let (_, body) = bytes
        .split_once("\r\n\r\n")
        .ok_or("Invalid stack runtime response")?;
    let Reply { stacks, error } = serde_json::from_str(body)?;
    if let Some(error) = error {
        return Err(error.into());
    }
    if stacks.is_empty() {
        println!("No dev servers running for {}.", workspace.display());
    }
    for stack in stacks {
        let profile = stack.profile.as_deref().unwrap_or("default");
        if stack.ready {
            println!(
                "{} ({profile}): ready {}",
                stack.repo,
                stack.browser_url.as_deref().unwrap_or_default()
            );
        } else {
            println!("{} ({profile}): starting", stack.repo);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_manifest_from_a_child_directory() {
        let root = std::env::temp_dir().join(format!("byob-stack-test-{}", std::process::id()));
        let child = root.join("sample").join("server");
        fs::create_dir_all(&child).unwrap();
        let manifest = root.join("byob.json");
        fs::write(&manifest, "[]").unwrap();
        assert_eq!(workspace_from(&child), Some(root.as_path()));
        fs::remove_dir_all(root).unwrap();
    }
}
