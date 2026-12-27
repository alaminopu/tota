# Integrations

The **Integrations** page connects [MCP](https://modelcontextprotocol.io) servers so tasks can use other services: Sentry, Linear, Slack, GitHub, PostHog, Grafana, Datadog, Notion, Atlassian, Vercel, Supabase, Cloudflare and Stripe, or any server you add by web address or command.

- Most sign in with your browser. Slack and GitHub need a token, because they don't let new apps register themselves.
- Tools the service marks as read-only run freely. Any other tool asks you first, with its exact input. Tota relies on the service's own marking here.
- Review tasks and read-only Ask tasks can only use read-only tools. Tasks started by an outside message ask before every use.
- Tota makes the calls itself, so the agent sees results but not your tokens. A server you add by command runs outside the sandbox with your permissions.

The inbox and routines use separate Slack, Linear and GitHub connections, set up at the bottom of the same page.
