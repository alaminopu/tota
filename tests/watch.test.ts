import { expect, test } from 'bun:test';

// Whether a comment is settled is for the reviewer. Tota says so wherever it can be turned on, and never does it.
test('nothing resolves review comments or promises to', async () => {
  const files = ['src/components/RunView.tsx', 'src/components/ProjectSettings.tsx', 'src-tauri/src/care.rs', 'src-tauri/src/integrations.rs', 'src-tauri/src/gitlab.rs', 'src-tauri/resources/tota-extension.ts', 'docs/how-it-works.md'];
  for (const f of files) {
    const text = await Bun.file(new URL(`../${f}`, import.meta.url)).text();
    expect([f, /resolveReviewThread|resolves what is settled|This resolves the comment|"resolved": true \}/.test(text)]).toEqual([f, false]);
  }
});
