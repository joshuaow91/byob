---
name: run-dev
description: Start local servers for the active BYOB worktrees using the development profile.
disable-model-invocation: true
---

From the active BYOB workspace, run `~/.local/bin/byob run dev`. If the user supplied an absolute BYOB workspace path, pass it as the final argument. This command starts local processes using the development profile.

If services are still starting, check `~/.local/bin/byob run status` for the same workspace until the web app and its configured server are ready or startup fails. Open the web preview in the desktop app you are running in.

- In Codex, use the built-in Browser capability to navigate to the preview URL.
- In Claude Desktop, attach the Browser preview to the running local server. Add or update an entry named `BYOB` in the workspace's `.claude/launch.json`, preserving other entries and settings. Use a URL-only configuration with `url` set to the preview's origin, then open that entry with the preview tool. Navigate to the URL's path or query after the preview opens.

If the desktop browser capability is unavailable, show the exact URL to open in the desktop Browser pane. Report failures without printing credential files.
