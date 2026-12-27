import type { HLJSApi, Language } from 'highlight.js';
import { common, createLowlight } from 'lowlight';

const lowlight = createLowlight(common);

// The stock shell grammar only knows built-ins, which leaves most real commands without any color.
const shell = common.bash;
lowlight.register('bash', (hljs: HLJSApi): Language => {
  const base = shell(hljs);
  return {
    ...base,
    contains: [
      // A continued line carries on the same command.
      { begin: /\\\n\s*/ },
      ...base.contains,
      { scope: 'attr', begin: /\s--?[A-Za-z][\w-]*/ },
      {
        begin: [/^\s*|[;&|(]\s*|\b(?:do|then|else|sudo)\s+/, /(?!(?:if|then|else|elif|fi|for|while|until|in|do|done|case|esac|function|select)\b)[\w.~/-]+(?![\w=])/],
        beginScope: { 2: 'title' },
      },
    ],
  };
});

export interface Token {
  text: string;
  /** Classes such as `hljs-string`. */
  kind?: string;
}

const NAMES: Record<string, string> = {
  mjs: 'javascript', cjs: 'javascript', mts: 'typescript', cts: 'typescript', h: 'c', hpp: 'cpp', htm: 'xml', svg: 'xml', vue: 'xml', svelte: 'xml',
  toml: 'ini', env: 'ini', conf: 'ini', lock: 'yaml', dockerfile: 'bash', zshrc: 'bash', bashrc: 'bash', console: 'bash', terminal: 'bash',
};

/** The language of a file, or nothing when it has none we know. */
export function languageOf(path: string): string | undefined {
  const file = path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1).toLowerCase();
  return known(file.slice(file.lastIndexOf('.') + 1));
}

export function known(name?: string): string | undefined {
  const id = name && (NAMES[name.toLowerCase()] ?? name.toLowerCase());
  return id && lowlight.registered(id) ? id : undefined;
}

/** Agents often leave out a block's language, and most of those blocks are commands to run. */
export const looksLikeShell = (code: string) =>
  /^\s*(?:#.*\n\s*)*(?:\$ )?(?:cd|git|gh|npm|npx|pnpm|yarn|bun|bunx|node|python3?|pip3?|uv|cargo|docker|brew|curl|sudo|mkdir|rm|cp|mv|ls|cat|echo|export|chmod|for \w+ in|go(?= (?:run|build|test|mod|get|install|vet|fmt|generate|env|list|tool|clean|doc)\b| version[ \t]*(?:\n|$)| work (?:init|use|sync|edit)\b)|make(?= (?:-\S|\w+=|[\w.-]+[ \t]*(?:\n|$))))\s+\S/.test(code);

/** Longer than this is shown plain, so a huge file cannot freeze the window. */
const LIMIT = 120_000;

/** Colored pieces of each line. Joined together they are always exactly `code`. */
export function highlight(code: string, language?: string): Token[][] {
  const lines: Token[][] = [[]];
  const put = (text: string, kind?: string) =>
    text.split('\n').forEach((part, i) => {
      if (i) lines.push([]);
      if (part) lines[lines.length - 1].push({ text: part, kind });
    });
  const lang = known(language);
  if (!lang || code.length > LIMIT) {
    put(code);
    return lines;
  }
  type Node = { type: string; value?: string; properties?: { className?: unknown }; children?: Node[] };
  const walk = (nodes: Node[], kind?: string) => {
    for (const n of nodes) {
      if (n.type === 'text') put(n.value ?? '', kind);
      else walk(n.children ?? [], (n.properties?.className as string[] | undefined)?.join(' ') ?? kind);
    }
  };
  walk(lowlight.highlight(lang, code).children as Node[]);
  return lines;
}
