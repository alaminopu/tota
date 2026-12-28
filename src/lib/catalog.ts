/** Services people can add in one step. Each address is the service's own MCP server. */
export interface Preset {
  id: string;
  name: string;
  about: string;
  url?: string;
  command?: string;
  /** Needs a pasted token instead of a browser sign-in. */
  token?: { label: string; help: string; link: string };
  /** Settings a local server reads. */
  env?: { name: string; label: string; secret?: boolean }[];
}

export const CATALOG: Preset[] = [
  { id: 'sentry', name: 'Sentry', about: 'Errors, stack traces and issues', url: 'https://mcp.sentry.dev/mcp' },
  { id: 'linear', name: 'Linear', about: 'Issues, projects and comments', url: 'https://mcp.linear.app/mcp' },
  {
    id: 'slack', name: 'Slack', about: 'Search and read conversations, send messages', url: 'https://mcp.slack.com/mcp',
    token: { label: 'User token', help: 'Open your Slack app, go to OAuth & Permissions and copy its User OAuth Token (xoxp-…).', link: 'https://api.slack.com/apps' },
  },
  {
    id: 'github', name: 'GitHub', about: 'Code, issues, pull requests and Actions', url: 'https://api.githubcopilot.com/mcp/',
    token: { label: 'Access token', help: 'Create a fine-grained token with access to only the repositories you want tasks to reach.', link: 'https://github.com/settings/personal-access-tokens/new' },
  },
  { id: 'posthog', name: 'PostHog', about: 'Product analytics, feature flags and errors', url: 'https://mcp.posthog.com/mcp' },
  { id: 'grafana-cloud', name: 'Grafana Cloud', about: 'Dashboards, metrics, logs and alerts', url: 'https://mcp.grafana.com/mcp' },
  {
    id: 'grafana', name: 'Grafana', about: 'Your own Grafana server. Needs uv installed', command: 'uvx mcp-grafana',
    env: [
      { name: 'GRAFANA_URL', label: 'Grafana address' },
      { name: 'GRAFANA_SERVICE_ACCOUNT_TOKEN', label: 'Service account token', secret: true },
    ],
  },
  { id: 'datadog', name: 'Datadog', about: 'Logs, metrics, traces and incidents', url: 'https://mcp.datadoghq.com/api/unstable/mcp-server/mcp' },
  { id: 'notion', name: 'Notion', about: 'Pages and databases', url: 'https://mcp.notion.com/mcp' },
  { id: 'atlassian', name: 'Atlassian', about: 'Jira issues and Confluence pages', url: 'https://mcp.atlassian.com/v1/mcp' },
  { id: 'vercel', name: 'Vercel', about: 'Deployments and build logs', url: 'https://mcp.vercel.com' },
  { id: 'supabase', name: 'Supabase', about: 'Databases, tables and logs', url: 'https://mcp.supabase.com/mcp' },
  { id: 'cloudflare', name: 'Cloudflare', about: 'Workers, storage and DNS', url: 'https://mcp.cloudflare.com/mcp' },
  { id: 'stripe', name: 'Stripe', about: 'Payments, customers and subscriptions', url: 'https://mcp.stripe.com' },
];

/** What Tota asks for in Slack: the channels the user is in, and their direct messages. */
const SLACK_APP = {
  display_information: { name: 'Tota', description: 'Your messages and channels in Tota, on your computer.' },
  oauth_config: {
    scopes: {
      user: [
        'channels:read', 'channels:history', 'groups:read', 'groups:history', 'im:read', 'im:history', 'mpim:read', 'mpim:history', 'users:read', 'chat:write', 'files:read',
        'search:read.public', 'search:read.private', 'search:read.files', 'search:read.users',
      ],
    },
  },
  settings: { is_mcp_enabled: true, org_deploy_enabled: false, socket_mode_enabled: false, token_rotation_enabled: false },
};

/** Slack's page for a new app, with everything filled in. Slack lets no app register itself. */
export const SLACK_APP_LINK = `https://api.slack.com/apps?new_app=1&manifest_json=${encodeURIComponent(JSON.stringify(SLACK_APP))}`;
