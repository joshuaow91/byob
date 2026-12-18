# BYOB

**Bring Your Own Branches.** Choose the Git repositories for a task, prepare their worktrees, and open them together in a local desktop coding session.

## Install on macOS

On macOS 13 or later, build with stable Rust and the Xcode Command Line Tools.

```sh
cargo build --release --locked
scripts/install-macos.sh target/release/byob
```

Open **New BYOB Session** from Spotlight or `~/Applications`. You can also run `~/.local/bin/byob new` in Terminal.

## Start a session

1. Set the repository directory and choose Claude or Codex at the top of the picker. BYOB remembers both for next time.
2. Name the workspace and select repositories. Choose **Create fresh** or **Use existing**.
3. Continue to open the prepared workspace in the selected app.

Use the checkboxes to select repos for the chat. Click a star to pin or unpin a repo. Favorites move to the top immediately and are saved when you leave the picker.

The picker defaults to **Create fresh**. BYOB derives the branch name from the project name, for example `feature/pipelines-v2` for **Pipelines V2**, and creates the worktrees under `~/BYOB Workspaces/<name>`. Select **Use existing** to choose a checkout for each selected repository. In that mode, BYOB adds links and records the actual checkout paths in `byob.json`. Attach those actual paths in your desktop client if its sandbox limits access to the workspace folder.

BYOB opens the prepared workspace in the selected desktop app using `codex app` or `claude --desktop`. Install the corresponding CLI and desktop app first.

## Run a development stack

Install Node.js 20 or later. Save your local commands in `~/.byob-stack/services.json`, keyed by the absolute path to the original Git checkout. Worktrees share that checkout's configuration. For example, replace the path and commands below with your own.

```json
{
  "/path/to/site": {
    "dev": { "command": ["npm", "run", "dev"], "port": 3000 },
    "prod": { "command": ["npm", "start"], "port": 3000 }
  }
}
```

Start a profile from the workspace folder. Both run locally. Use foreground commands that listen on 127.0.0.1 and keep credentials outside this file.

```sh
byob run dev
byob run prod
byob run status
byob run stop
```

You can pass the workspace path as the final argument. BYOB reads `byob.json`, skips unconfigured repositories and reports a local HTTP URL once the port accepts connections. Stop before switching profiles. An occupied port blocks startup. A custom `~/.byob-stack/runtime.cjs` takes precedence over the built-in runner.

For desktop chats, install [the BYOB skills](skills) in your Codex and Claude user skill directories. In Codex, select **Run BYOB Dev** or **Run BYOB Prod** from the composer skill picker. In Claude, use `/run-dev` or `/run-prod`. Use `byob run status` and `byob run stop` to inspect and stop the stack from Terminal.

## Sync base branches

```sh
byob sync /path/to/repository-library
```

BYOB fetches `origin` once per repo. It fast-forwards clean checked-out `main` and `master` branches to their matching remote refs. It skips dirty or diverged base branches and reports feature worktrees' distance from `origin/HEAD` without changing those branches. Run it manually while worktree operations are idle.
