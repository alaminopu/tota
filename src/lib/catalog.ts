import services from './services.json';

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

/** The engine reads the same list. */
export const CATALOG: Preset[] = services;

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
