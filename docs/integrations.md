# Integrations

The **Integrations** page connects [MCP](https://modelcontextprotocol.io) servers so tasks can use other services: Sentry, Linear, Slack, GitHub, PostHog, Grafana, Datadog, Notion, Atlassian, Vercel, Supabase, Cloudflare and Stripe, or any server you add by web address or command.

- Most sign in with your browser. GitHub needs a token, because it doesn't let new apps register themselves.
- Slack needs an app in your workspace. Tota opens Slack's page with the app filled in; install it and paste its User OAuth Token. That one token fills Today and your inbox, gives tasks Slack's tools, and covers the channels you are in but not your direct messages. Replies you send are posted under your name. A bot token works too, without the tools.
- Tools the service marks as read-only run freely. Any other tool asks you first, with its exact input. Tota relies on the service's own marking here.
- Read-only tasks can only use read-only tools. Tasks started by an outside message ask before every use.
- Tota makes the calls itself, so the agent sees results but not your tokens. A server you add by command runs outside the sandbox with your permissions.

Today, project inboxes and routines use separate GitHub, Linear and Slack connections, set up at the bottom of the same page. Your calendar is there too: pick Google, Outlook, iCloud, Proton (paid plans) or another one, and paste its private iCal link. Tota only reads it.
