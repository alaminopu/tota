# Safety, and its limits

- **Sandbox (macOS):** shell commands, file reads and edits, and git run in a sandbox. They can write only to the task's worktree, temp folders and package caches. They cannot read the keychain, model keys, Tota's tokens or common credential folders. Network access stays open. `pi` itself, and any pi extensions you installed, run outside the sandbox.
- **Reviews that run code (macOS):** off until you turn on **Run the code when reviewing** for a project, and never for pull requests from forks. The code runs unattended, so its sandbox is stricter: it works in a throwaway copy with an empty home folder, and can't read your files, use your clipboard or SSH agent, or open other programs. It can use the internet and reach servers running on your computer, such as a local database. The copy is deleted when the review ends. A program that detaches itself on purpose could keep running after that, still inside the sandbox.
- **Linux and Windows:** there is no sandbox. Commands run with your permissions and can read your credentials, so only work with content you trust.
- **Project extensions:** pi settings, extensions and MCP servers inside a project are ignored, because they would run outside the sandbox.
- **Project notes:** a task that began with other people's text, such as an issue, a Slack message, a pull request or the logs of failed checks, can't write the notes that later tasks start with. The install command only runs by itself once you choose it as the setup command.
- **Browser:** the browser a task looks at the app with has a temporary profile without your sign-ins. On macOS it runs in the task's sandbox. The page itself can still load things from the internet. Pictures stay in Tota's own folder and are deleted with the task.
- **Command approval** catches risky commands by pattern. It prevents accidents; it is not a security boundary against a hostile command.
- **Outside text:** tasks started by a Slack, Linear, Jira, Sentry, GitHub or GitLab routine need approval for every command.
- **Errors from Sentry:** anyone who uses your product can cause an error with words of their own in it. A pull request that fixes one never merges by itself, whatever the project's setting. The agent gets the stack trace, but not who it happened to, what they sent or the values of variables.
- **Sending:** what a task prepares is held back if it looks like it contains a password or key. The check knows common formats, so it can miss some. Tasks started from outside text never create new issues by themselves.
- **Limits:** a daily spending limit (from pi's cost estimates), a step limit and a concurrency limit.
- Tokens are stored in `~/.tota/secrets.json` and `mcp-secrets.json`, unencrypted and readable only by your user account.
