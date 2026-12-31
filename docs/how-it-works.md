# How it works

1. Open a git repository and describe a change.
2. Tota creates a git worktree on its own branch and runs `pi` there. Your files are not touched.
3. It asks you when it has a plan to approve, a question, a risky command or an edit to a sensitive file.
4. You read the diff and the checks that ran, then **apply** it to your working tree, **open a pull request**, ask for changes, or discard it.

**Workflows:** a new Code task goes through steps, which you see at the top of it. You choose what a task is in one list: **Feature**, **Bug fix**, your own workflows, **Quick change** (one agent, no review), **Review**, **Ask** or **Research**.

- **Done when:** before it changes a file, the agent writes down what has to be true in the end. With **Plan first** you approve that list, otherwise it goes on right away. For a bug, it first runs a test that fails because of it. That has to come before the fix, or Tota doesn't accept it. If no test can show the bug, it has to say why.
- **Test:** Tota runs the project's check command itself where the macOS sandbox holds it. Elsewhere, and in tasks that ask you before each command, Tota wants to have seen the agent run it successfully after its last edit. If no check command is known, the step is skipped and says so.
- **Review:** a second agent, which has not seen the conversation, tries the change, looks for proof of each point, and reads the code. It can't change your files: what it leaves behind is taken back, and kept as a patch in case it was yours.
- **Going back:** what fails goes back to the first agent, up to three times after each message from you, or as often as the workflow says. If the same problem is still there, or the agent changes nothing about it, Tota asks you right away.
- **Pull request:** Autopilot opens only what has passed. The pull request says what was proven and what could not be checked. You can always open it yourself, or skip the tests or the review while they run.

Changes to documentation only go through without tests or review. The second agent uses your model too, so a task takes longer and costs more. Rounds of **Look after it** go through no workflow.

**Your own workflows:** in **Settings → Workflows** you change Feature and Bug fix, or make your own. Choose how it starts, what the agent should know, whether the project's check runs, and how often it goes back. Add up to five reviews, such as one for security, each with its own instructions and model. They run one after the other, each by a fresh agent, and all of them have to pass the same files. A task keeps the workflow it started with. No workflow lets a task do more than you allowed.

Each project has a usual workflow, in its settings. New tasks start with it, and so do issues Tota takes up, queued tasks and threads that change code. Errors start with Bug fix. You change both in **Settings → Automation**. Routines you already had keep running without one until you choose it there.

**Workflows a team shares:** a project can bring workflows of its own in the file `.tota/workflows.json`, so that everyone who opens it in Tota gets the same ones. To make one, choose **Share with the project** in the **⋯** of one of yours in **Settings → Workflows**. A task adds it to the file, and you open a pull request from that like for any change.

- **Read from the main branch**, as it was last fetched: `origin`'s, or your own `main` or `master` without a remote. What a task, a branch or an open pull request does to the file changes nothing. Tota looks every two minutes, and doesn't fetch by itself.
- **You say yes first.** Today and the project's page tell you when there is something to look at. The project's **Settings** show the steps, instructions and models of each. Until you agree, no task uses it. When it changes, or goes, you see what is different and are asked again, and tasks keep the version you agreed to. You can also stop using one there at any time, without agreeing to a newer version first.
- **In that project only**, with a small mark: in the list for a new task, the project's workflow setting, its routines, and the workflows for issues and errors when the project has its own automation. The general automation settings are for all projects, so they don't offer it. One with the same name as yours stands next to it.
- **The same bounds** as yours: up to 20 workflows with five reviews each. The file can have up to 200 KB. If it is broken or too large, the project's settings say why, and tasks keep what you agreed to.
- If a review names a **model** you don't have, it uses the task's own, and says so in that step.

The file is a list like this one. `start` is `plan` or `bug`, and an empty `model` means the task's own:

```json
[
  {
    "id": "careful",
    "name": "Careful",
    "start": "plan",
    "notes": "Read docs/payments.md first.",
    "test": true,
    "reviews": [{ "id": "security", "name": "Security", "notes": "Look only for security problems.", "model": "" }],
    "rounds": 3
  }
]
```

**Pull requests:** choose **Open pull request** on a finished task, or just write "open a pull request". The agent then shows you the title, where it goes and what is in it, and it opens once you agree. If the branch you started from is not on GitHub or GitLab, the pull request goes to the main branch instead. Earlier commits of yours that would be in it are listed first.

**Pictures in a pull request:** if the agent looked at the running app, the form shows its last eight pictures. Tick the ones that prove the result, and they are added to the description. None is ticked at first. This works in the form for a new pull request, not on Autopilot or when the agent opens it for you.

**Your day:** on Today, **Plan my day** has an agent look at the last day you worked, your calendar and everything that waits for you, and put it in order with a reason for each. Things are ticked off as you get them done. What it keeps of that last day is in a card above the plan, see [The last day you worked](#the-last-day-you-worked). You can also ask any read-only task "What should I work on?", or have a routine make the plan before you start. Ask it to start some of the work, and it shows you what it would hand to Tota first. Choose **Plan and start** next to the button to skip that question: Tota then also starts up to five things in the plan. A plan that is on its way, and a routine that plans your day, can be switched too. How far each piece of work goes by itself still follows **Settings → Automation**.

**Pages:** ask for an explanation, an overview or a comparison, and the agent can make a page with diagrams. It opens in the task's **Page** tab, and you can ask for changes to it like to anything else. On a pull request, **Explain** starts a task that makes one, to understand a change before you review it. Diagrams also show in answers and pull request descriptions that have Mermaid in them.

**Research:** choose it when the work starts with finding out: a feature, a security question, a choice between two ways to build something. The agent looks into the code and your connected services, compares at least two ways where there is a real choice, and says which one it recommends and what is still open. It writes that down as a page. It never changes files, also not later on.

It ends with the work split into up to 12 parts, in the task's **Parts** tab. Each says what to do, when it is done, its workflow (Feature, Bug fix or Quick change) and which earlier parts it needs. Untick, edit or remove what you don't want, then start the rest with one click. Nothing starts before that.

- Each part becomes a sub-thread in the project's queue, with the access that new Code tasks have there. The list then shows whether it waits, works, needs you or is done, and a click opens it. A part never gets a second task, unless you deleted the first one.
- A part waits until the ones it needs are done: applied, with a pull request, or finished without changes. While one of them waits for your decision, the rest of the queue goes on.
- If an earlier part failed or was stopped, discarded or deleted, what needs it does not start by itself, and the list says why. Try the earlier one again, take it off the list, or open the part and choose **Start now**.
- What you applied but did not commit is in the copy of the parts that need it, with your other uncommitted changes. If the earlier part has a pull request that is not merged, the agent is told which commit to build on.
- Ask for changes to the design or the parts in the same task. A new list replaces the parts that have not started, also what you edited in them.

**Pictures:** paste or drop a screenshot into the message box, or choose one with the picture button, up to 8 at a time. It goes to the model you use, and Tota says so if that model can't see pictures. Large ones are made smaller first. They are kept with the task and deleted with it.

**Build files:** on a Mac, a task's copy starts with what your tools already made in your project, such as `node_modules` or Rust's `target`, so it doesn't install and compile everything again. The disk stores only what the task changes, and your own files stay as they are. A day after anything last happened in a task, Tota deletes such folders from its copy, as they can take gigabytes. Of installed packages only those go that the task began with, as it gets them again. What the agent installed later stays. The changes stay, and going on with the task makes the folders again. While its terminal is open, nothing is deleted.

**Terminal:** each task has a **Terminal** tab with your own shell, in the folder the task works in. For a task that edits, that is its own copy. For one that only reads, it is your project itself, and the tab says so. It keeps running while you look at other things, and ends when you delete the task or quit Tota.

**Threads:** a task can hand work to others. Ask for it ("check in the api project which sizes it accepts") and the agent starts a thread there, or messages one that exists. You see what it wants to send before it goes, unless the task doesn't ask. The result comes back by itself and the task goes on with it, so nothing sits waiting. A task and its sub-threads show as a tree beside the conversation, with how each is doing. Click one to open it there. **Sub-thread** at the top of a task starts one yourself, in any of your projects. What a sub-thread changes stays in its own copy until you decide on it there.

**Asking Tota to manage itself:** in a task you started, ask for it in your own words: "add the shop folder as a project", "queue these five fixes in api", "archive everything that is done", "connect Notion", "check the builds every morning". What starts work, gives more access or can't be taken back is shown first, word for word, and waits for your OK. The rest happens at once. Either way a card in the conversation says what changed, with **Undo** where that is possible, and **Sign in** when a new connection wants to know who you are.

**Menu bar:** the bird in the menu bar shows how many tasks need you, and a dot while Tota works. Its menu lists both, and a click opens the task. Close the window and Tota goes on there; **Quit Tota** stops it, and asks first if a task is in progress. On Windows and Linux the icon sits in the system tray. Some Linux desktops have none: start Tota again to bring the window back.

**Going through what waits:** press J on Today or in a project to pick the first thing that needs you. A says yes, D says no, J and K go on and back, O opens the task and Escape stops. No key answers anything before you picked something.

**Finding things:** ⌘K (Ctrl+K) searches tasks, projects, pull requests, issues and settings. ⌘N (Ctrl+N) starts a new task.

**From any app:** press ⌃⌥T (Ctrl+Alt+T on Windows, Ctrl+Alt+N on Linux) to describe a task in a small box over what you are doing. It starts, and the box goes away. Press the keys again or Escape to put it away yourself. Both can be turned off in **Settings → Appearance**.

If the changes differ from the ones you reviewed, applying and publishing are refused until you look again. A pull request gets one commit holding exactly what you reviewed, not the agent's own commits. Push hooks run as usual; commit hooks don't. If the task started from your uncommitted edits, the pull request includes them, and Tota shows you the full change first.

You can run tasks in several projects at once. The sidebar lists your projects and what is waiting in each.

Every task has an access level, next to its type: **Read only**, **Plan first** (you approve a plan before it edits), **Edit**, **Don't ask** (edits and runs its commands without asking) or **Autopilot**. Code starts on Edit, Review and Ask on Read only, and a finished read-only task can be switched in your next reply. Research always only reads. A task that edits can go between the last three at any time, also while it works: what it waits for is answered too. **Don't ask** still asks about what leaves its copy, such as deleting or moving a branch, because the copy shares its branches with your project. A task that edits always works in its own copy.

## Projects

**Today** covers every project. Pick a project in the sidebar to see only that one: what needs you there, its tasks and routines, and its **Inbox** of Linear and Jira issues, Sentry errors, pull requests and Slack messages for you, to hand to an agent. The message box on a project's page always works in that project.

Each project has its own **Settings**. What you don't set there follows the general settings.

- **Automation**: how far Tota goes by itself in this project, for each kind of work, and whether Autopilot may merge.
- **Work that belongs here**: its Linear teams, Jira and Sentry projects and Slack channels. Work that no project has claimed shows in the inbox of each.
- **New tasks**: the access level Code tasks start with, the model, and a setup command for fresh copies.
- **How to run it**: how the project is installed, checked and started. Tasks write down what really worked, so the next one doesn't have to search, and you can edit it. **Find out** lets Tota do it right away.
- **Rules** for the agent, and the project's AGENTS.md. Rules for all projects are in the general settings.

A task that edits can also start the project's app in its own copy, on a free port, and try the change for real. The app stops when the task does.

If the change shows on a page, the task looks at it in a browser and fixes what looks wrong. You see the same pictures in the conversation and next to the changes. This needs Chrome, Chromium, Edge or, on a Mac or Linux, Brave. It uses a temporary profile, never yours, and only opens pages on this computer.

**New projects set themselves up.** When you add a project on a Mac, a task installs, checks and starts it in a separate copy, without asking you anything. It keeps the commands that worked and throws the copy away. Every later task then starts installed and knows how to check its work. If something is missing that only you have, such as a key, it says so. You see and change what it found under the project's **Settings**, and turn this off in **Settings → Automation**. Without a sandbox, or for a project you added earlier, press **Set up** on its page.

**Or just ask.** In a task you started, write "use Autopilot in this project", "every morning, fix failed builds" or "remember that we never edit old migrations". The agent can change most settings, your routines and the rules. You see what was and what it becomes, and each change has an **Undo** in the conversation. Harmless changes and stricter ones, such as the theme or a lower spending limit, happen right away. Whatever gives more freedom, costs more or shapes later tasks waits for your OK, also on Autopilot. It can't change sign-ins, connections, keys, the sandbox or its own access, and tasks that started by themselves or include other people's text can't change anything.

Removing a project takes it off the list, turns off its routines and stops automatic work there. The folder and its tasks stay. New work from its Linear teams, Jira and Sentry projects and Slack channels waits on Today until you choose another project for it.

**The queue:** the button next to Send (Option-Enter, or Alt-Enter) adds a new task to its project's queue instead of starting it. Queued tasks run one after the other, each when nothing else runs in that project. **Up next** on Today and on the project's page shows them: drag them into another order, start one now, or remove it. A task that waits for you doesn't hold up the rest. The queue is kept when you pause, quit, or reach the spending limit, and goes on afterwards. If two in a row fail, it waits until you have looked at them. Every task starts from your last commit, so one doesn't see what the one before it changed until you apply that and commit it. Parts of a research that need each other are the exception, see above.

**Routines** start tasks on a schedule or when something new arrives, while Tota runs. They push only when you turn on Autopilot for them, and never post. Each one shows its last runs as dots: green worked, amber needs you, red failed. Click them for the list, where a click opens the task. What kept it from starting is in there too, and a run stays listed when you delete its task.

**Run now** tries a routine on the newest thing that matches, new or not, and opens the task. When nothing matches, the task only reads: it checks whether your instructions can be followed in this project, and what is missing.

A Slack routine starts from messages that mention you in the channels Tota reads (all you chose in **Integrations → Slack**, or up to 15 you are in), direct messages to you, or what is said in one channel, private ones you are in included. With a word to look for, replies in a channel's threads count too. Alerts and other messages from apps count when you tick them. A direct message waits until the other person has stopped typing for a moment, and one you already answered starts nothing.

## Your day

**Today** shows what needs you, what is in progress, and your work from every project and connected tool: pull requests waiting for your review, Slack messages for you, errors in Sentry, your own pull requests, Linear and Jira issues assigned to you, and every other open pull request. Pull requests that wait for your review have a section of their own, first the ones that ask for you by name, then the ones that ask your team. Below it, **Mine** shows your own work, and **Team** the pull requests of everyone in your GitHub teams, you included. On GitLab, Team is everyone else. Your calendar is next to it. **All, Mine and Team** show everything, your own work, or your teammates' pull requests. The project inbox has the same switch for GitHub and GitLab. Pick another day to see what was worked on, decided and sent.

### The last day you worked

Above the plan, a card shows the last day you worked. That is the latest earlier day on which something happened, so on a Monday it is usually Friday. Only having your day planned doesn't count. The numbers are there right away: tasks finished and failed, pull requests opened and merged, and replies, comments and reviews sent. The rest is written when you choose **Plan my day**:

- **A recap** of what got done and what is still open.
- **Decided:** what you settled, in your messages, your answers or the plans you approved.
- **Follow up:** what you still have to get back to, and with whom.

The agent gets what happened since the start of that day: your tasks and what came of them, what was sent, merged and decided, what you wrote in your tasks, and the steps of the last plan that are not done. Pull requests count when they come from a task in Tota, and comments when you sent them from Tota or a task posted them with its GitHub tool. It can only save something with a task or an item it was shown, and Tota adds the link itself. Click one to go there. If the task was deleted, the link goes to the issue, message or pull request it was about, if there is one.

Tick a follow-up off when it is done. It stays until the end of the day, so you can untick it. Open ones stay on Today until you tick them off or remove them. Later plans know your open follow-ups and the decisions of the last two weeks. When you plan again, what is still open is not added twice, and what you removed does not come back in the same words. When a new one only looks like an old one, has the words of one that was ticked off or replaced, or the same words but another source, the agent has to say whether it is the same, takes the place of another, or is new. So a decision you turn around replaces the old one, also when you turn it back later, and a follow-up you ticked off can come up again. All of this stays on your computer, in `~/.tota/desk.json`, and sends nothing to anyone else. With nothing to show, the card is not there.

### Work that starts by itself

Tota can start on that work by itself. For each kind you choose how far it goes, on Today the first time and later in **Settings, Automation**. A project can have its own choices:

| | Prepare | Do it |
| --- | --- | --- |
| Pull requests waiting for you | Writes a review, which you read and post | Posts the review as a comment. It never approves |
| Slack mentions | Looks into it and writes a reply, which you send | Sends the reply |
| Your own pull requests: failed checks | Explains the failure and how to fix it | Fixes it and pushes to your pull request |
| Your own pull requests: review comments | Makes the changes, which you push | Makes the changes and pushes them |
| Errors in Sentry | Finds the cause and writes a plan, which you approve | Fixes it and opens a pull request, which you merge. It asks before each command |
| Linear and Jira issues | Writes a plan, which you approve | Runs the issue on Autopilot |

**Your instructions:** the notebook next to each kind opens a box for what Tota should do there, such as "Look for similar errors and fix them together". Every task of that kind gets them, and they count more than Tota's own advice. They don't change what a task may do. A project with its own choices can add to them.

**Nothing twice:** tasks for errors and issues are told about the project's other errors and open pull requests. Errors start one after the other. If one change fixes several, the task names them, the pull request mentions them all, and Tota starts nothing for the others.

Nothing starts before you turn this on, and only while Tota runs, with or without its window. There is a limit on tasks per day, next to your spending limit. Pausing stops it.

To see Slack mentions, connect Slack and tell Tota which person you are. On Today and in the inbox you see messages that mention you by name, direct messages you have not answered, and new replies in threads you wrote in. Other channel messages and `@channel` don't show. Each conversation is one line, which goes once you answer. Direct messages and thread replies are only listed: Tota never starts work on them or answers them by itself, unless a reply in a thread mentions you. You can switch both off in **Integrations → Slack**. Tota looks back 14 days, reads up to 15 channels, and checks direct messages you used recently more often than old ones. To see meetings, connect Google, Outlook, iCloud, Proton or any calendar with an iCal link in **Integrations**. If you have several projects, Tota asks which project a Linear team, a Jira or Sentry project or Slack belongs to, and you can set it in each project's settings.

A review opens on its report: the verdict, the findings with a fix for each, what the change means, and a walkthrough of it in reading order. **What it means** is for whoever has to decide: what changes for users and other code, what could break for those who depend on it, or that nothing should, and what is missing, such as tests, docs or a case nobody handled. Click a place to see it in the code. Reports from older versions open without that part. Replies, comments and new issues wait as drafts you can edit before sending.

**Reviewing again:** choose **Review again** on a pull request, or on a review once new commits were pushed. Before the agent starts, Tota lists every finding from its earlier reviews of that pull request and every review comment that is not resolved, whoever wrote it. The report then begins with that list: each point is fixed, still open or no longer applies, with a line of proof, and the open ones are on top. Tota does not take a review that leaves one out or gives no proof, or that reports one of them again as new. A new finding with a similar title, or within three lines of an earlier point, counts as the same one until the agent says how it differs. New findings come after the list. Comments also count the first time Tota reviews a pull request. What people only write beside a review, without a thread or a request for changes, is not on the list. If the comments can't be read, the report says so.

Tota never resolves a comment. Open it from the list and decide yourself. The prepared review comment says what is still open and what is fixed, and waits like any other draft.

**Reviews that try the change (macOS):** turn on **Run the code when reviewing** in a project's settings. Reviews then install and start the pull request's code, run its checks, try to prove each problem, and add what they tried and pictures of the app to the report. This is for branches in your own repository, not forks. Other reviews only read. See [Safety](safety.md) for what the code can and can't reach.

**Reading a pull request:** open any pull request from Today or a project's inbox to read its description and changes, without starting a task. On a review, the **Changes** tab shows each finding under the line it is about, also earlier ones that are still open, and says so when new commits were pushed since. You can unfold the lines between changes and open the whole file. This reads from GitHub and changes nothing in your copy of the project.

**Commenting on lines:** click a line number in a pull request to write about that line, or turn one of the review's findings into your own comment. Comments stay on this computer until you choose **Post review**. Then they go out together, from your GitHub account, as one review with the written summary. It is always a comment: approving is something you do on GitHub. If new commits arrive first, each comment follows its line, and one whose line is gone is set aside instead of posted in the wrong place. On a review task you can also send a question about a line to the agent with **Ask Tota**.

A task can also prepare something to send: a reply in the Slack thread it came from, a comment on its Linear or Jira issue or Sentry error, a new Linear, Jira, GitHub or GitLab issue, or a review comment on the pull request it reviewed. You can edit it, and it goes out when you send it. The agent can't choose another thread or issue to write to.

## Autopilot

On Autopilot a task runs without plan approvals or questions, and Tota opens the pull request from the result. While Tota runs, it then watches the checks. If they fail, the agent gets the logs, fixes the cause and pushes again, up to three times after each message from you.

**Looking after a pull request:** choose **Look after it** on a task's pull request, or turn on **Look after pull requests** in the project's settings for every new one. This works with any access, not only on Autopilot. While Tota runs, it checks the pull request every two minutes until it is merged or closed:

- failing checks are fixed as above
- when reviewers have written nothing new for two minutes, the agent goes through their open comments, changes what is right and pushes one commit
- each comment gets a reply in your name, unless it asks for nothing. Tota never resolves a comment: that is for the reviewer. Where the agent disagrees, it says why
- comments people write beside the lines are taken up too, on GitHub. Reports that bots post there are not
- if someone adds commits, such as with **Update branch**, it goes on from there
- if it conflicts with the branch it goes to, Tota merges that branch into the task's copy, the agent settles the conflicts, and the result is pushed as a merge commit. Nothing is pushed by force. This needs git 2.38 or newer

Only comments from people who can change the repository, and from apps installed there, are taken up. In a private repository that is everyone. Autopilot never merges while a review comment is unresolved.

Below the pull request you see when it last looked and what it waits for. If the task fails, for example because the model is out of reach, it tries again after 5 minutes, 30 minutes and 2 hours. If the checks can't be fixed, it still takes up comments. After ten rounds of comments or conflicts it stops until you write to the task. It also stops when you stop the task, when a change needs your eyes first (see below), or when someone rewrites the branch. Then the button says **Look after it** again, and choosing it goes on.

It stops and waits for you when the list below applies. The task keeps the access you chose, so Autopilot goes on with your next message:

- the change touches a sensitive file, may contain a credential, or is very large
- the pull request would include your own uncommitted changes, or commits you have not pushed
- the checks still fail after three attempts, or the agent finds nothing to change
- the task reaches its step limit or your daily spending limit
- someone else pushed a commit to the pull request and its checks fail

Risky commands, such as `sudo` or sending data to another server, are refused. Changes in connected services still ask you. Tasks a routine starts from a Slack message, issue or pull request still ask before each command, because other people wrote that text, unless you choose **Don't ask** or Autopilot in the task itself.

On your own failing pull requests, Tota starts from the newest commit of the branch and adds one commit with the fix. It never overwrites: if someone pushed meanwhile, its fix is not pushed. Then it watches the checks as above. It does not merge a pull request you opened. If the branch is in a fork, it explains the failure instead.

For review comments, Tota waits two minutes so that a review arrives as a whole. It listens to people who may change the repository and to apps installed there, such as review bots, not to strangers on a public repository. It judges each comment, and says what it did or why nothing had to change. It does not reply on GitHub or resolve the comments. After five rounds by itself it stops and asks you.

Merging is up to you, unless you turn on **Let Autopilot merge** in a project's settings. It then merges once the checks pass and any required review is approved, and only the exact commit that was checked.

## Clearing out tasks

The **⋯** next to a finished task archives or deletes it. An archived task keeps its conversation and changes, under **Activity** in Settings or its project's **Tasks**, and comes back when it goes on. Deleting also removes its copy of the project and any changes you did not apply. The **⋯** above the list does the same for every finished task shown, and leaves out those that still wait for you.
