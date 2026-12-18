mod git;
mod picker;
mod stack;

use picker::DesktopApp;
use serde::{Serialize, de::DeserializeOwned};
use std::collections::BTreeSet;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize)]
struct Repository {
    name: String,
    path: PathBuf,
}

struct SessionSelection {
    repos: Vec<Repository>,
    app: DesktopApp,
    project_name: String,
    reuse_worktrees: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("byob: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [action] if action == "new" => new_workspace(None)?,
        [action, root] if action == "new" => new_workspace(Some(Path::new(root)))?,
        [action, root] if action == "_list-repos" => {
            let repos = git::discover(Path::new(root))?
                .into_iter()
                .map(|path| {
                    Ok(Repository {
                        name: repo_name(&path)?,
                        path,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            serde_json::to_writer(std::io::stdout().lock(), &repos)?;
        }
        [verb, action] if verb == "run" => stack::run(action.to_str().unwrap_or_default(), None)?,
        [verb, action, workspace] if verb == "run" => stack::run(
            action.to_str().unwrap_or_default(),
            Some(Path::new(workspace)),
        )?,
        [action, root] if action == "sync" => git::sync(Path::new(root))?,
        [] => print_usage(),
        [action] if action == "--help" || action == "-h" => print_usage(),
        _ => {
            print_usage();
            return Err("Invalid arguments".into());
        }
    }
    Ok(())
}

fn print_usage() {
    println!(
        "BYOB · Bring Your Own Branches\n\n  byob new [repo-directory]\n  byob sync <repo-directory>\n  byob run <dev|prod|status|stop> [workspace]"
    );
}

fn new_workspace(root: Option<&Path>) -> Result<()> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME directory")?);
    let Some(SessionSelection {
        repos: selected,
        app,
        project_name,
        reuse_worktrees,
    }) = select_repositories(root, &home)?
    else {
        return Ok(());
    };
    let name = project_name.trim();
    let branch_slug = project_branch_slug(name)?;
    let workspace_root = home.join("BYOB Workspaces");
    let workspace = workspace_root.join(name);
    if workspace.symlink_metadata().is_ok() {
        return Err(format!(
            "{} already exists. Open it in your desktop app or choose another name.",
            workspace.display()
        )
        .into());
    }

    let mut plans = Vec::new();
    if !reuse_worktrees {
        let branch = format!("feature/{branch_slug}");
        for Repository { name, path: repo } in selected {
            git::git(&repo, &["check-ref-format", "--branch", &branch])?;
            if git::git(
                &repo,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{branch}"),
                ],
            )
            .is_ok()
            {
                return Err(format!(
                    "{name} already has {branch}. Choose an existing worktree or a new branch name."
                )
                .into());
            }
            git::git(&repo, &["fetch", "origin"])?;
            let mut bases = Vec::new();
            for base in ["origin/main", "origin/master"] {
                if git::git(
                    &repo,
                    &["rev-parse", "--verify", &format!("{base}^{{commit}}")],
                )
                .is_ok()
                {
                    bases.push(base);
                }
            }
            if bases.is_empty() {
                return Err(
                    format!("Couldn't find origin/main or origin/master for {name}").into(),
                );
            }
            let Some(base) = choose(&format!("Choose a starting base for {name}."), &bases)? else {
                return Ok(());
            };
            plans.push((name, repo, Some((branch.clone(), bases[base].to_owned()))));
        }
    } else {
        for Repository { name, path: repo } in selected {
            let trees: Vec<_> = git::worktrees(&repo)?
                .into_iter()
                .filter(|w| !w.bare && w.path.is_dir())
                .collect();
            if trees.is_empty() {
                return Err(format!("No available checkouts for {name}").into());
            }
            let labels: Vec<_> = trees
                .iter()
                .map(|w| {
                    format!(
                        "{} · {}",
                        w.branch.as_deref().unwrap_or("detached HEAD"),
                        w.path.display()
                    )
                })
                .collect();
            let Some(index) = picker::choices(
                &format!("Choose the {name} checkout for this chat."),
                &labels,
            )?
            .first()
            .copied() else {
                return Ok(());
            };
            plans.push((name, trees[index].path.clone(), None));
        }
    }

    fs::create_dir_all(&workspace_root)?;
    fs::create_dir(&workspace)?;
    let mut repos = Vec::new();
    for (name, source, create) in plans {
        let link = workspace.join(&name);
        let result = if let Some((branch, base)) = create {
            let path = link.to_str().ok_or("Workspace path is not valid UTF-8")?;
            git::git(
                &source,
                &["worktree", "add", "-b", &branch, "--", path, &base],
            )
            .map(|_| link)
        } else {
            symlink(&source, &link).map(|_| source).map_err(Into::into)
        };
        let path = result.map_err(|error| {
            format!(
                "Couldn't prepare {name}: {error}. Any completed checkouts are at {}",
                workspace.display()
            )
        })?;
        repos.push(Repository { name, path });
    }
    let mut manifest = serde_json::to_string_pretty(&repos)?;
    manifest.push('\n');
    fs::write(workspace.join("byob.json"), manifest)?;
    println!("Workspace: {}", workspace.display());
    for repo in &repos {
        println!("  {}: {}", repo.name, repo.path.display());
    }
    picker::open_workspace(app, &workspace, &home)
}

fn repo_name(path: &Path) -> Result<String> {
    Ok(path
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or("Repository name is not valid UTF-8")?
        .to_owned())
}

fn read_preference<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error.into()),
    }
}

fn select_repositories(root: Option<&Path>, home: &Path) -> Result<Option<SessionSelection>> {
    let config = home.join("Library/Application Support/BYOB");
    let favorites_file = config.join("favorites.json");
    let root_file = config.join("repo-root.json");
    let app_file = config.join("desktop-app.json");
    let favorites: BTreeSet<PathBuf> = read_preference(&favorites_file)?;
    let defaults: BTreeSet<PathBuf> = read_preference(&config.join("default-repos.json"))?;
    let saved_root: Option<PathBuf> = read_preference(&root_file)?;
    let saved_app: Option<DesktopApp> = read_preference(&app_file)?;
    let choice = picker::repositories(
        &config.join("bin/repo-picker"),
        root.or(saved_root.as_deref()),
        saved_app,
        &favorites,
        &defaults,
    )?;
    if choice.favorites != favorites {
        fs::create_dir_all(&config)?;
        let temp = config.join(format!("favorites-{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec_pretty(&choice.favorites)?)?;
        fs::rename(temp, &favorites_file)?;
    }
    if choice.root != saved_root && choice.root.is_some() {
        fs::create_dir_all(&config)?;
        fs::write(root_file, serde_json::to_vec(&choice.root)?)?;
    }
    if choice.app != saved_app && choice.app.is_some() {
        fs::create_dir_all(&config)?;
        fs::write(app_file, serde_json::to_vec(&choice.app)?)?;
    }
    if choice.selected.is_empty() {
        return Ok(None);
    }
    let repos = git::discover(choice.root.as_deref().ok_or("Missing repository folder")?)?;
    let selected = choice
        .selected
        .into_iter()
        .map(|path| {
            if !repos.contains(&path) {
                return Err(
                    format!("Repository is no longer available: {}", path.display()).into(),
                );
            }
            Ok(Repository {
                name: repo_name(&path)?,
                path,
            })
        })
        .collect::<Result<_>>()?;
    Ok(Some(SessionSelection {
        repos: selected,
        app: choice.app.ok_or("Missing desktop app selection")?,
        project_name: choice.project_name,
        reuse_worktrees: choice.reuse_worktrees,
    }))
}

fn project_branch_slug(name: &str) -> Result<String> {
    let slug = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    if slug.is_empty() || name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        return Err("Project name must contain a letter or number and cannot include slashes or control characters".into());
    }
    Ok(slug)
}

#[cfg(test)]
mod project_name_tests {
    use super::*;

    #[test]
    fn derives_a_branch_slug_and_rejects_directory_traversal() {
        assert_eq!(project_branch_slug("Pipelines V2").unwrap(), "pipelines-v2");
        assert!(project_branch_slug("../another-project").is_err());
    }
}

fn choose(prompt: &str, options: &[&str]) -> Result<Option<usize>> {
    if options.len() == 1 {
        return Ok(Some(0));
    }
    let labels: Vec<_> = options.iter().map(|s| (*s).to_owned()).collect();
    Ok(picker::choices(prompt, &labels)?.first().copied())
}
