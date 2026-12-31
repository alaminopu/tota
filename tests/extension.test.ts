import { expect, test } from 'bun:test';
import patterns from './patterns.json';

// The extension only loads inside pi, so its pure parts are taken from the source.
const source = await Bun.file(new URL('../src-tauri/resources/tota-extension.ts', import.meta.url)).text().then((t) => t.replaceAll('\r\n', '\n'));
const take = (from: string, to: string, name: string) => {
  const body = source.slice(source.indexOf(from), source.indexOf(to, source.indexOf(from)) + to.length);
  return new Function(`${new Bun.Transpiler({ loader: 'ts' }).transformSync(body)}; return ${name};`)();
};
const staysHere = take('function staysHere', '\n}\n', 'staysHere') as (command: string) => boolean;
const ghPlan = take('const GH_READS', '\n}\n', 'ghPlan') as (args: string[], own: string) => { deny?: string; write?: boolean; other?: boolean };
const { runs, publishes, SHELL_GH } = take('const PUBLISHING', '\treturn found || what.test(code);\n}\n', '{ runs, publishes, SHELL_GH }') as { runs: (command: string, what: RegExp) => boolean; publishes: (command: string, sandbox: boolean) => string | undefined; SHELL_GH: RegExp };
const runsGh = (command: string) => runs(command, SHELL_GH);
const unsearched = take('const PRINTS =', '\n}\n', 'unsearched') as (command: string) => string;
const reads = take('const READS =', '/;\n', 'READS') as RegExp;

test('a command that only looks is not taken for a change', () => {
  // Every step of a command has to be one, as here: the first thing an agent did in Tota's own project.
  for (const c of ['git status --short', 'ls -la', 'cat .github/workflows/ci.yml', 'node -v', 'npm --version', 'time bun test tests', 'which bun cargo', 'command -v gh', 'set -o pipefail', 'sort --version'])
    expect([c, reads.test(c)]).toEqual([c, true]);
  for (const c of ['node -v .env', 'node build.js', 'rm -v .env', 'cp -v a .env', './run -v', '/tmp/x --version', 'time rm .env', 'set -x', 'command rm .env', 'sort -o .env a', 'tee .env', 'touch -v .env'])
    expect([c, reads.test(c)]).toEqual([c, false]);
});

test('publishing is refused where it runs, not where it is only written down', () => {
  const refused = (c: string, sandbox = true) => !!publishes(c, sandbox);
  for (const c of ['git push', 'git push origin HEAD', 'cd a && git push -f', 'git -C ../app push', 'git -C "my app" push', 'git --no-pager -c a.b=c push', '/usr/bin/git push', "bash -c 'git push'", 'echo "$(git push)"', 'if true; then git push; fi', 'ls | xargs git push', 'git "push"', 'git \\\n push', 'git subtree push --prefix a origin b', 'gh pr merge 3', 'gh release create v1', "cat <<'EOF' > a\nx\nEOF\ngit push"]) expect([c, refused(c), refused(c, false)]).toEqual([c, true, true]);
  // The first is what a reviewer ran on Tota itself: a test with such a command in its data.
  for (const c of [`python3 - <<'E'\ns = 'for d in ["Approved: gh pr comment 12"] {'\nE\ncargo test`, 'grep -rn "git push" docs', 'git commit -m "say when to git push"', "cat <<'EOF' > README.md\ngit push\nEOF", 'git stash push', 'git log --grep push', 'git diff push.ts', '# git push', "echo 'gh pr merge'", 'git status; ls push']) expect([c, refused(c)]).toEqual([c, false]);
  // Without a sandbox nothing else holds a script, so there the words are enough.
  for (const c of ['grep -rn "git push" docs', "python3 -c 'os.system(\"git push\")'", "echo 'gh pr merge 3' | sh", 'git stash push && git push', 'git stash push\npython3 -c "git push"', 'git stash push -m x\nnode publish.js "git push"', 'git stash push -m "$(git push)"', "python3 -c 'subprocess.run([\"git\", \"push\"])'", "node -e 'spawn(`git`,[`-C`,x,\"push\"])'"]) expect([c, refused(c, false)]).toEqual([c, true]);
  for (const c of ['git stash push', 'git -C ../app stash push -m x', 'git stash push -m "work before push"', 'git stash push -m \'a; git push\'', 'git log --grep=push', 'git status; ls push', 'npm run push']) expect([c, refused(c, false)]).toEqual([c, false]);
});

test('looking for the name of a file with keys is not reading it', () => {
  const asks = (c: string) => /\.ssh\b|\.netrc\b|secrets\.json/.test(unsearched(c));
  // The first is what a review of Tota itself waited for, with nobody there.
  for (const c of ['cd a/src; grep -n "x\\|y" *.rs | grep -v "^w.rs"; echo; grep -n "config.json\\|secrets.json" *.rs ../resources/*; echo; grep -n "K" -B2 own.rs | head -60; sed -n 1,9p git.rs', "grep -rn '.ssh' src", 'rg secrets.json src', 'git grep -n "secrets.json"', 'grep -rn "secrets.json" *.sh', 'cd a && grep -c ".ssh" b.sh > /dev/null 2>&1; echo done', 'grep -rn -A 3 -e "secrets.json" src || true', 'grep -c -B2 ".netrc" a 2>/dev/null', 'ls\negrep -i ".netrc" a', 'git log --pretty=oneline | grep "secrets.json"', 'grep -rn "secrets.json" src | uniq --count', 'grep -rn "secrets.json" src | uniq --skip-fields=2 -d | wc -l', 'grep -rn "secrets.json" src >&/dev/null', 'grep -rn "secrets.json" src >& /dev/null; ls', 'grep -rhoE "secrets.json" src --exclude a | sort -u | uniq -c', 'grep --extended-regexp x a; grep -rn "secrets.json" src']) expect([c, asks(c)]).toEqual([c, false]);
  // Reading one still asks, and so does whatever could make a command or a file's name of what was found.
  for (const c of ['cat ~/.ssh/id_rsa', 'grep key ~/.ssh/id_rsa', 'grep "key" ~/.netrc', 'grep -ex ~/.netrc', 'grep -f ~/.netrc a', 'grep -rn "x" ~/.tota/secrets.json', 'grep -r --include "secrets.json" key ~', 'rg -g "secrets.json" key ~', 'grep -rl "secrets.json" ~ | xargs cat', 'grep -o "~/.netrc" a | sh', 'grep -o "cat ~/.netrc" a | tee b', 'cat $(grep -o "/home/me/.netrc" a)', 'cat `grep -o "/home/me/.netrc" a`', 'grep -o "/home/me/.netrc" a | while read f; do cat $f; done', "bash -c 'grep x; cat ~/.netrc'", 'eval "$(cat a)"; grep ".netrc" a', 'grep "a" b; cat ".netrc"', '"bash" -c "$x"; grep ".netrc" a', 'grep -o "cat ~/.netrc" a | "bash"', "'bash' 'x'; grep '.netrc' a", 'grep -oh "cat ~/.netrc" a > b; . b', 'grep -oh "cat ~/.netrc" a > b', 'grep -oh "cat ~/.netrc" a > >(sh)', 'grep -oh "cat ~/.netrc" a >(sh)', 'grep -h "~/.netrc" a | python3 b.py', 'x=$(grep -h "~/.netrc" a)', 'grep "~/.netrc" a; ./run', 'grep -h ".netrc" a | sed "s/.*/cat &/e"', "echo \\' ; cat ~/.netrc '", "grep x a # ' \ncat ~/.netrc #'", 'grep -h ".netrc" a | sed -n "s/.*/cat &/e"', 'for f in a; do grep ".netrc" $f; done', 'echo x > ~/.ssh/config', 'grep ".netrc" a >/dev/null.d/b',
    // Ones that search or print, with an option that starts a program or writes to a file.
    'rg ".netrc" a --pre sh', 'rg ".netrc" a "--pre=sh"', 'rg ".netrc" a --p"re" sh', 'rg ".netrc" --hostname-bin ./a', 'git grep ".netrc" -Osh', 'git grep ".netrc" --open-files-in-pager=sh', 'git diff --ext-diff; grep ".netrc" a', 'git log -p --textconv; grep ".netrc" a', 'git diff --output=b; grep ".netrc" a', 'grep -h ".netrc" a | sort -o b', 'grep -h ".netrc" a | sort -uo b', 'grep -h ".netrc" a | sort --compress-program=./x', 'grep -h ".netrc" a | uniq - b', 'grep -h ".netrc" a | uniq --count - b', 'grep -h ".netrc" a | uniq -c a b']) expect([c, asks(c)]).toEqual([c, true]);
});

test('only requests that surely stay on this computer count as local', () => {
  for (const c of [
    'curl -s -d a=1 http://localhost:3000/login',
    `curl -X POST -H 'Content-Type: application/json' -d '{"email":"a@b.com"}' "http://127.0.0.1:8080/api?x=1"`,
    'sleep 1; curl -d @body localhost:3000/up | head',
  ]) expect([c, staysHere(c)]).toEqual([c, true]);
  for (const c of [
    'curl -d a=1 https://example.com',
    'curl -d a=1 http://localhost:3000 https://example.com',
    'curl -d a=1 http://localhost:3000 example.com',
    'curl -d a=1 http://localhost:3000@example.com/',
    'curl -d a=1 http://localhost.example.com/',
    'curl -d a=1 -x proxy http://localhost:3000',
    'curl -sL -d a=1 http://localhost:3000',
    'curl -d a=1 http://localhost:3000 $OTHER',
    'curl -d a=1 http://localhost:3000 && curl -d a=1 https://example.com',
    'curl -d a=1 "$URL"',
    'CURL -d a=1 https://example.com',
    'curl -d a=1 http://localhost:3000 HTTPS://example',
    'cu\\rl -d a=1 https://example.com',
  ]) expect([c, staysHere(c)]).toEqual([c, false]);
});

/** What happens with a command for `acme/app`: run, ask or refuse. Words are split at spaces. */
const gh = (line: string) => {
  const p = ghPlan(line.split(' '), 'acme/app');
  return p.deny ? 'no' : p.write || p.other ? 'ask' : 'yes';
};
test('gh reads this repository at once, asks before anything else, and never gives away the sign-in', () => {
  for (const c of [
    'pr list --json number,title', 'pr view 12 --comments', 'pr diff 12', 'pr checks 12', 'issue list --label bug -L 50', 'issue view https://github.com/acme/app/issues/3',
    'run view 99 --log-failed', 'run list -w ci.yml', 'repo view', 'repo view acme/app', 'repo view --branch=feature/x', 'repo view -b feature/x', 'repo view github.com/acme/app', 'pr list -R Acme/App', 'pr list --repo=acme/app',
    'api repos/{owner}/{repo}/pulls/12/comments --paginate', 'api /repos/acme/app/issues?state=all -q .[].title', 'pr list -q .[].title --json title',
  ]) expect([c, gh(c)]).toEqual([c, 'yes']);
  for (const c of [
    'pr comment 12 --body Hi', 'issue create --title a --body b', 'issue close 3', 'run rerun 99 --failed', 'pr ready 12',
    'pr list -R acme/secret', 'pr list --repo=acme/secret', 'pr view https://github.com/acme/secret/pull/1', 'issue view acme/secret#1', 'repo view acme/secret', 'repo view github.com/acme/secret', 'repo view git@github.com:acme/secret.git', 'pr list -R github.com/acme/secret',
    'search code password', 'search prs --repo acme/app repo:acme/secret', 'issue list --search repo:acme/secret', 'issue list -S org:acme',
    'repo list', 'repo list acme --limit 50', 'api user', 'api repos/acme/secret/contents/a', 'api repos/acme/app-secret', 'api orgs/acme/members',
  ]) expect([c, gh(c)]).toEqual([c, 'ask']);
  for (const c of [
    'auth token', 'auth status --show-token', 'config get x', 'secret list', 'extension exec x', 'alias set a b', 'gist create a', 'ssh-key list', 'codespace ssh',
    'pr merge 12', 'pr create', 'pr checkout 12', 'pr review 12 --approve', 'repo delete acme/app', 'repo clone acme/app', 'release create v1', 'release delete v1', 'run download 99', 'issue delete 3',
    'pr view 12 --web', 'pr view 12 -w', 'pr checks 12 --watch', 'pr comment 12 --body-file /etc/passwd', 'pr comment 12 -F /etc/passwd', 'pr comment 12 -F=/etc/passwd', 'pr comment 12 -F/etc/passwd', 'pr edit 12 -dF x', 'workflow run ci -F k=@/etc/passwd', 'issue create -e',
    'api -X DELETE repos/acme/app', 'api repos/acme/app --method=PATCH', 'api repos/acme/app/issues -f title=x', 'api repos/acme/app/issues --input /etc/passwd', 'api graphql', 'api /graphql', 'api https://evil.com/x', 'api repos/acme/app/../secret', 'api repos/acme/app/%2e%2e/secret', 'api repos/acme/app -H X:1', 'api repos/acme/app --hostname evil.com',
    'pr list --json title -q env', 'pr list --json title --jq=$ENV.GH_TOKEN', 'api repos/acme/app --jq env.GH_TOKEN', '--version', '',
  ]) expect([c, gh(c)]).toEqual([c, 'no']);
});

test('what someone writes can begin with a dash, but options stay options', () => {
  const plan = (...args: string[]) => ghPlan(args, 'acme/app');
  expect(plan('pr', 'comment', '12', '--body', '- Fixed the crash\n- Added a test')).toEqual({ write: true, other: false });
  expect(plan('issue', 'create', '--title', '-1 is wrong', '-b', '--web')).toEqual({ write: true, other: false });
  expect(plan('pr', 'comment', '12', '--body', 'x', '-F', '/etc/passwd').deny).toBeTruthy();
  expect(plan('pr', 'comment', '--body', '--body', '-F', '/etc/passwd').deny).toBeTruthy();
  // An option can't hide behind another that takes the next word.
  expect(plan('pr', 'edit', '12', '--milestone', '--body', '-F', '/etc/passwd').deny).toBeTruthy();
  expect(plan('issue', 'create', '--title', 'a', '--body', 'b', '--template', 'x').deny).toBeTruthy();
  expect(plan('pr', 'comment', '12', '--body').deny).toBeTruthy();
  expect(plan('pr', 'comment', '12', '--', '-F', 'x').deny).toBeTruthy();
  expect(plan('pr', 'view', '--', '-w').deny).toBeTruthy();
  expect(plan('issue', 'comment', '3', '-R', 'acme/secret', '-b', 'x')).toEqual({ write: true, other: true });
  // When reading, these are something else.
  expect(plan('pr', 'view', '-t', '--web').deny).toBeTruthy();
});

test('gh in the shell is told apart from words that look like it', () => {
  for (const c of ['gh pr list', 'cd app && gh run view 1', 'GH_PAGER=cat gh issue list', 'x=$(gh pr view 1)', '/opt/homebrew/bin/gh pr list', 'ls\ngh pr list', 'echo "$(gh pr view 1)"', 'sh -c "cd app; gh pr list"', "bash -lc 'gh pr list'", 'zsh -l -c "cd a && gh run list"', "cat <<EOF > a\nx\nEOF\ngh pr list", `echo 'a'; sh -c "gh pr list"`, `sh -c "bash -c 'gh pr list'"`, `echo "$(sh -c 'gh pr list')"`, 'echo "`gh pr view 1`"', 'echo "in $HOME: $(cd a; gh pr list)"', 'echo "$(gh pr list --json "title")"', `echo "$(cat ')' ; gh pr view 1)"`, 'echo "$( (cd a) && gh run list)"', 'a="$(ls "$(pwd)")"; gh pr list', "# Don't retry\ngh pr list", "ls # it's here\ngh pr list", `echo "$(ls # don't\ngh pr list)"`, 'echo a#b; gh pr list', 'echo \\ #a; gh pr list', 'echo a\\\n#b; gh pr list', 'gh \\\n pr list', 'echo \\\\ #a\ngh pr list', '# a \\\ngh pr list', "echo a\\\\\n# don't retry\ngh pr list", '  gh pr list', '\\gh pr list', '"gh" pr list', "echo $'don\\'t'; gh pr list", '"xargs" gh pr view', "echo $''$'a\\'b'; gh pr list", "$''gh pr list", "echo $$'a\\'; gh pr list", '""gh pr list', "g'h' pr list", 'echo $(date)#; gh pr list', 'echo `date`#; gh pr list', 'echo "$(echo $(date)#; gh pr list)"']) expect([c, runsGh(c)]).toEqual([c, true]);
  for (const c of ['grep -rn "gh pr" docs', 'echo high', 'which gh', 'cat gh.log', 'bash -c "echo gh"', 'git log --grep gh', "cat <<'EOF' > README.md\nRun:\ngh pr list\nEOF", 'cat > a <<END\ngh pr list\nEND', "printf '%s' 'a; gh pr list'", 'git commit -m "docs\ngh pr list"', "cat <<'EOF' > README.md\nRun: sh -c \"gh pr list\"\nEOF", `echo 'Run: sh -c "gh pr list"'`, `git commit -m "use bash -c 'gh pr list'"`, `sh -c 'echo "a; gh pr list"'`, 'echo "$HOME; gh pr list"', 'echo "\\$(gh pr list)"', `echo "$(echo '; gh pr list')"`, 'echo "$(echo "; gh pr list")"', 'echo "unclosed ; gh pr list', '# then; gh pr list', 'ls # a; gh pr list', 'echo a\\\\\n# b; gh pr list', '(date)# a; gh pr list', "echo 'then' gh pr list", "echo $'a\\'; gh pr list'", 'echo "$(ls # a; gh pr list\n)"', 'echo \\\\ # a; gh pr list', 'git log --format="$(printf "%s; gh pr list" x)"']) expect([c, runsGh(c)]).toEqual([c, false]);
});

// The same list is read by the test in git.rs, so the question before an edit and the review afterwards agree.
test('protected files are the same ones everywhere', () => {
  const globToRegex = take('function globToRegex', '\n}\n', 'globToRegex') as (glob: string) => RegExp;
  for (const [pattern, path, hit] of patterns as [string, string, boolean][]) expect([pattern, path, globToRegex(pattern).test(path)]).toEqual([pattern, path, hit]);
});
