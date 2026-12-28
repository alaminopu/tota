# Integrations

**Integrations**, in Settings, connects [MCP](https://modelcontextprotocol.io) servers so tasks can use other services: Sentry, Linear, Slack, GitHub, PostHog, Grafana, Datadog, Notion, Atlassian, Vercel, Supabase, Cloudflare and Stripe, or any server you add by web address or command.

- Most sign in with your browser. GitHub needs a token, because it doesn't let new apps register themselves.
- Slack needs an app in your workspace. Tota opens Slack's page with the app filled in; install it and paste its User OAuth Token. That one token fills Today and your inbox, gives tasks Slack's tools, and covers the channels you are in and your direct messages. If you made the app before Tota showed direct messages, open it on Slack, add `im:read`, `im:history`, `mpim:read` and `mpim:history` under **OAuth & Permissions → User Token Scopes**, and reinstall it. Replies you send are posted under your name. A bot token works too, without the tools.
- Tools the service marks as read-only run freely. Any other tool asks you first, with its exact input. Tota relies on the service's own marking here.
- Read-only tasks can only use read-only tools. Tasks started by an outside message ask before every use.
- Tota makes the calls itself, so the agent sees results but not your tokens. A server you add by command runs outside the sandbox with your permissions.

Today, project inboxes and routines use separate GitHub, GitLab, Linear, Jira, Sentry and Slack connections, set up at the bottom of the same page. Your calendar is there too: pick Google, Outlook, iCloud, Proton (paid plans) or another one, and paste its private iCal link. Tota only reads it.

**Sentry:** create a personal token with **Read** for Organization and **Read & Write** for Issue & Event, and paste it. A Sentry server of your own works too, with its address. Errors assigned to you or your team show on Today. In a project's settings you choose which Sentry projects belong to it; Today then also shows their urgent errors that nobody has taken.

**Jira:** create an API token in your Atlassian account and paste it with your Jira address and email. A token with scopes needs `read:jira-work` and `write:jira-work`. Only Jira Cloud works, not a Jira server of your own. Issues assigned to you show on Today. In a project's settings you choose which Jira projects belong to it. Pictures and files attached to an issue are not read.

**GitLab:** works for gitlab.com and for a recent GitLab of your own over https. Create a personal access token with the `api` scope and paste it. A project uses GitLab when its `origin` remote is there, and merge requests then work like pull requests: reviews with comments on lines, following the pipeline, and merging if you allow that. You connect one GitLab at a time. Pushing uses your own git login, not the token. When Tota merges, GitLab applies the project's own rules, such as required approvals and squashing.
